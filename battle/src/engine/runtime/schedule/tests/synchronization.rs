use super::*;
use crate::engine::{
    manager::ex_point::SynchronizationEffect,
    skill::action::{ActionEvent, SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
};

fn unit(uid: i64, position: i32, current_hp: i32) -> FightEntityInfo {
    FightEntityInfo {
        uid: Some(uid),
        team_type: Some(if uid > 0 { 1 } else { 2 }),
        position: Some(position),
        current_hp: Some(current_hp),
        attr: Some(HeroAttribute {
            hp: Some(100_000),
            attack: Some(1_000),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn status(uid: i64, id: i32, layer: i32) -> BuffInfo {
    BuffInfo {
        uid: Some(uid),
        from_uid: Some(10),
        buff_id: Some(id),
        layer: Some(layer),
        duration: Some(3),
        count: Some(1),
        ..Default::default()
    }
}

fn setup(
    passive: Vec<i32>,
    initial: i32,
    buffs: Vec<BuffInfo>,
    enemies: Vec<FightEntityInfo>,
) -> (BattleManagers, TargetPool, SkillEffectCatalog) {
    let game = crate::test_support::game_data();
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![
                FightEntityInfo {
                    model_id: Some(3123),
                    ex_point: Some(initial),
                    ex_point_type: Some(2),
                    passive_skill: passive,
                    buffs,
                    ..unit(10, 1, 100_000)
                },
                unit(11, 2, 100_000),
            ],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: enemies,
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let mut catalog = SkillEffectCatalog::from_fight(game, &fight);
    catalog.extend_roots(game, [31230111], []);
    run_start(
        managers.catalog(),
        &mut managers,
        &pool,
        &catalog,
        &mut RoundDeterminism::with_seed(42),
        TargetContext {
            current_round: 1,
            ..Default::default()
        },
        CardSetup {
            hand: vec![],
            draw_pile: vec![],
            deck_num: 0,
        },
        0,
    )
    .unwrap();
    (managers, pool, catalog)
}

#[test]
fn synchronization_guidance_extends_only_the_current_sequence() {
    let (managers, _, _) = setup(
        vec![312301403, 312301801],
        100,
        vec![status(40, 229801, 5)],
        vec![unit(-1, 1, 100_000)],
    );
    assert_eq!(
        managers.ex_point.synchronization_effect(10),
        Some(SynchronizationEffect::AdditionalActions {
            buff_id: 229801,
            cost: 2,
            rate: 25
        })
    );
    assert_eq!(
        managers
            .ex_point
            .synchronization_definition(10)
            .unwrap()
            .action_count,
        6
    );
    assert_eq!(managers.buff.buff_id_amount(10, 229801), 1);
}

#[test]
fn synchronization_ordinary_cast_emits_once_with_the_configured_genesis_rate() {
    let (mut managers, pool, catalog) = setup(
        vec![312301403, 31230190],
        0,
        vec![],
        vec![unit(-1, 1, 100_000)],
    );
    assert!(matches!(
        managers.ex_point.synchronization_effect(10),
        Some(SynchronizationEffect::Genesis {
            base: 3500,
            crit_at: 20,
            ..
        })
    ));
    let mut skill = SkillInvocation::from(SkillRequest {
        source_uid: 10,
        skill_id: 31230111,
    });
    skill.mode = SkillExecutionMode::Active;
    skill.target = SkillTarget::Explicit(-1);
    let result = drain::run_action(
        &mut managers,
        &pool,
        &catalog,
        &mut RoundDeterminism::with_seed(42),
        TargetContext::default(),
        [],
        skill,
    )
    .unwrap();
    let genesis = result
        .outcomes
        .iter()
        .filter_map(|outcome| match outcome {
            crate::engine::runtime::executor::RuleOutcome::Hp(execution)
                if execution.changes.origin.key.opcode == 100008 =>
            {
                Some(-execution.changes.hp?.delta)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    // The on-hit poison is already on the target when SkillCast resolves.
    assert_eq!(managers.buff.buff_group_amount(-1, 7), 1);
    assert_eq!(genesis, [2_040]);
}

#[test]
fn synchronization_ally_kill_selects_lowest_hp_and_copies_poison() {
    let (mut managers, pool, catalog) = setup(
        vec![312301403, 31230173, 31230183],
        0,
        vec![status(40, 229901, 1)],
        vec![
            FightEntityInfo {
                buffs: vec![status(42, 229902, 1)],
                ..unit(-1, 1, 0)
            },
            unit(-2, 2, 100_000),
            unit(-3, 3, 50_000),
        ],
    );
    let death = BattleEvent::AllyAction(ActionEvent {
        source_uid: 11,
        target_uid: -1,
        target_uids: vec![-1],
        kill_count: 1,
        enemy_kill_count: 1,
        skill_id: 30560111,
        is_attack: true,
        ..Default::default()
    });
    drain::run_event(
        &mut managers,
        &pool,
        &catalog,
        &mut RoundDeterminism::with_seed(42),
        TargetContext::default(),
        death,
    )
    .unwrap();
    assert_eq!(managers.hp.current(-2), 100_000);
    assert!(managers.hp.current(-3) < 50_000);
    assert!(managers.ex_point.get(10) >= 15);
    for uid in [-2, -3] {
        assert!(managers.buff.has_buff_id(uid, 229902));
    }
}
