"""Write a portable sample from the server advisor snapshot regression test."""
import json
import sys
from pathlib import Path

def trim(node, ids):
    if isinstance(node, list):
        return [trim(v, ids) for v in node]
    if not isinstance(node, dict):
        return node
    result = {}
    for k, v in node.items():
        if k in ("equipUid", "userId", "sourceUid", "fromUid", "skinId", "trialEquip"):
            continue
        if k == "uid" and "buffId" in node:
            continue
        if k in ("nextUltimates", "ultimates"):
            v = [ids[u] for u in v if u in ids]
        if k in ("uid", "target", "targetUid", "choiceUid") and v is not None:
            if k != "target" or node.get("skillId") != 30010701:
                v = ids.get(v, 0)
        result[k] = trim(v, ids)
    return result


def example(file):
    frame = json.loads(Path(file).read_bytes())
    assert frame["event"] == "ready" and frame["plans"]
    frame.update(pid=0, timestampMs=0, fightId=1)
    ids = {}
    for role in ("attacker", "defender"):
        for unit in frame["teams"][role]["front"]:
            ids[unit["uid"]] = unit["position"] * (1 if role == "attacker" else -1)
    return trim(frame, ids)


root = Path(__file__).resolve().parents[1] / "assets"
if sys.argv[1] == "--teams":
    path = root / "examples.json"
    data = [example(p) for p in sys.argv[2:]]
    assert len(data) == 10
else:
    path = root / "demo.json"
    data = example(sys.argv[1])
path.write_bytes(json.dumps(data, ensure_ascii=False, separators=(",", ":")).encode() + b"\n")
