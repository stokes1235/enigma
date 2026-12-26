"""Build the offline display index from a matching local Enigma configuration.

python advisor/tools/names.py --config data/excel2json \
  --zh <language/language_zh.json> --supplement <dir-with-cn-names-files>
Only labels, skill ranks and coarse display categories go into the output.
"""
import argparse
import json
import re
from pathlib import Path


ROOT = Path(__file__).resolve().parent.parent
INTERNAL = re.compile(
    r"§|无需翻译|测试|不显示|隐藏|占位符|占位用|特效|子buff|标记buff|记录buff|上buff|"
    r"^内部|^被动增益$|^language_|^[?？…._\-\s]+$",
    re.IGNORECASE,
)
TAG = re.compile(r"<[^<>]*>|\{[^{}]*\}")


def read(file):
    return json.loads(file.read_text(encoding="utf-8-sig"))


def clean(text):
    text = " ".join(TAG.sub("", text or "").split())
    if INTERNAL.search(text) or len(text) > 32:
        return ""
    return text


def classify(effect, desc):
    """Use descriptions first. showTag alone does not distinguish single and AoE."""
    first = desc[:50]
    if first.startswith(("单体攻击", "单体伤害", "单体追击", "1-target attack")):
        return "单攻"
    if first.startswith(("群体攻击", "群体伤害", "群体追击", "Mass attack")):
        return "群攻"
    if first.startswith(("单体削弱", "群体削弱", "群体减益", "单体减益", "减益咒语")):
        return "减益"
    tag = effect.get("showTag")
    target = effect.get("logicTarget", "").split("#")[0]
    if tag == 6 or re.match(r"(单体|自我|群体)治疗", first):
        return "治疗"
    if tag == 5:
        return "反制"
    if tag == 9:
        return "吟诵"
    if tag == 4 or re.match(r"(单体|自我|群体)(增强|增幅|强化|增益)", first):
        if "护盾" in first or "shield" in first.lower():
            return "群盾" if first.startswith(("群体", "Mass ")) else "护盾"
        if first.startswith(("单体", "群体")):
            return "增益"
        return "自身" if target == "103" else "增益"
    if tag in (1, 2, 3):
        if target in ("201", "202", "213"):
            return "群攻"
        if target in ("1", "206", "207", "208", "210", "222", "230"):
            return "单攻"
        if tag == 3:
            return "减益"
    if target == "103" and tag:
        return "自身"
    return "特殊" if tag else ""


def build(cfg, zh, supplement):
    def table(name):
        return read(cfg / (name + ".json"))[1]

    def index(name):
        return {row["id"]: row for row in table(name)}

    language = dict(table("language_en"))
    if zh:
        language.update(read(zh)[1])
    if supplement and (supplement / "muip-translation-additions.json").is_file():
        language.update(read(supplement / "muip-translation-additions.json"))

    def translated(text):
        return language.get(text, "") if text.startswith("language_") else text

    def label(row):
        return clean(translated(row.get("name", "")))

    def items(name):
        local = {}
        if supplement:
            local = {r["id"]: clean(r["name"]) for r in read(supplement / f"cn-names-{name}.json")}
        return {
            row["id"]: local.get(row["id"]) or label(row) or clean(row.get("nameEng") or row.get("name_en"))
            for row in table(name)
        }

    heroes = items("character")
    equips = items("equip")
    skins = {r["id"]: label(r) for r in table("monster_skin")}
    for skin in table("skin"):
        skins[skin["id"]] = heroes.get(skin["characterId"]) or label(skin)

    monsters = {}
    for row in table("monster"):
        priority = clean(translated(row["highPriorityName"])) or clean(row["highPriorityNameEng"])
        title = priority or skins.get(row["skinId"])
        if title:
            monsters[row["id"]] = title

    buffs = {}
    for row in table("skill_buff"):
        if not row["isNoShow"] and (title := label(row)):
            buffs[row["id"]] = title

    # Portrait/rank variants often use the same icon as the base incantation.
    # New releases can have no Chinese *or* English string yet.
    slots = {}
    for row in table("character"):
        for group in row["skill"].split("|"):
            key, *ids = re.split(r"[#,]", group)
            if key in ("1", "2"):
                for skill_id in ids:
                    slots[int(skill_id)] = "一技能" if key == "1" else "二技能"
        if row["exSkill"]:
            slots[row["exSkill"]] = "至终的仪式"

    effects = index("skill_effect")
    skills = {}
    for row in table("skill"):
        effect = effects.get(row["skillEffect"], {})
        title = label(row)
        if not title:
            title = slots.get(row["icon"]) or slots.get(row["id"]) or ""
            if effect.get("isBigSkill"):
                title = "至终的仪式"
        if not title and not row["skillRank"] and not effect.get("showTag"):
            continue
        category = classify(effect, translated(effect.get("desc", "")))
        skills[row["id"]] = [title, row["skillRank"], category]
    return dict(hero=heroes, equip=equips, monster=monsters, buff=buffs, skill=skills)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--config", type=Path, default=ROOT.parent / "data" / "excel2json")
    parser.add_argument("--zh", type=Path, help="Matching local language_zh.json")
    parser.add_argument("--supplement", type=Path, help="Local cn-names-character.json and cn-names-equip.json directory")
    parser.add_argument("--output", type=Path, default=ROOT / "assets" / "names.json")
    args = parser.parse_args()
    data = build(args.config, args.zh, args.supplement)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    encoded = json.dumps(data, ensure_ascii=False, separators=(",", ":"), sort_keys=True).encode()
    args.output.write_bytes(encoded + b"\n")
    print(f"{args.output} ({len(encoded) + 1:,} bytes)")
    for key, mapping in data.items():
        named = sum(bool(row[0] if key == "skill" else row) for row in mapping.values())
        print(f"{key}: {named:,} named / {len(mapping):,} indexed")


if __name__ == "__main__":
    main()
