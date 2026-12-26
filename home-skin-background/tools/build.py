#!/usr/bin/env python3
"""Compile a research DLL from already available plain LuaJIT modules.

Inputs must be individual standard LuaJIT chunks. This builder has no asset
bundle reader, encryption/decryption or installed-client modification path.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess

from lupa.luajit21 import LuaRuntime

ROOT = Path(__file__).resolve().parents[1]
LEGACY = ROOT.parent / 'ultimate-skip'
MODULES = {
    'battle': 'modules/logic/fight/entity/comp/FightSkillComp.lua',
    'settings': 'modules/logic/settings/view/SettingsGraphicsView.lua',
    'main': 'modules/logic/main/view/MainHeroView.lua',
    'thumbnail': 'modules/logic/main/view/MainThumbnailHeroView.lua',
}
BUILD = '4.0-home-background-nautika-skip-20261226'


def lua_string(data):
    return b'"' + b''.join(b'\\%03d' % byte for byte in data) + b'"'


def service_source():
    driver = (ROOT / 'src/unity_driver.lua').read_bytes()
    controller = (ROOT / 'src/controller.lua').read_bytes()
    controls = (ROOT / 'src/controls.lua').read_bytes()
    return (b"local existing = rawget(_G, 'HomeSkinBackgroundPrototype')\n"
            b"if existing then return existing end\n"
            b'local driver = (function()\n' + driver + b'\nend)()\n'
            b'local controls = (function()\n' + controls + b'\nend)()\n'
            b'driver.updateControls=function(view,kind,api,state)\n'
            b' local visible=api.isEnabled() and state.menuVisible and driver.isVisible(view,kind,state)\n'
            b' controls.update(view,api,visible==true)\nend\n'
            b'driver.disposeControls=controls.dispose\n'
            b'local controller = (function()\n' + controller + b'\nend)()\n'
            b'local instance = controller.create(driver, {\n'
            b' get=function(key, fallback) return PlayerPrefsHelper.getNumber(key, fallback) end,\n'
            b' set=function(key, value) PlayerPrefsHelper.setNumber(key, value) end,\n'
            b' save=function() if PlayerPrefsHelper.flush then PlayerPrefsHelper.flush() end; PlayerPrefsHelper.save() end,\n'
            b'})\n'
            b"rawset(_G, 'HomeSkinBackgroundPrototype', instance)\n"
            b"instance.start('" + BUILD.encode() + b"')\nreturn instance\n")


def addon_source(kind):
    if kind == 'battle':
        previous = (LEGACY / 'src/ultimate_skip.lua').read_bytes()
        qte = (ROOT / 'src/qte_damage_float.lua').read_bytes()
        return (b'local previous=(function()\n' + previous + b'\nend)()\n'
                b'local qte=(function()\n' + qte + b'\nend)()\n'
                b'return {install=function(cls) local result=previous.install(cls); qte.install(cls); return result end}')
    service = b'local home = (function()\n' + service_source() + b'\nend)()\n'
    if kind == 'settings':
        previous = (LEGACY / 'src/settings_graphics.lua').read_bytes()
        settings = (ROOT / 'src/settings.lua').read_bytes()
        return (service + b'local previous=(function()\n' + previous + b'\nend)()\n'
                b'local settings=(function()\n' + settings + b'\nend)()\n'
                b'return { install=function(cls) previous.install(cls); settings.install(cls) end }')
    return service + b'return { install=function(cls) home.install(cls, "' + kind.encode() + b'") end }'


def compile_wrapper(original, kind):
    if not original.startswith(b'\x1bLJ\x02'):
        raise ValueError('expected an already available plain LuaJIT 2.1 module')
    export = b"if installed then rawset(_G, 'UltimateSkipPrototype', result) end\n" if kind == 'battle' else b''
    source = (b'local chunk=assert(loadstring(' + lua_string(original) + b", '@ultimate_skip.original'))\n"
              b'setfenv(chunk,getfenv(1))\nlocal original=chunk(...)\n'
              b'local ok,addon=pcall(function()\n' + addon_source(kind) + b'\nend)\n'
              b"if ok and type(addon)=='table' and type(addon.install)=='function' then\n"
              b'local installed,result=pcall(addon.install, original)\n' + export +
              b"if not installed and logError then pcall(logError,'Client extension install failed: '..tostring(result)) end\n"
              b"elseif logError then pcall(logError,'Client extension initialization failed: '..tostring(addon)) end\n"
              b'return original\n')
    runtime = LuaRuntime(encoding=None, unpack_returned_tuples=True)
    compiler = runtime.eval(b"function(source) return string.dump(assert(loadstring(source,'@home_skin_background.lua'))) end")
    result = compiler(source)
    if result[:5] != original[:5]:
        raise ValueError('LuaJIT bytecode flags differ from the input')
    return result


def array(name, data):
    body = ''.join('  ' + ','.join(f'0x{byte:02x}' for byte in data[index:index+16]) + ',\n'
                   for index in range(0, len(data), 16))
    return f'static const unsigned char {name}[] = {{\n{body}}};\n'


def prepare(plain_dir, output):
    output.mkdir(parents=True, exist_ok=False)
    header, entries, report = [], [], {}
    for index, (kind, name) in enumerate(MODULES.items()):
        source = plain_dir / (hashlib.md5(name.encode()).hexdigest() + '.luao')
        raw = source.read_bytes()
        candidate = compile_wrapper(raw, kind)
        (output / f'{kind}_original.luao').write_bytes(raw)
        (output / f'{kind}_candidate.luao').write_bytes(candidate)
        header += [array(f'original_{index}', raw), array(f'candidate_{index}', candidate)]
        entries.append(f'{{original_{index},sizeof(original_{index}),candidate_{index},sizeof(candidate_{index}),"{kind} extension loaded\\r\\n"}}')
        report[kind] = {'module': name, 'input': str(source), 'original_size': len(raw),
                        'original_sha256': hashlib.sha256(raw).hexdigest(),
                        'candidate_size': len(candidate), 'candidate_sha256': hashlib.sha256(candidate).hexdigest()}
    header.append('typedef struct { const unsigned char *original; unsigned long long original_size; const unsigned char *candidate; unsigned long long candidate_size; const char *message; } UltimateSkipPayload;\n')
    header.append('static const UltimateSkipPayload module_payloads[] = {' + ',\n'.join(entries) + '};\n')
    (output / 'payload.h').write_text(''.join(header))
    (output / 'identity.c').write_text(f'__declspec(dllexport) const char *home_background_build(void) {{return "{BUILD}";}}\n')
    (output / 'payload-manifest.json').write_text(json.dumps(report, indent=2) + '\n')
    return report


def build(plain_dir, output, sdk=None, clang=None, mingw_cc=None):
    payload_dir = output / 'payloads'
    modules = prepare(plain_dir, payload_dir)
    destination = output / 'ultimate-skip-hook.dll'
    sources = [str(LEGACY / 'src/native_lua_hook.c'), str(LEGACY / 'src/auto_attach.c'), str(payload_dir / 'identity.c')]
    if mingw_cc:
        command = [str(mingw_cc), '-shared', '-nostdlib', '-fno-builtin', '-fno-stack-protector',
                   '-DULTIMATE_AUTO_INSTALL', '-I'+str(payload_dir), *sources, '-lkernel32',
                   '-Wl,--entry,DllMain,--no-insert-timestamp', '-o', str(destination)]
    else:
        if not sdk or not clang: raise ValueError('provide --mingw-cc or both --sdk and --clang')
        includes = []
        for directory in ['crt/include', 'sdk/include/ucrt', 'sdk/include/shared', 'sdk/include/um']:
            includes += ['-isystem', str(sdk / directory)]
        flags = ['--target=x86_64-pc-windows-msvc', '-fuse-ld=lld', '-nostdlib', '-fno-builtin', '-fno-stack-protector']
        command = [str(clang), *flags, *includes, '-shared', '-DULTIMATE_AUTO_INSTALL', '-I'+str(payload_dir),
                   *sources, str(sdk / 'sdk/lib/um/x86_64/kernel32.Lib'), '-Wl,/entry:DllMain', '-o', str(destination)]
    subprocess.run(command, check=True)
    launcher_source = LEGACY / 'src/windows_launcher.c'
    launcher = output / 'ultimate-skip.exe'
    if mingw_cc:
        launcher_command = [str(mingw_cc), '-nostdlib', '-fno-builtin', '-fno-stack-protector',
                            str(launcher_source), '-lkernel32',
                            '-Wl,--entry,mainCRTStartup,--subsystem,console,--no-insert-timestamp',
                            '-o', str(launcher)]
    else:
        launcher_command = [str(clang), *flags, *includes, str(launcher_source),
                            str(sdk / 'sdk/lib/um/x86_64/kernel32.Lib'),
                            '-Wl,/entry:mainCRTStartup,/subsystem:console', '-o', str(launcher)]
    subprocess.run(launcher_command, check=True)
    inputs = [*ROOT.joinpath('src').glob('*.lua'), Path(__file__),
              LEGACY / 'src/native_lua_hook.c', LEGACY / 'src/auto_attach.c',
              LEGACY / 'src/ultimate_skip.lua', LEGACY / 'src/settings_graphics.lua', launcher_source]
    report = {'build': BUILD, 'modules': modules, 'default_enabled': False,
              'compiler': str(mingw_cc or clang), 'toolchain': 'mingw-w64' if mingw_cc else 'clang-msvc',
              'inputs_sha256': {str(p): hashlib.sha256(p.read_bytes()).hexdigest() for p in inputs},
              'dll_sha256': hashlib.sha256(destination.read_bytes()).hexdigest(),
              'launcher_sha256': hashlib.sha256(launcher.read_bytes()).hexdigest(),
              'real_game_visual_test': False, 'plain_luajit_inputs_only': True}
    (output / 'build-report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps({'output': str(output), 'dll_sha256': report['dll_sha256'], 'modules': list(modules)}))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--plain-lua', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--sdk', type=Path)
    parser.add_argument('--clang', type=Path)
    parser.add_argument('--mingw-cc', type=Path)
    args = parser.parse_args()
    if args.mingw_cc and (args.sdk or args.clang): parser.error('choose one compiler toolchain')
    if not args.mingw_cc and not (args.sdk and args.clang): parser.error('provide --mingw-cc or both --sdk and --clang')
    build(args.plain_lua.resolve(), args.out.resolve(), args.sdk.resolve() if args.sdk else None,
          args.clang.resolve() if args.clang else None, args.mingw_cc.resolve() if args.mingw_cc else None)
