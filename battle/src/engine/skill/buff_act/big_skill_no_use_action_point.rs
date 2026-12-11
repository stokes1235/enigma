use crate::engine::{
    event::payload::BattleEvent,
    manager::{
        BattleManagers,
        buff::{ActiveBuffFeature, BuffCommand, BuffRemove, BuffRemoveSelector},
    },
    skill::{
        effect::SkillEffectCatalog,
        rule::output::{BattleCommand, RuleOp},
        subscriber::BuffActSubscriber,
    },
};

pub fn supports(args: &[i32]) -> bool {
    args.is_empty()
}

pub fn consume_rule_op(managers: &BattleManagers, feature: &ActiveBuffFeature) -> Option<RuleOp> {
    managers
        .buff
        .snapshot(feature.owner_uid, feature.buff_uid)?;
    Some(RuleOp::Command(BattleCommand::Buff(BuffCommand::Remove(
        BuffRemove {
            origin: super::feature_command_origin(feature)?,
            target_uid: feature.owner_uid,
            selector: BuffRemoveSelector::Uid(feature.buff_uid),
        },
    ))))
}

pub fn rule_ops(
    managers: &BattleManagers,
    catalog: &SkillEffectCatalog,
    subscriber: &BuffActSubscriber,
    event: &BattleEvent,
) -> Option<Vec<RuleOp>> {
    let BattleEvent::AllyAction(action) = event else {
        return None;
    };
    if action.source_uid != subscriber.owner_uid || !catalog.is_big_skill(action.skill_id) {
        return Some(Vec::new());
    }
    // Noire's rank-three euphoria grants this for the whole fight; the same
    // opcode on Charon's single-use buff still consumes that buff normally.
    if subscriber.buff_id == 31110205 {
        return Some(Vec::new());
    }
    let feature = managers
        .buff
        .active_features(&managers.hp)
        .into_iter()
        .find(|feature| feature.buff_uid == subscriber.buff_uid)?;
    consume_rule_op(managers, &feature).map(|op| vec![op])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::skill::buff_act::{is_kind, registry::BuffActKind};
    use crate::engine::{event::kind::EventKind, skill::action::ActionEvent};
    use sonettobuf::{BuffInfo, Fight, FightEntityInfo, FightTeam};

    #[test]
    fn completed_owner_ultimate_consumes_the_exact_buff_instance() {
        crate::test_support::init_config();
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(10),
                    current_hp: Some(100),
                    buffs: vec![BuffInfo {
                        uid: Some(2),
                        buff_id: Some(31280116),
                        from_uid: Some(10),
                        count: Some(1),
                        layer: Some(1),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let managers = BattleManagers::seeded(&fight);
        let features = managers.buff.active_features(&managers.hp);
        assert!(
            features
                .iter()
                .any(|feature| is_kind(feature, BuffActKind::BigSkillNoUseActPoint)),
            "features={features:?}"
        );
        let subscribers =
            crate::engine::skill::subscriber::for_active_buffs(&managers, EventKind::AllyAction);
        let [subscriber] = subscribers.as_slice() else {
            panic!("expected exact 946 subscriber")
        };
        let event = BattleEvent::AllyAction(ActionEvent {
            source_uid: 10,
            target_uid: -1,
            skill_id: 31280131,
            skill_slot: 3,
            is_attack: true,
            rank: 1,
            skill_type: 0,
            effect_tag: 1,
            additional_moxie: 0,
            extra_skill_kind: 0,
            assassinate: false,
            ..Default::default()
        });

        assert!(matches!(
            rule_ops(
                &managers,
                crate::engine::skill::effect::catalog::global(),
                subscriber,
                &event,
            )
            .unwrap()
            .as_slice(),
            [RuleOp::Command(BattleCommand::Buff(BuffCommand::Remove(
                BuffRemove {
                    target_uid: 10,
                    selector: BuffRemoveSelector::Uid(2),
                    ..
                }
            )))]
        ));
    }

    #[test]
    fn noire_euphoria_ultimate_discount_persists_after_use() {
        crate::test_support::init_config();
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(10),
                    current_hp: Some(100),
                    buffs: vec![BuffInfo {
                        uid: Some(2),
                        buff_id: Some(31110205),
                        from_uid: Some(10),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let managers = BattleManagers::seeded(&fight);
        let subscribers =
            crate::engine::skill::subscriber::for_active_buffs(&managers, EventKind::AllyAction);
        let subscriber = subscribers.iter().find(|s| s.buff_id == 31110205).unwrap();
        let event = BattleEvent::AllyAction(ActionEvent {
            source_uid: 10,
            skill_id: 31110131,
            ..Default::default()
        });
        assert_eq!(
            rule_ops(
                &managers,
                crate::engine::skill::effect::catalog::global(),
                subscriber,
                &event
            ),
            Some(Vec::new())
        );
    }
}
