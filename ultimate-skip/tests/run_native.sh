#!/usr/bin/env bash
# Rebuild and exercise the lab-only hook using this workspace's client DLL.
set -euo pipefail

project_dir="$(cd "$(dirname "$0")/.." && pwd)"
sdk="${R1999_XWIN_SDK:-${XDG_CACHE_HOME:-$HOME/.cache}/cargo-xwin/xwin}"
test_dir="$(mktemp -d -t r1999-ultimate-test-XXXXXX)"
trap 'rm -rf "$test_dir"' EXIT

cd "$project_dir"
python3 tests/prepare_native.py "$test_dir"
python3 tests/prepare_hook.py "$test_dir"

clang="${CLANG:-clang}"
kernel32="$sdk/sdk/lib/um/x86_64/kernel32.Lib"
"$clang" --target=x86_64-pc-windows-msvc -shared -nostdlib -fuse-ld=lld \
    -fno-stack-protector -I"$test_dir" src/native_lua_hook.c "$kernel32" \
    -Wl,/entry:DllMain -o "$test_dir/ultimate_hook.dll"
"$clang" --target=x86_64-pc-windows-msvc -nostdlib -fuse-ld=lld \
    -fno-stack-protector tests/native_load.c "$kernel32" \
    -Wl,/entry:mainCRTStartup,/subsystem:console -o "$test_dir/normal_test.exe"
"$clang" --target=x86_64-pc-windows-msvc -DTEST_RUNTIME_HOOK -nostdlib \
    -fuse-ld=lld -fno-stack-protector tests/native_load.c "$kernel32" \
    -Wl,/entry:mainCRTStartup,/subsystem:console -o "$test_dir/hook_test.exe"

export WINEDEBUG=-all
export WINEPREFIX="${WINEPREFIX:-$test_dir/wine-prefix}"
wine="${WINE:-wine64}"
cd "$test_dir"
"$wine" normal_test.exe
"$wine" hook_test.exe
