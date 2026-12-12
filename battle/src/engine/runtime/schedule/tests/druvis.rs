use super::*;
use crate::engine::{
    entity::attr::AttrId,
    skill::action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
};

fn unit(uid: i64, position: i32, attack: i32) -> FightEntityInfo {
    FightEntityInfo {
        uid: Some(uid),
        team_type: Some(if uid > 0 { 1 } else { 2 }),
        position: Some(position),
        current_hp: Some(100_000),
        attr: Some(HeroAttribute {
            hp: Some(100_000),
            attack: Some(attack),
            defense: Some(500),
            mdefense: Some(if uid == 10 { 800 } else { 400 }),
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
        duration: Some(-1),
        count: Some(1),
        ..Default::default()
    }
}

fn fight(ally_buff: Option<i32>, enemy_buff: Option<(i32, i32)>) -> Fight {
    Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![
                FightEntityInfo {
                    model_id: Some(3003),
                    ..unit(10, 1, 2_000)
                },
                FightEntityInfo {
                    model_id: Some(3056),
                    buffs: ally_buff.into_iter().map(|id| status(30, id, 1)).collect(),
                    ..unit(11, 2, 1_000)
                },
            ],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                buffs: enemy_buff
                    .into_iter()
                    .map(|(id, layer)| status(40, id, layer))
                    .collect(),
                ..unit(-1, 1, 1_000)
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn druvis_seeds_use_team_average_then_clear_and_snapshot_the_reward() {
    let game = crate::test_support::game_data();
    for (seed, layers, bonus) in [(30030202, 1, 0), (30030204, 2, 0), (30030210, 3, 180)] {
        let fight = fight(None, Some((seed, layers)));
        let pool = TargetPool::from_fight(&fight);
        let catalog = SkillEffectCatalog::from_fight(game, &fight);
        let mut managers = BattleManagers::seeded(&fight);
        let mut rng = RoundDeterminism::with_seed(42);
        run_attacker_round_end(
            &mut managers,
            &pool,
            &catalog,
            &mut rng,
            TargetContext::default(),
        )
        .unwrap();
        run_after_ai_round_end(
            &mut managers,
            &pool,
            &catalog,
            &mut rng,
            TargetContext::default(),
        )
        .unwrap();
        assert_eq!(
            managers.hp.current(-1),
            100_000 - 1_500 * 4 * layers,
            "seed {seed}"
        );
        assert!(!managers.buff.has_buff_id(-1, seed));
        for ally in [10, 11] {
            assert_eq!(managers.origin_attribute(ally, AttrId::DmgBonus), bonus);
        }
    }
}

#[test]
fn druvis_shares_her_stats_and_only_retaining_attackers_preserve_petrification() {
    let game = crate::test_support::game_data();
    let cast = |buff, petrified: bool| {
        let fight = fight(buff, petrified.then_some((4020, 1)));
        let pool = TargetPool::from_fight(&fight);
        let mut catalog = SkillEffectCatalog::from_fight(game, &fight);
        catalog.extend_roots(game, [30560111], []);
        let mut managers = BattleManagers::seeded(&fight);
        if buff == Some(300301434) {
            assert_eq!(managers.origin_attribute(11, AttrId::Attack), 1_060);
            assert_eq!(
                buff_act::attr_from_entity::active_delta(&managers, 11, AttrId::DmgBonus),
                100
            );
        }
        managers
            .attribute
            .add(-1, AttrId::CriticalResistRate, 2_000);
        let mut skill = SkillInvocation::from(SkillRequest {
            source_uid: 11,
            skill_id: 30560111,
        });
        skill.mode = SkillExecutionMode::Active;
        skill.target = SkillTarget::Explicit(-1);
        drain::run_action(
            &mut managers,
            &pool,
            &catalog,
            &mut RoundDeterminism::with_seed(42),
            TargetContext::default(),
            [],
            skill,
        )
        .unwrap();
        (
            100_000 - managers.hp.current(-1),
            managers.buff.has_buff_id(-1, 4020),
        )
    };
    assert!(!cast(None, true).1);
    assert!(cast(Some(30560112), true).1);
    let (enhanced, retained) = cast(Some(300301434), true);
    assert!(retained);
    assert!(enhanced > cast(Some(300301434), false).0);
}
