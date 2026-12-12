#!/usr/bin/env bash
set -euo pipefail
project_dir="$(cd "$(dirname "$0")/.." && pwd)"
sdk="${R1999_XWIN_SDK:-${XDG_CACHE_HOME:-$HOME/.cache}/cargo-xwin/xwin}"
clang="${CLANG:-clang}"
kernel32="$sdk/sdk/lib/um/x86_64/kernel32.Lib"
release_name="${R1999_RELEASE_NAME:-R1999-ultimate-skip-test}"
output="$project_dir/dist/$release_name"
stage="$(mktemp -d -t r1999-release-build-XXXXXX)"
trap 'rm -rf "$stage"' EXIT
mkdir -p "$output"
cd "$project_dir"
python3 tests/prepare_native.py "$stage"
python3 tests/prepare_hook.py "$stage"
inc=(-isystem "$sdk/crt/include" -isystem "$sdk/sdk/include/ucrt" -isystem "$sdk/sdk/include/shared" -isystem "$sdk/sdk/include/um")
flags=(--target=x86_64-pc-windows-msvc -fuse-ld=lld -nostdlib -fno-builtin -fno-stack-protector)
"$clang" "${flags[@]}" "${inc[@]}" src/windows_launcher.c "$kernel32" \
    -Wl,/entry:mainCRTStartup,/subsystem:console,/manifest:embed,"/manifestuac:level='requireAdministrator' uiAccess='false'" \
    -o "$output/ultimate-skip.exe"
"$clang" "${flags[@]}" "${inc[@]}" -shared -DULTIMATE_AUTO_INSTALL -I"$stage" \
    src/native_lua_hook.c src/auto_attach.c "$kernel32" -Wl,/entry:DllMain \
    -o "$output/ultimate-skip-hook.dll"
printf "Built Windows launcher and hook in %s\n" "$output"
