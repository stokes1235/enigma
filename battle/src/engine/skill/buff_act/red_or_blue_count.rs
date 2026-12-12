use crate::engine::{
    event::payload::BattleEvent,
    manager::{
        BattleManagers,
        buff::{BuffCommand, BuffSetState},
    },
    skill::{
        action::{SkillInvocation, SkillRequest},
        rule::output::{BattleCommand, RuleOp},
        subscriber::BuffActSubscriber,
    },
};
use sonettobuf::effect_type_enum::EffectType;

// The final cell is the configured list of statuses whose duration can be
// extended. Keep it in the parsed feature; the point counter only needs the
// first three values and does not imply that status extension is implemented.
pub fn parse_area(args: &[String]) -> Option<Vec<i32>> {
    if args.len() != 4 {
        return None;
    }
    let mut result = args[..3]
        .iter()
        .map(|v| v.parse::<i32>())
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    result.extend(
        args[3]
            .split(',')
            .map(|v| v.parse::<i32>())
            .collect::<Result<Vec<_>, _>>()
            .ok()?,
    );
    Some(result)
}

pub fn supports_area(args: &[i32]) -> bool {
    matches!(
        args,
        [3 | 4, 1, 1, 1, 2, 3, 5, 6] | [3 | 4, 1, 1, 1, 2, 3, 5, 6, 10]
    )
}

pub(crate) fn card_area_width(managers: &BattleManagers, team: i32) -> usize {
    managers
        .buff
        .active_features(&managers.hp)
        .into_iter()
        .filter(|feature| {
            super::feature_kind(feature) == Some(super::registry::BuffActKind::CardAreaRedOrBlue)
        })
        .filter(|feature| managers.entity.team_type(feature.owner_uid) == Some(team))
        .filter_map(|feature| {
            feature
                .values
                .get(1)
                .and_then(|width| usize::try_from(*width).ok())
        })
        .max()
        .unwrap_or_default()
}

pub(crate) fn card_area_duration(managers: &BattleManagers, team: i32) -> Option<(i32, u32)> {
    managers
        .buff
        .active_features(&managers.hp)
        .into_iter()
        .filter(|feature| {
            super::feature_kind(feature) == Some(super::registry::BuffActKind::CardAreaRedOrBlue)
        })
        .filter(|feature| managers.entity.team_type(feature.owner_uid) == Some(team))
        .filter_map(|feature| {
            let delta = *feature.values.get(3)?;
            let mask = feature
                .values
                .get(4..)?
                .iter()
                .filter_map(|id| u32::try_from(*id).ok())
                .filter_map(|id| 1_u32.checked_shl(id))
                .fold(0, |mask, bit| mask | bit);
            (delta > 0 && mask != 0).then_some((delta, mask))
        })
        .max_by_key(|(delta, _)| *delta)
}

// The client places hand index 0 on the right. Red is 宣威 (2), blue is
// 安众 (1), and an overlapping card adds half of each (3).
pub(crate) fn card_area_color(hand_len: usize, index: usize, width: usize) -> i32 {
    if width == 0 || index >= hand_len {
        return 0;
    }
    let right = index < width;
    let left = hand_len - index <= width;
    match (right, left) {
        (true, true) => 3,
        (true, false) => 2,
        (false, true) => 1,
        _ => 0,
    }
}

pub fn supports(args: &[i32]) -> bool {
    matches!(args, [threshold, justice, peace, balance]
        if *threshold > 0 && [justice, peace, balance].iter().all(|skill_id| **skill_id > 0))
}

pub(crate) fn points_twice(managers: &BattleManagers, owner_uid: i64, selector: i32) -> i32 {
    let Some((buff_uid, act_id, _)) = managers
        .buff
        .buff_act_carrier(owner_uid, super::registry::BuffActKind::RedOrBlueCount)
    else {
        return 0;
    };
    let Some(buff) = managers.buff.snapshot(owner_uid, buff_uid) else {
        return 0;
    };
    let Some(colors) = parse(buff.act_common_params.as_deref(), act_id) else {
        return 0;
    };
    let (justice, peace) = totals(&colors);
    match selector {
        1 => peace,
        2 => justice,
        3 => justice + peace,
        _ => 0,
    }
}

pub fn append(current: Option<&str>, act_id: i32, color: i32, count: i32) -> Option<String> {
    if !(1..=3).contains(&color) || count <= 0 {
        return None;
    }
    let mut colors = parse(current, act_id)?;
    colors.extend(std::iter::repeat_n(color, count as usize));
    Some(format_state(act_id, &colors))
}

pub fn rule_ops(
    managers: &BattleManagers,
    subscriber: &BuffActSubscriber,
    event: &BattleEvent,
) -> Option<Vec<RuleOp>> {
    let BattleEvent::AllyAction(action) = event else {
        return None;
    };
    if action.card_index <= 0
        || action.mode != crate::engine::skill::action::SkillExecutionMode::Active
    {
        return Some(Vec::new());
    }
    let [threshold, justice_skill, peace_skill, balance_skill] = subscriber.args.as_slice() else {
        return None;
    };
    let buff = managers
        .buff
        .snapshot(subscriber.owner_uid, subscriber.buff_uid)?;
    let mut colors = parse(
        buff.act_common_params.as_deref(),
        subscriber.key.definition.opcode,
    )?;
    // Only an actually selected normal hand card contributes a region point;
    // nested follow-ups must not recursively grant more points.
    if let Some(color) = managers
        .card
        .played()
        .iter()
        .find(|played| {
            played.card_index == action.card_index && played.caster_uid == action.source_uid
        })
        .and_then(|played| played.card.area_red_or_blue)
        .filter(|color| (1..=3).contains(color))
    {
        colors.push(color);
    }
    let delta = managers.buff.buff_act_scalar(
        subscriber.owner_uid,
        super::registry::BuffActKind::RedOrBlueChangeTrigger,
    );
    let threshold = usize::try_from(threshold.saturating_add(delta).max(1)).ok()?;
    if colors.len() < threshold {
        let params = if colors.is_empty() {
            String::new()
        } else {
            format_state(subscriber.key.definition.opcode, &colors)
        };
        if buff.act_common_params.as_deref().unwrap_or_default() == params {
            return Some(Vec::new());
        }
        return Some(vec![RuleOp::Command(BattleCommand::Buff(
            BuffCommand::SetStateSnapshot(BuffSetState {
                origin: super::command_origin(subscriber)?,
                target_uid: subscriber.owner_uid,
                buff_uid: subscriber.buff_uid,
                params: Some(params),
                act_info: None,
                ex_info: None,
            }),
        ))]);
    }

    let (consumed, remaining) = colors.split_at(threshold);
    let (justice_twice, peace_twice) = totals(consumed);
    let skill_id = match justice_twice.cmp(&peace_twice) {
        std::cmp::Ordering::Greater => *justice_skill,
        std::cmp::Ordering::Less => *peace_skill,
        std::cmp::Ordering::Equal => *balance_skill,
    };
    let origin = super::command_origin(subscriber)?;
    let params = if remaining.is_empty() {
        String::new()
    } else {
        format_state(subscriber.key.definition.opcode, remaining)
    };

    Some(vec![
        // Keep only the spent points available while the follow-up evaluates
        // its per-point conditions. The final snapshot restores any overflow.
        RuleOp::Command(BattleCommand::Buff(BuffCommand::SetStateSnapshot(
            BuffSetState {
                origin,
                target_uid: subscriber.owner_uid,
                buff_uid: subscriber.buff_uid,
                params: Some(format_state(subscriber.key.definition.opcode, consumed)),
                act_info: None,
                ex_info: None,
            },
        ))),
        RuleOp::EffectMarker {
            target_uid: subscriber.owner_uid,
            effect_type: EffectType::Redorbluecountexskill as i32,
            effect_num: 0,
            effect_num1: None,
            config_effect: 0,
            reserve_id: Some(i64::from(skill_id)),
            reserve_str: Some(format!(
                "{}#{}",
                decimal_half(justice_twice),
                decimal_half(peace_twice)
            )),
        },
        RuleOp::Skill(SkillInvocation::from(SkillRequest {
            source_uid: subscriber.owner_uid,
            skill_id,
        })),
        RuleOp::Command(BattleCommand::Buff(BuffCommand::SetStateSnapshot(
            BuffSetState {
                origin,
                target_uid: subscriber.owner_uid,
                buff_uid: subscriber.buff_uid,
                params: Some(params),
                act_info: None,
                ex_info: None,
            },
        ))),
    ])
}

fn parse(current: Option<&str>, act_id: i32) -> Option<Vec<i32>> {
    let Some(current) = current.filter(|current| !current.is_empty()) else {
        return Some(Vec::new());
    };
    let mut parts = current.split('#');
    (parts.next()?.parse::<i32>().ok()? == act_id).then_some(())?;
    parts
        .map(|color| {
            color
                .parse::<i32>()
                .ok()
                .filter(|color| (1..=3).contains(color))
        })
        .collect()
}

fn format_state(act_id: i32, colors: &[i32]) -> String {
    std::iter::once(act_id.to_string())
        .chain(colors.iter().map(i32::to_string))
        .collect::<Vec<_>>()
        .join("#")
}

fn totals(colors: &[i32]) -> (i32, i32) {
    colors
        .iter()
        .fold((0, 0), |(justice, peace), color| match color {
            1 => (justice, peace + 2),
            2 => (justice + 2, peace),
            3 => (justice + 1, peace + 1),
            _ => (justice, peace),
        })
}

fn decimal_half(value: i32) -> String {
    format!("{}.{}", value / 2, if value % 2 == 0 { 0 } else { 5 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{event::kind::EventKind, skill::subscriber};
    use sonettobuf::{BuffInfo, Fight, FightEntityInfo, FightTeam};

    #[test]
    fn appends_exact_color_codes_to_the_buff_owned_state() {
        assert_eq!(append(None, 897, 1, 1).as_deref(), Some("897#1"));
        assert_eq!(
            append(Some("897#1#1"), 897, 3, 1).as_deref(),
            Some("897#1#1#3")
        );
        assert!(append(Some("896#1"), 897, 2, 1).is_none());
    }

    #[test]
    fn region_selection_matches_the_clients_reversed_hand_order_and_overlap() {
        assert_eq!(
            (0..8).map(|i| card_area_color(8, i, 3)).collect::<Vec<_>>(),
            [2, 2, 2, 0, 0, 1, 1, 1]
        );
        assert_eq!(
            (0..5).map(|i| card_area_color(5, i, 3)).collect::<Vec<_>>(),
            [2, 2, 3, 1, 1]
        );
        assert_eq!(card_area_color(1, 0, 3), 3);
        assert_eq!(card_area_color(5, 0, 0), 0);
    }

    #[test]
    fn overlap_contributes_half_a_point_to_each_color_without_rounding() {
        crate::test_support::init_config();
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(1),
                    team_type: Some(1),
                    current_hp: Some(1),
                    buffs: vec![BuffInfo {
                        uid: Some(10),
                        buff_id: Some(31100142),
                        from_uid: Some(1),
                        duration: Some(3),
                        act_common_params: Some("897#2#3".into()),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let managers = BattleManagers::seeded(&fight);
        assert_eq!(points_twice(&managers, 1, 2), 3);
        assert_eq!(points_twice(&managers, 1, 1), 1);
        assert_eq!(points_twice(&managers, 1, 3), 4);
    }

    #[test]
    fn captured_sequence_selects_peace_and_preserves_live_totals() {
        let colors = [1, 1, 3, 2, 1, 3];
        assert_eq!(totals(&colors), (4, 8));
        assert_eq!(decimal_half(4), "2.0");
        assert_eq!(decimal_half(8), "4.0");
    }

    #[test]
    fn captured_threshold_clears_state_marks_totals_and_casts_peace_skill() {
        crate::test_support::init_config();
        let wire = super::super::wire::find(897, "RedOrBlueCount")
            .expect("captured counter must own its wire markers");
        assert_eq!(
            wire.markers(super::super::wire::WirePhase::Add),
            &[EffectType::Redorbluecount as i32]
        );
        assert_eq!(
            wire.markers(super::super::wire::WirePhase::Refresh),
            &[EffectType::Redorbluecountchange as i32]
        );
        assert_eq!(
            wire.snapshot_reserve_str(Some("897#1#1#3")),
            Some("1#1#3".to_owned())
        );
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(1),
                    team_type: Some(1),
                    current_hp: Some(1),
                    buffs: vec![BuffInfo {
                        uid: Some(1195),
                        buff_id: Some(31100551),
                        from_uid: Some(1),
                        act_common_params: Some("897#1#1#3#2#1#3".to_owned()),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let managers = BattleManagers::seeded(&fight);
        let subscriber = subscriber::for_active_buffs(&managers, EventKind::AllyAction)
            .into_iter()
            .find(|subscriber| subscriber.key.definition.opcode == 897)
            .expect("captured counter buff must subscribe to allied actions");

        let ops = rule_ops(
            &managers,
            &subscriber,
            &BattleEvent::AllyAction(crate::engine::skill::action::ActionEvent {
                card_index: 1,
                mode: crate::engine::skill::action::SkillExecutionMode::Active,
                ..Default::default()
            }),
        )
        .expect("captured counter state must resolve");

        assert!(matches!(
            ops.as_slice(),
            [
                RuleOp::Command(BattleCommand::Buff(BuffCommand::SetStateSnapshot(state))),
                RuleOp::EffectMarker {
                    effect_type,
                    reserve_id: Some(31100563),
                    reserve_str: Some(totals),
                    ..
                },
                RuleOp::Skill(invocation),
                RuleOp::Command(BattleCommand::Buff(BuffCommand::SetStateSnapshot(cleared))),
            ] if state.params.as_deref() == Some("897#1#1#3#2#1#3")
                && cleared.params.as_deref() == Some("")
                && *effect_type == EffectType::Redorbluecountexskill as i32
                && totals == "2.0#4.0"
                && invocation.plan.skill_id == 31100563
        ));
    }
}
