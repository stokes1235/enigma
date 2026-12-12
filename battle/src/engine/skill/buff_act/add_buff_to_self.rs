use crate::engine::{
    event::payload::BattleEvent,
    manager::{
        BattleManagers,
        buff::{BuffCommand, BuffGrant},
    },
    skill::{
        action::SkillExecutionMode,
        effect::SkillEffectCatalog,
        rule::output::{BattleCommand, RuleOp},
        subscriber::BuffActSubscriber,
    },
};

pub fn supports(args: &[i32]) -> bool {
    matches!(args, [1, 1, buff_id, 6] if *buff_id > 0)
}

// "Dream Making": count successful enemy status applications made by the
// wearer's own active incantation, and grant its stacking ultimate modifier.
pub fn rule_ops(
    managers: &BattleManagers,
    catalog: &SkillEffectCatalog,
    subscriber: &BuffActSubscriber,
    event: &BattleEvent,
) -> Option<Vec<RuleOp>> {
    if !super::subscriber_is_kind(subscriber, super::registry::BuffActKind::AddBuffToSelf)
        || !supports(&subscriber.args)
    {
        return None;
    }
    let BattleEvent::AllyAction(action) = event else {
        return Some(Vec::new());
    };
    if action.source_uid != subscriber.owner_uid
        || action.mode != SkillExecutionMode::Active
        || catalog.is_big_skill(action.skill_id)
    {
        return Some(Vec::new());
    }
    let [_, _, buff_id, status_id] = subscriber.args.as_slice() else {
        return None;
    };
    let amount = action
        .buff_addition_targets
        .iter()
        .filter_map(|(target_uid, applied_buff_id, amount)| {
            let target_team = managers.entity.team_type(*target_uid)?;
            let status = managers.catalog().buff_status(*applied_buff_id)?;
            (target_team != subscriber.team_type && status as i32 == *status_id)
                .then_some((*amount).max(0))
        })
        .fold(0_i32, i32::saturating_add);
    if amount == 0 {
        return Some(Vec::new());
    }
    Some(vec![RuleOp::Command(BattleCommand::Buff(
        BuffCommand::Grant(BuffGrant {
            origin: super::command_origin(subscriber)?,
            source_uid: subscriber.owner_uid,
            target_uid: subscriber.owner_uid,
            buff_id: *buff_id,
            amount: Some(amount),
            occurrences: 1,
            child_uid_reservations: 0,
        }),
    ))])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{event::kind::EventKind, skill::action::ActionEvent};
    use sonettobuf::{BuffInfo, Fight, FightEntityInfo, FightTeam};

    #[test]
    fn dream_psychube_counts_only_the_wearers_enemy_status_applications() {
        crate::test_support::init_config();
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(10),
                    team_type: Some(1),
                    current_hp: Some(100),
                    buffs: vec![BuffInfo {
                        uid: Some(20),
                        buff_id: Some(434311),
                        from_uid: Some(10),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(-1),
                    team_type: Some(2),
                    current_hp: Some(100),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_game_db(config::configs::get());
        let feature = managers
            .buff
            .active_features_for_owner(&managers.hp, 10)
            .into_iter()
            .find(|feature| {
                super::super::is_kind(feature, super::super::registry::BuffActKind::AddBuffToSelf)
            })
            .unwrap();
        let subscriber =
            super::super::subscriber_from_feature(feature, EventKind::AllyAction).unwrap();
        let event = |source_uid, mode, skill_id| {
            BattleEvent::AllyAction(ActionEvent {
                source_uid,
                mode,
                skill_id,
                buff_addition_targets: vec![(-1, 4150001, 2), (10, 4150001, 1), (-1, 31020112, 1)],
                ..Default::default()
            })
        };
        let output = rule_ops(
            &managers,
            &catalog,
            &subscriber,
            &event(10, SkillExecutionMode::Active, 30230111),
        )
        .unwrap();
        assert!(matches!(
            output.as_slice(),
            [RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(
                BuffGrant {
                    target_uid: 10,
                    buff_id: 434321,
                    amount: Some(2),
                    ..
                }
            )))]
        ));
        assert!(
            rule_ops(
                &managers,
                &catalog,
                &subscriber,
                &event(11, SkillExecutionMode::Active, 30230111)
            )
            .unwrap()
            .is_empty()
        );
        assert!(
            rule_ops(
                &managers,
                &catalog,
                &subscriber,
                &event(10, SkillExecutionMode::Nested, 30230111)
            )
            .unwrap()
            .is_empty()
        );
        assert!(
            rule_ops(
                &managers,
                &catalog,
                &subscriber,
                &event(10, SkillExecutionMode::Active, 31020131)
            )
            .unwrap()
            .is_empty()
        );
    }
}
