use super::{ParsedConditionKind, parse::parse_i32_args};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellGroup {
    Attack,
    Debuff,
    Buff,
}

impl SpellGroup {
    fn parse(args: &[String]) -> Option<Self> {
        let [tags] = args else {
            return None;
        };
        match tags.as_str() {
            "1,2" => Some(Self::Attack),
            "3" => Some(Self::Debuff),
            "4" => Some(Self::Buff),
            _ => None,
        }
    }

    pub fn count(
        self,
        source_uid: i64,
        managers: &crate::engine::manager::BattleManagers,
        require_max: bool,
    ) -> i32 {
        let mut counts = [0_i32; 3];
        let team = managers.buff.team_type(source_uid);
        for card in managers.card.hand() {
            let Some(skill_id) = card.skill_id else {
                continue;
            };
            // Ultimates and precasts still in the hand contribute their tags.
            if card
                .uid
                .is_some_and(|uid| managers.buff.team_type(uid) != team)
            {
                continue;
            }
            let tag = match managers.catalog().skill_effect_tag(skill_id) {
                1 | 2 => Self::Attack,
                3 => Self::Debuff,
                4 => Self::Buff,
                _ => continue,
            };
            counts[tag as usize] += 1;
        }
        let count = counts[self as usize];
        if require_max {
            i32::from(count > 0 && counts.iter().all(|&n| n <= count))
        } else {
            count
        }
    }
}

pub fn max_effect_tag(_: i32, _: &str, args: &[String]) -> Option<ParsedConditionKind> {
    Some(ParsedConditionKind::MaxCardEffectTag(SpellGroup::parse(
        args,
    )?))
}

pub fn effect_tag_count(_: i32, _: &str, args: &[String]) -> Option<ParsedConditionKind> {
    Some(ParsedConditionKind::CardEffectTagCount(SpellGroup::parse(
        args,
    )?))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnchorOrder {
    Earlier,
    Later,
}

pub fn anchor_later(_: i32, _: &str, args: &[String]) -> Option<ParsedConditionKind> {
    matches!(args, [side] if side == "1")
        .then_some(ParsedConditionKind::CardAnchor(AnchorOrder::Later))
}

pub fn anchor_earlier(_: i32, _: &str, args: &[String]) -> Option<ParsedConditionKind> {
    matches!(args, [side] if side == "2")
        .then_some(ParsedConditionKind::CardAnchor(AnchorOrder::Earlier))
}

pub fn current_enchant(_: i32, _: &str, args: &[String]) -> Option<ParsedConditionKind> {
    Some(ParsedConditionKind::CurrentCardEnchant {
        enchant_id: args.first()?.parse().ok()?,
    })
}

pub fn hand_skill_presence(_: i32, _: &str, args: &[String]) -> Option<ParsedConditionKind> {
    Some(ParsedConditionKind::HandSkillPresence(parse_i32_args(
        args,
    )?))
}

pub fn hand_skill_presence_one(_: i32, _: &str, args: &[String]) -> Option<ParsedConditionKind> {
    let [skill_id, minimum, mode] = args else {
        return None;
    };
    if minimum != "1" || mode != "1" {
        return None;
    }
    let skill_id = skill_id.parse().ok()?;
    (skill_id > 0).then_some(ParsedConditionKind::HandSkillPresence(vec![skill_id]))
}

pub fn round_used_minimum_rank(_: i32, _: &str, args: &[String]) -> Option<ParsedConditionKind> {
    let values = parse_i32_args(args)?;
    let [minimum_rank, threshold] = values.as_slice() else {
        return None;
    };
    ((2..=3).contains(minimum_rank) && *threshold > 0).then_some(
        ParsedConditionKind::RoundUsedMinimumRank {
            minimum_rank: *minimum_rank,
            threshold: *threshold,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_exact_enchant_or_any_rewrite_marker() {
        assert_eq!(
            current_enchant(760212, "CurUseCardEnchant", &["0".into()]),
            Some(ParsedConditionKind::CurrentCardEnchant { enchant_id: 0 })
        );
        assert_eq!(
            current_enchant(760402, "CurUseCardEnchant", &["10011".into()]),
            Some(ParsedConditionKind::CurrentCardEnchant { enchant_id: 10011 })
        );
    }

    #[test]
    fn parses_round_incantation_rank_and_count() {
        assert_eq!(
            round_used_minimum_rank(622304, "RoundUseSkillLevel", &["2".into(), "2".into()]),
            Some(ParsedConditionKind::RoundUsedMinimumRank {
                minimum_rank: 2,
                threshold: 2,
            })
        );
        assert!(
            round_used_minimum_rank(622304, "RoundUseSkillLevel", &["1".into(), "2".into()])
                .is_none()
        );
        assert!(
            round_used_minimum_rank(622304, "RoundUseSkillLevel", &["2".into(), "0".into()])
                .is_none()
        );
    }
}
