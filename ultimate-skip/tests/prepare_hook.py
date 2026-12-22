#!/usr/bin/env python3
"""Generate the version-locked test hook payload in an isolated directory."""
from pathlib import Path
import importlib.util
import os
import sys

destination = Path(sys.argv[1]).resolve()
original = (destination / "original.luao").read_bytes()
candidate = (destination / "candidate.luao").read_bytes()
settings_original = (destination / "settings_original.luao").read_bytes()
settings_candidate = (destination / "settings_candidate.luao").read_bytes()

def array(name, data):
    lines = [f"static const unsigned char {name}[] = {{\n"]
    for offset in range(0, len(data), 16):
        lines.append("  " + ",".join(f"0x{byte:02x}" for byte in data[offset:offset + 16]) + ",\n")
    lines.append("};\n")
    return "".join(lines)

payloads = [("battle", original, candidate), ("settings", settings_original, settings_candidate)]
compatibility = os.environ.get("R1999_COMPAT_LUA_BUNDLE")
if compatibility:
    root = Path(__file__).resolve().parents[1]
    spec = importlib.util.spec_from_file_location("payload_builder", root / "tools/build_candidate.py")
    builder = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(builder)
    bundle = Path(compatibility).read_bytes()
    targets = {builder.MODULE_TAG: ("battle", root / "src/ultimate_skip.lua", True),
               builder.SETTINGS_TAG: ("settings", root / "src/settings_graphics.lua", False)}
    found = set()
    for tag, _, start, end in builder.entries(bundle):
        if tag not in targets:
            continue
        kind, source, expose = targets[tag]
        raw = builder.unpack_record(bundle, tag, start, end)
        wrapped = builder.compile_wrapper(raw, source.read_bytes(), expose)
        if not any(previous == raw for _, previous, _ in payloads):
            payloads.append((kind, raw, wrapped))
        found.add(tag)
    if found != set(targets):
        raise ValueError("compatibility bundle is missing a required client module")

parts = []
entries = []
for number, (kind, raw, wrapped) in enumerate(payloads):
    parts.extend([array(f"original_{number}", raw), array(f"candidate_{number}", wrapped)])
    entries.append(f'  {{original_{number}, sizeof(original_{number}), candidate_{number}, sizeof(candidate_{number}), "{kind} module replaced (variant {number})\\r\\n"}},\n')
parts.append("typedef struct { const unsigned char *original; unsigned long long original_size; "
             "const unsigned char *candidate; unsigned long long candidate_size; const char *message; } UltimateSkipPayload;\n")
parts.append("static const UltimateSkipPayload module_payloads[] = {\n" + "".join(entries) + "};\n")
(destination / "payload.h").write_text("".join(parts))
print(f"Prepared {len(payloads)} exact-match client module payloads in {destination}")
