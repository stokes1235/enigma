"""Publish verified release assets with the repository's Actions token."""
import base64
import hashlib
import io
import json
import os
from pathlib import Path
import urllib.error
import urllib.parse
import urllib.request
import zipfile


class SafeRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        host = urllib.parse.urlparse(newurl).hostname or ''
        if host != 'api.github.com' and not host.endswith('.githubusercontent.com'):
            raise RuntimeError('Unexpected download redirect host')
        redirected = super().redirect_request(req, fp, code, msg, headers, newurl)
        if host != urllib.parse.urlparse(req.full_url).hostname:
            redirected.remove_header('Authorization')
        return redirected


def main():
    repository = os.environ['GITHUB_REPOSITORY']
    token = os.environ['GITHUB_TOKEN']
    commit = os.environ['GITHUB_SHA']
    api = f'https://api.github.com/repos/{repository}'
    opener = urllib.request.build_opener(SafeRedirect())

    def request(url, method='GET', payload=None, binary=False, allow_missing=False):
        headers = {'Authorization': 'Bearer ' + token, 'User-Agent': 'verified-release-publisher',
                   'Accept': 'application/octet-stream' if binary else 'application/vnd.github+json',
                   'X-GitHub-Api-Version': '2022-11-28'}
        if isinstance(payload, bytes):
            data = payload
            headers['Content-Type'] = 'application/octet-stream'
        elif payload is not None:
            data = json.dumps(payload).encode()
            headers['Content-Type'] = 'application/json'
        else:
            data = None
        try:
            with opener.open(urllib.request.Request(url, data=data, headers=headers, method=method), timeout=300) as response:
                body = response.read()
                return body if binary else json.loads(body)
        except urllib.error.HTTPError as error:
            if allow_missing and error.code == 404:
                return None
            raise RuntimeError(f'GitHub request failed: HTTP {error.code} {method}') from None

    manifest = json.loads(Path('release/manifest.json').read_text())
    assets = []
    for asset in manifest['assets']:
        pieces = []
        for chunk in asset['chunks']:
            blob = request(api + '/git/blobs/' + chunk['gitBlob'])
            if blob['encoding'] != 'base64':
                raise RuntimeError('Unsupported artifact encoding')
            piece = base64.b64decode(blob['content'])
            if len(piece) != chunk['bytes'] or hashlib.sha256(piece).hexdigest() != chunk['sha256']:
                raise RuntimeError('Artifact chunk integrity check failed')
            pieces.append(piece)
        data = b''.join(pieces)
        if len(data) != asset['bytes'] or hashlib.sha256(data).hexdigest() != asset['sha256']:
            raise RuntimeError('Complete artifact integrity check failed')
        assets.append((asset, data))

    # Offer each program as a separate download as well as the complete ZIP.
    bundle = next(data for asset, data in assets if asset['name'] == manifest['bundle'])
    with zipfile.ZipFile(io.BytesIO(bundle)) as archive:
        if archive.testzip() is not None:
            raise RuntimeError('Release ZIP integrity check failed')
        checksums = []
        for program in manifest['programs']:
            data = archive.read(program['zipPath'])
            if len(data) != program['bytes'] or hashlib.sha256(data).hexdigest() != program['sha256']:
                raise RuntimeError('Packaged program integrity check failed')
            assets.append((program, data))
            checksums.append(program['sha256'] + '  ' + program['name'])
    data = ('\n'.join(checksums) + '\n').encode()
    assets.append(({'name': 'SHA256SUMS.txt', 'bytes': len(data),
                    'sha256': hashlib.sha256(data).hexdigest()}, data))

    tag = manifest['tag']
    release = request(api + '/releases/tags/' + urllib.parse.quote(tag, safe=''), allow_missing=True)
    if release is None:
        release = request(api + '/releases', 'POST', {
            'tag_name': tag, 'target_commitish': commit, 'name': manifest['name'],
            'body': Path('release/RELEASE_NOTES.md').read_text(), 'draft': True, 'prerelease': False})
    uploaded = request(api + '/releases/' + str(release['id']) + '/assets')
    for asset, data in assets:
        existing = next((item for item in uploaded if item['name'] == asset['name']), None)
        if existing is None:
            upload_url = release['upload_url'].split('{')[0] + '?name=' + urllib.parse.quote(asset['name'])
            if urllib.parse.urlparse(upload_url).hostname != 'uploads.github.com':
                raise RuntimeError('Unexpected asset upload host')
            existing = request(upload_url, 'POST', data)
        if existing['size'] != asset['bytes']:
            raise RuntimeError('Existing release asset differs; refusing to overwrite')
        digest = existing.get('digest')
        if digest:
            if digest != 'sha256:' + asset['sha256']:
                raise RuntimeError('Uploaded asset digest mismatch')
        else:
            actual = request(existing['url'], binary=True)
            if hashlib.sha256(actual).hexdigest() != asset['sha256']:
                raise RuntimeError('Uploaded asset verification failed')
    if release['draft']:
        release = request(api + '/releases/' + str(release['id']), 'PATCH', {'draft': False})
    print('Published verified release:', release['html_url'])


if __name__ == '__main__':
    main()
