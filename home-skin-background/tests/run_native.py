#!/usr/bin/env python3
"""Run the candidate in a separate Wine process with the existing Lua DLL.

No installed client is started or changed. Unity rendering remains untested.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path, PureWindowsPath
import shutil
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def main(args):
    lab = args.lab.resolve()
    lab.mkdir(parents=True, exist_ok=False)
    shutil.copy2(args.candidate / 'ultimate-skip-hook.dll', lab / 'ultimate-skip-hook.dll')
    shutil.copy2(args.tolua, lab / 'tolua.dll')
    for kind in ['battle', 'settings', 'main', 'thumbnail']:
        shutil.copy2(args.candidate / 'payloads' / f'{kind}_original.luao', lab / f'{kind}_original.luao')
    (lab / 'setup.lua').write_text('''
modules={} BaseView={} FightBaseClass={} WeatherController={instance={}} ZProj={TweenHelper={}}
PlayerPrefsHelper={getNumber=function(k,d) return d end,setNumber=function() end,save=function() end}
function class(name,base) local c={};c.__index=c;setmetatable(c,{__index=base});return c end
function logError(message) error(message) end
FightSkillComp=false SettingsGraphicsView=false MainHeroView=false MainThumbnailHeroView=false
setmetatable(_G,{__newindex=function(_,key) error('unexpected global: '..tostring(key)) end})
''')
    controller = (ROOT / 'src/controller.lua').read_text()
    lifecycle = (ROOT / 'tests/lifecycle.lua').read_text()
    cases = [line.split('(')[0].split()[1] for line in lifecycle.splitlines() if line.startswith('function test_')]
    driver = (ROOT / 'src/unity_driver.lua').read_text()
    rendering = (ROOT / 'tests/camera.lua').read_text()
    recovery = (ROOT / 'tests/recovery.lua').read_text()
    rendering_cases = [line.split('(')[0].split()[1] for line in rendering.splitlines() if line.startswith('function test_')]
    recovery_cases = [line.split('(')[0].split()[1] for line in recovery.splitlines() if line.startswith('function test_')]
    controls = (ROOT / 'src/controls.lua').read_text()
    control_tests = (ROOT / 'tests/controls.lua').read_text()
    control_cases = [line.split('(')[0].split()[1] for line in control_tests.splitlines() if line.startswith('function test_')]
    qte = (ROOT / 'src/qte_damage_float.lua').read_text()
    qte_tests = (ROOT / 'tests/qte_float.lua').read_text()
    qte_cases = [line.split('(')[0].split()[1] for line in qte_tests.splitlines() if line.startswith('function test_')]
    (lab / 'checks.lua').write_text('''
assert(FightSkillComp and type(UltimateSkipPrototype)=='table')
assert(FightSkillComp._codexQteFloatGuardInstalled)
assert(MainHeroView._homeSkinBackgroundInstalled and MainThumbnailHeroView._homeSkinBackgroundInstalled)
assert(SettingsGraphicsView._ultimateSkipSettingsInstalled and SettingsGraphicsView._homeBackgroundSettingsInstalled)
assert(type(HomeSkinBackgroundPrototype)=='table' and not HomeSkinBackgroundPrototype.isEnabled())
setmetatable(_G,nil)
Controller=(function()
''' + controller + '\nend)()\n' + lifecycle + '\n' + '\n'.join(name+'()' for name in cases)
        + '\nDriver=(function()\n' + driver + '\nend)()\n' + rendering + '\n' + recovery + '\n'
        + '\n'.join(name+'(Driver)' for name in rendering_cases+recovery_cases)
        + '\nControls=(function()\n' + controls + '\nend)()\n' + control_tests + '\n'
        + '\n'.join(name+'(Controls)' for name in control_cases)
        + '\nQteFloat=(function()\n' + qte + '\nend)()\n' + qte_tests + '\n'
        + '\n'.join(name+'(QteFloat)' for name in qte_cases))
    if args.mingw_cc:
        command = [str(args.mingw_cc), '-nostdlib', '-fno-builtin', '-fno-stack-protector',
                   str(ROOT / 'tests/native_smoke.c'), '-lkernel32',
                   '-Wl,--entry,mainCRTStartup,--subsystem,console,--no-insert-timestamp', '-o', str(lab / 'native_smoke.exe')]
    else:
        if not args.clang or not args.sdk: raise ValueError('provide --mingw-cc or --clang and --sdk')
        flags = ['--target=x86_64-pc-windows-msvc', '-fuse-ld=lld', '-nostdlib', '-fno-builtin', '-fno-stack-protector']
        command = [str(args.clang), *flags, str(ROOT / 'tests/native_smoke.c'),
                   str(args.sdk / 'sdk/lib/um/x86_64/kernel32.Lib'),
                   '-Wl,/entry:mainCRTStartup,/subsystem:console', '-o', str(lab / 'native_smoke.exe')]
    subprocess.run(command, check=True)
    env = os.environ.copy()
    env.update(WINEPREFIX=str(lab / 'wine-prefix'), WINEDEBUG='-all', WINEARCH='win64',
               R1999_ULTIMATE_SKIP_LOG=str(PureWindowsPath('Z:'+str(lab / 'native-hook.log'))))
    result = subprocess.run([str(args.wine), str(lab / 'native_smoke.exe')], cwd=lab, env=env,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=120)
    (lab / 'native-output.log').write_text(result.stdout)
    print(result.stdout, flush=True)
    passed = result.returncode == 0 and 'Native Lua smoke test passed:' in result.stdout
    hook_log = (lab / 'native-hook.log').read_text(errors='replace')
    build = json.loads((args.candidate / 'build-report.json').read_text())['build']
    diagnostics = all(marker in hook_log for marker in [
        '[HomeSkinBackground] service build=' + build,
        '[HomeSkinBackground] main class installed', '[HomeSkinBackground] thumbnail class installed'])
    report = {'exit_code': result.returncode, 'lifecycle_cases': len(cases),
              'world_canvas_cases': len(rendering_cases), 'recovery_cases': len(recovery_cases),
              'home_button_cases': len(control_cases),
              'qte_float_cases': len(qte_cases),
              'launcher_diagnostics_verified': passed and diagnostics,
              'runtime_sha256': hashlib.sha256(args.tolua.read_bytes()).hexdigest(),
              'candidate_sha256': hashlib.sha256((lab / 'ultimate-skip-hook.dll').read_bytes()).hexdigest(),
              'strict_global_environment_verified': passed, 'module_interceptions_verified': 4 if passed else None,
              'visual_game_test': False, 'output': str(lab / 'native-output.log')}
    (lab / 'native-report.json').write_text(json.dumps(report, indent=2)+'\n')
    assert passed and diagnostics, report


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ['candidate','lab','tolua','wine']:
        parser.add_argument('--'+name, type=Path, required=True)
    for name in ['clang','sdk','mingw-cc']:
        parser.add_argument('--'+name, type=Path)
    main(parser.parse_args())
