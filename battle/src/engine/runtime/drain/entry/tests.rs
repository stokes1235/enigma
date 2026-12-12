use super::{SetupFrameContainer, context_for_setup_stage};
use crate::engine::skill::{
    condition::registry::SetupFrameScope, rule::SetupStage, target::TargetContext,
};

#[test]
fn round_transition_conditions_read_the_completed_round() {
    let context = context_for_setup_stage(
        TargetContext {
            current_round: 2,
            ..Default::default()
        },
        SetupStage::RoundTransitionStart,
    );

    assert_eq!(context.current_round, 1);
    assert_eq!(
        context_for_setup_stage(context, SetupStage::RoundStart).current_round,
        1
    );
}

#[test]
fn tower_interval_uses_completed_round_when_evaluating_its_teammate_gate() {
    crate::test_support::init_config();
    let fight = sonettobuf::Fight {
        attacker: Some(sonettobuf::FightTeam {
            entitys: vec![sonettobuf::FightEntityInfo {
                uid: Some(10), team_type: Some(1), current_hp: Some(100), ..Default::default()
            }], ..Default::default()
        }), ..Default::default()
    };
    let pool = crate::engine::skill::target::TargetPool::from_fight(&fight);
    let mut managers = crate::engine::manager::BattleManagers::seeded(&fight);
    let conditions = crate::engine::skill::condition::parse_conditions(config::configs::get(), "24102&45102#2#2");
    let matches = |next_round, managers: &crate::engine::manager::BattleManagers| {
        let context = context_for_setup_stage(TargetContext { current_round: next_round, ..Default::default() }, SetupStage::RoundTransitionStart);
        crate::engine::skill::condition::evaluate::conditions_match(&conditions, 10, &[10], Some(managers), &pool, context)
    };
    assert!(!matches(2, &managers));
    assert!(matches(3, &managers));
    assert!(!matches(4, &managers));
    assert!(matches(5, &managers));
    managers.hp.lose(10, 100, 0);
    assert!(!matches(5, &managers));
}

#[test]
fn round_phase_owns_entity_scope_without_changing_registry_scope() {
    assert!(!SetupFrameContainer::Standalone.owns_entity_scope(Some(SetupFrameScope::Entity), 10));
    assert!(SetupFrameContainer::Standalone.owns_entity_scope(Some(SetupFrameScope::Side), 10));
    assert!(SetupFrameContainer::RoundPhase.owns_entity_scope(Some(SetupFrameScope::Entity), 10));
}

#[test]
fn opening_round_phase_roots_entity_scope() {
    assert!(
        SetupFrameContainer::OpeningRoundPhase
            .roots_entity_scope(Some(SetupFrameScope::Entity), 10)
    );
    assert!(
        !SetupFrameContainer::OpeningRoundPhase.roots_entity_scope(Some(SetupFrameScope::Side), 10)
    );
}

#[test]
fn side_rule_owner_uses_the_setup_side_frame() {
    assert!(SetupFrameContainer::Standalone.owns_entity_scope(
        Some(SetupFrameScope::Entity),
        crate::engine::fight::rules::DEFENDER_SIDE_UID,
    ));
}
