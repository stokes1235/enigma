"""Rebuild the offline MUIP name index from matching client and server tables."""

import argparse
import json
from pathlib import Path


TABLES = (
    "item", "currency", "character", "skin", "equip", "power_item",
    "block_package", "insight_item", "character_destiny_facets_consume",
    "cloth", "room_building", "special_block", "antique",
)


def rows(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("excel2json", type=Path)
    parser.add_argument("language_zh", type=Path)
    args = parser.parse_args()
    language = dict(rows(args.language_zh))
    names = {"Player EXP": "玩家经验"}
    for table in TABLES:
        for row in rows(args.excel2json / (table + ".json")):
            key = row["name"]
            if key in language and language[key]:
                names[key] = language[key]
    output = Path(__file__).resolve().parents[1] / "gameserver/res/muip_names_zh.json"
    output.parent.mkdir(exist_ok=True)
    output.write_text(json.dumps(names, ensure_ascii=False, sort_keys=True, indent=2) + "\n",
                      encoding="utf-8")
    print(f"Indexed {len(names)} names")


if __name__ == "__main__":
    main()
