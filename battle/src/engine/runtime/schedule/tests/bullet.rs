use super::*;
use crate::engine::{
    entity::attr::AttrId,
    skill::action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
};

fn unit(uid: i64, position: i32, model: i32) -> FightEntityInfo {
    FightEntityInfo {
        uid: Some(uid),
        model_id: Some(model),
        position: Some(position),
        team_type: Some(if uid > 0 { 1 } else { 2 }),
        current_hp: Some(100_000),
        attr: Some(HeroAttribute {
            hp: Some(100_000),
            attack: Some(1_000),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn loaded(uid: i64, owner: i64, id: i32, count: i32) -> BuffInfo {
    BuffInfo {
        uid: Some(uid),
        from_uid: Some(owner),
        buff_id: Some(id),
        count: Some(count),
        duration: Some(-1),
        ..Default::default()
    }
}

struct Battle {
    managers: BattleManagers,
    pool: TargetPool,
    catalog: SkillEffectCatalog,
    rng: RoundDeterminism,
}

impl Battle {
    fn new(tennant: Vec<i32>, diamonds: i32, duncan: bool, rounds: &[i32]) -> Self {
        let game = crate::test_support::game_data();
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![
                    FightEntityInfo {
                        skill_group1: vec![30430111, 30430112, 30430113],
                        skill_group2: vec![30430121, 30430122, 30430123],
                        ex_skill: Some(304301311),
                        passive_skill: tennant,
                        buffs: if diamonds > 0 {
                            vec![loaded(100, 10, 722502, diamonds)]
                        } else {
                            vec![]
                        },
                        ..unit(10, 1, 3043)
                    },
                    FightEntityInfo {
                        passive_skill: if duncan {
                            vec![31030140, 31030141]
                        } else {
                            vec![]
                        },
                        buffs: rounds
                            .iter()
                            .enumerate()
                            .map(|(index, id)| loaded(101 + index as i64, 11, *id, 1))
                            .collect(),
                        ..unit(11, 2, 3103)
                    },
                ],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![unit(-1, 1, 3056)],
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        for uid in [10, 11, -1] {
            managers
                .attribute
                .add(uid, AttrId::CriticalResistRate, 2_000);
        }
        let mut catalog = SkillEffectCatalog::from_fight(game, &fight);
        catalog.extend_roots(
            game,
            [
                30430111, 30430121, 304301311, 31030121, 31030122, 31030123, 30560111,
            ],
            [],
        );
        Self {
            managers,
            pool,
            catalog,
            rng: RoundDeterminism::with_seed(42),
        }
    }

    fn cast(&mut self, source_uid: i64, skill_id: i32, target: i64) -> DrainResult {
        let mut skill = SkillInvocation::from(SkillRequest {
            source_uid,
            skill_id,
        });
        skill.mode = SkillExecutionMode::Active;
        skill.target = SkillTarget::Explicit(target);
        drain::run_action(
            &mut self.managers,
            &self.pool,
            &self.catalog,
            &mut self.rng,
            TargetContext::default(),
            [],
            skill,
        )
        .unwrap()
    }
}

#[test]
fn duncan_loads_the_configured_number_at_each_rank() {
    for (skill, count) in [(31030121, 2), (31030122, 3), (31030123, 5)] {
        let mut battle = Battle::new(vec![], 0, true, &[]);
        battle.cast(11, skill, 11);
        assert!(battle.managers.buff.has_buff_id(11, 31030125));
        assert!(battle.managers.buff.has_buff_id(11, 31030122));
        assert!(battle.managers.buff.has_buff_id(11, 31030123));
        assert_eq!(battle.managers.buff.buff_group_amount(11, 5), count);
    }
}

#[test]
fn duncan_fragment_charge_adds_half_the_holders_attack_once() {
    let mut battle = Battle::new(vec![], 0, false, &[31030123]);
    battle.cast(11, 30560111, -1);
    assert!(!battle.managers.buff.has_buff_id(11, 31030123));
    let after_first = battle.managers.hp.current(-1);
    battle.cast(11, 30560111, -1);
    let second = after_first - battle.managers.hp.current(-1);
    assert_eq!(100_000 - after_first, second + 500);
}

#[test]
fn duncan_intercepts_an_incoming_attack_and_earns_etiquette() {
    let mut battle = Battle::new(vec![], 0, true, &[]);
    battle.cast(11, 31030121, 11);
    let result = battle.cast(-1, 30560111, 11);
    let hits = result
        .events
        .iter()
        .filter_map(|event| match event {
            BattleEvent::Hit(hit) if matches!(hit.skill_id, 31030124 | 30560111) => {
                Some(hit.skill_id)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(hits.first(), Some(&31030124));
    assert!(hits.contains(&30560111));
    assert_eq!(battle.managers.buff.buff_id_amount(11, 90091), 1);
}

#[test]
fn tennant_ultimate_counts_distinct_types_across_the_team() {
    for (rounds, expected) in [
        (vec![], 5_500),
        (vec![31030122], 5_900),
        (vec![31030122, 31030123], 6_300),
    ] {
        let mut battle = Battle::new(vec![], 0, false, &rounds);
        battle.cast(10, 304301311, -1);
        assert_eq!(100_000 - battle.managers.hp.current(-1), expected);
    }
}

#[test]
fn tennant_diamond_threshold_uses_charges_and_rewards_the_team_after_two_triggers() {
    let mut battle = Battle::new(vec![30430144, 30430145], 2, true, &[]);
    battle.cast(11, 30560111, -1);
    assert_eq!(battle.managers.buff.buff_type_amount(10, 8057), 1);
    assert_eq!(battle.managers.hp.shield(10), 0);
    battle.cast(10, 30430111, -1);
    assert_eq!(battle.managers.buff.buff_type_amount(10, 8057), 0);
    assert!(battle.managers.hp.shield(10) > 0);
    assert!(battle.managers.hp.shield(11) > 0);
    assert_eq!(battle.managers.buff.buff_id_amount(11, 90091), 1);
}
