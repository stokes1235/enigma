use crate::engine::{
    event::payload::BattleEvent,
    manager::{
        BattleManagers,
        buff::{ActiveBuffFeature, BuffActInfoMarkerResult, BuffCommand, BuffSetState},
        toughness::{STANDARD_DAMAGE_RATE_PERMILLE, ToughnessRecord, ToughnessRecover},
    },
    skill::{
        behavior::{classify::BehaviorKind, registry as behavior_registry},
        buff_act::registry::BuffActKind,
        rule::{
            CommandOrigin, RuleDomain,
            output::{BattleCommand, RuleOp},
        },
        subscriber::BuffActSubscriber,
    },
};

pub(super) fn on_break(
    managers: &BattleManagers,
    subscriber: &BuffActSubscriber,
    event: &BattleEvent,
) -> Option<Vec<RuleOp>> {
    let BattleEvent::ToughnessBroken { target_uid, .. } = event else {
        return None;
    };
    if !subscriber.owner_alive
        || subscriber.owner_uid != *target_uid
        || !managers.toughness.is_broken(*target_uid)
    {
        return Some(Vec::new());
    }
    timer_ops(
        managers,
        super::command_origin(subscriber)?,
        *target_uid,
        subscriber.buff_uid,
        0,
    )
}

pub(super) fn recover_rule_ops(
    managers: &BattleManagers,
    feature: &ActiveBuffFeature,
) -> Option<Vec<RuleOp>> {
    let [_, config_effect] = feature.values.as_slice() else {
        return None;
    };
    let target_uid = feature.owner_uid;
    if !feature.owner_alive || !managers.toughness.is_broken(target_uid) {
        return Some(Vec::new());
    }

    // If the bar broke before the defender's actions, its round-start skills
    // still see the break. A break after those actions can recover at the next
    // defender start. An extra player round leaves the displayed round unchanged.
    let wait = managers.toughness.broke_this_round(target_uid);
    let origin = super::feature_command_origin(feature)?;
    let mut ops = timer_ops(
        managers,
        origin,
        target_uid,
        feature.buff_uid,
        i32::from(wait),
    )?;
    if !wait {
        ops.push(RuleOp::Command(BattleCommand::ToughnessRecover(
            ToughnessRecover {
                origin,
                target_uid,
                config_effect: *config_effect,
            },
        )));
    }
    Some(ops)
}

fn timer_ops(
    managers: &BattleManagers,
    origin: CommandOrigin,
    target_uid: i64,
    buff_uid: i64,
    timer: i32,
) -> Option<Vec<RuleOp>> {
    let act_id = origin.key.opcode;
    let mut info = managers.buff.snapshot(target_uid, buff_uid)?.act_info;
    let row = sonettobuf::BuffActInfo {
        act_id: Some(act_id),
        param: vec![timer],
        str_param: Some(String::new()),
    };
    match info.iter_mut().find(|row| row.act_id == Some(act_id)) {
        Some(existing) => *existing = row,
        None => info.push(row),
    }
    Some(vec![
        RuleOp::Command(BattleCommand::Buff(BuffCommand::SetInternalState(
            BuffSetState {
                origin,
                target_uid,
                buff_uid,
                ex_info: None,
                params: None,
                act_info: Some(info),
            },
        ))),
        RuleOp::BuffActInfoMarker(BuffActInfoMarkerResult {
            target_uid,
            buff_uid,
            act_id,
            params: vec![timer],
            str_param: Some(String::new()),
            team_type: 0,
        }),
    ])
}

pub fn transaction_rule_ops(
    managers: &BattleManagers,
    event: &BattleEvent,
) -> Vec<(ActiveBuffFeature, RuleOp)> {
    let BattleEvent::HpLost {
        origin,
        target_uid,
        amount,
        ..
    } = event
    else {
        return Vec::new();
    };
    if origin.domain != RuleDomain::Behavior
        || behavior_registry::find_key(origin.key.opcode, origin.key.type_name)
            .is_none_or(|definition| definition.kind != BehaviorKind::ToughnessOverflowDamage)
        || !managers.toughness.is_broken(*target_uid)
    {
        return Vec::new();
    }

    managers
        .buff
        .active_features(&managers.hp)
        .into_iter()
        .filter(|feature| {
            feature.owner_uid == *target_uid
                && super::is_kind(feature, BuffActKind::ToughnessOverflowRecord)
        })
        .min_by_key(|feature| feature.buff_uid)
        .map(|feature| {
            (
                feature,
                RuleOp::Command(BattleCommand::ToughnessRecord(ToughnessRecord {
                    target_uid: *target_uid,
                    damage: *amount,
                    rate_permille: STANDARD_DAMAGE_RATE_PERMILLE,
                })),
            )
        })
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::skill::rule::{CommandOrigin, DefinitionKey};
    use sonettobuf::{BuffInfo, Fight, FightEntityInfo, FightTeam};

    fn managers() -> BattleManagers {
        crate::test_support::init_config();
        let mut managers = BattleManagers::seeded(&Fight {
            defender: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(-1),
                    current_hp: Some(1_000),
                    toughness_value: Some(1),
                    toughness_point: Some(1),
                    is_broken: Some(false),
                    buffs: vec![BuffInfo {
                        uid: Some(20),
                        buff_id: Some(116_362_200),
                        from_uid: Some(-1),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        });
        managers.toughness.reduce(-1, 1, true);
        managers
    }

    fn hp_lost(key: DefinitionKey) -> BattleEvent {
        BattleEvent::HpLost {
            origin: CommandOrigin {
                domain: RuleDomain::Behavior,
                key,
            },
            source_uid: -1,
            skill_id: 116_362_200,
            target_uid: -1,
            amount: 203_000,
            from_attack: false,
            buff_uid: None,
        }
    }

    #[test]
    fn exact_overflow_loss_routes_to_the_toughness_manager() {
        let ops = transaction_rule_ops(
            &managers(),
            &hp_lost(DefinitionKey::new(60_310, "LostLife")),
        );

        assert!(matches!(
            ops.as_slice(),
            [(
                ActiveBuffFeature {
                    buff_id: 116_362_200,
                    ..
                },
                RuleOp::Command(BattleCommand::ToughnessRecord(ToughnessRecord {
                    target_uid: -1,
                    damage: 203_000,
                    rate_permille: STANDARD_DAMAGE_RATE_PERMILLE,
                }))
            )]
        ));
    }

    #[test]
    fn another_lost_life_opcode_does_not_share_the_route() {
        assert!(
            transaction_rule_ops(
                &managers(),
                &hp_lost(DefinitionKey::new(30_005, "LostLife"))
            )
            .is_empty()
        );
    }

    #[test]
    fn automatic_recovery_waits_until_the_round_after_break() {
        let mut managers = managers();
        managers.buff.add(&managers.hp, -1, -1, 118350001, 1);
        let feature = managers
            .buff
            .active_features_for_owner(&managers.hp, -1)
            .into_iter()
            .find(|feature| feature.act_id() == Some(1102))
            .unwrap();

        let same_round = recover_rule_ops(&managers, &feature).unwrap();
        assert!(matches!(same_round.as_slice(), [
            RuleOp::Command(BattleCommand::Buff(BuffCommand::SetInternalState(_))),
            RuleOp::BuffActInfoMarker(marker),
        ] if marker.params == [1]));

        managers.toughness.begin_round(2);
        let next_round = recover_rule_ops(&managers, &feature).unwrap();
        assert!(matches!(
            next_round.as_slice(),
            [
                RuleOp::Command(BattleCommand::Buff(BuffCommand::SetInternalState(_))),
                RuleOp::BuffActInfoMarker(marker),
                RuleOp::Command(BattleCommand::ToughnessRecover(ToughnessRecover {
                    target_uid: -1,
                    config_effect: 0,
                    ..
                })),
            ] if marker.params == [0]
        ));
    }
}
