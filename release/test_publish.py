import base64
import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import urllib.error
import urllib.parse
import urllib.request
import zipfile

import publish


class Response(io.BytesIO):
    def __enter__(self):
        return self

    def __exit__(self, *args):
        self.close()


class PublisherTests(unittest.TestCase):
    def simulate(self, corrupt=False, existing_mismatch=False):
        content = b'program fixture'
        buffer = io.BytesIO()
        with zipfile.ZipFile(buffer, 'w') as archive:
            archive.writestr('Server/game.exe', content)
        bundle = buffer.getvalue()
        digest = lambda value: hashlib.sha256(value).hexdigest()
        manifest = {'tag': 'v-test', 'name': 'Fixture', 'bundle': 'bundle.zip',
            'assets': [{'name': 'bundle.zip', 'bytes': len(bundle), 'sha256': digest(bundle),
                'chunks': [{'gitBlob': 'fixture', 'bytes': len(bundle), 'sha256': digest(bundle)}]}],
            'programs': [{'name': 'game.exe', 'zipPath': 'Server/game.exe',
                'bytes': len(content), 'sha256': digest(content)}]}
        writes = []
        release = {'id': 1, 'draft': not existing_mismatch,
            'upload_url': 'https://uploads.github.com/repos/owner/project/releases/1/assets{?name}',
            'html_url': 'https://github.com/owner/project/releases/tag/v-test'}

        class FakeOpener:
            def open(self, request, timeout):
                url = request.full_url
                method = request.get_method()
                if method != 'GET':
                    writes.append((method, url, request.data))
                if '/git/blobs/' in url:
                    value = bundle + b'bad' if corrupt else bundle
                    result = {'encoding': 'base64', 'content': base64.b64encode(value).decode()}
                elif '/releases/tags/' in url:
                    if not existing_mismatch:
                        raise urllib.error.HTTPError(url, 404, 'Not found', {}, None)
                    result = release
                elif method == 'POST' and url.endswith('/releases'):
                    result = release
                elif method == 'GET' and url.endswith('/assets'):
                    result = ([{'name': 'bundle.zip', 'size': len(bundle), 'digest': 'sha256:' + '0' * 64}]
                              if existing_mismatch else [])
                elif url.startswith('https://uploads.github.com/'):
                    result = {'name': urllib.parse.parse_qs(urllib.parse.urlparse(url).query)['name'][0],
                        'size': len(request.data), 'digest': 'sha256:' + digest(request.data)}
                elif method == 'PATCH':
                    result = dict(release, draft=False)
                else:
                    raise AssertionError((method, url))
                return Response(json.dumps(result).encode())

        with tempfile.TemporaryDirectory() as directory:
            old = Path.cwd()
            try:
                os.chdir(directory)
                Path('release').mkdir()
                Path('release/manifest.json').write_text(json.dumps(manifest))
                Path('release/RELEASE_NOTES.md').write_text('Fixture notes')
                with patch.dict(os.environ, {'GITHUB_REPOSITORY': 'owner/project',
                    'GITHUB_TOKEN': 'example', 'GITHUB_SHA': 'a' * 40}), \
                    patch.object(publish.urllib.request, 'build_opener', return_value=FakeOpener()), \
                    contextlib.redirect_stdout(io.StringIO()):
                    if corrupt or existing_mismatch:
                        with self.assertRaises(RuntimeError):
                            publish.main()
                    else:
                        publish.main()
            finally:
                os.chdir(old)
        return writes

    def test_verified_bundle_and_individual_program_are_uploaded_before_publish(self):
        writes = self.simulate()
        uploads = [url for method, url, _ in writes if url.startswith('https://uploads.github.com/')]
        self.assertEqual(len(uploads), 3)
        self.assertEqual(writes[-1][0], 'PATCH')
        self.assertEqual(json.loads(writes[-1][2]), {'draft': False})

    def test_corrupt_chunk_stops_before_any_release_mutation(self):
        self.assertEqual(self.simulate(corrupt=True), [])

    def test_existing_different_asset_is_never_overwritten(self):
        self.assertEqual(self.simulate(existing_mismatch=True), [])

    def test_download_redirect_drops_authorization_and_rejects_other_hosts(self):
        handler = publish.SafeRedirect()
        request = urllib.request.Request('https://api.github.com/assets/1',
            headers={'Authorization': 'Bearer example'})
        redirected = handler.redirect_request(request, None, 302, '', {},
            'https://release-assets.githubusercontent.com/file')
        self.assertIsNone(redirected.get_header('Authorization'))
        with self.assertRaises(RuntimeError):
            handler.redirect_request(request, None, 302, '', {}, 'https://example.com/file')


if __name__ == '__main__':
    unittest.main()
