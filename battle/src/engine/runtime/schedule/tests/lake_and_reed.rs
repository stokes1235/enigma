use super::*;
use crate::engine::{
    entity::attr::AttrId,
    skill::{
        action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
        condition::extra::ExtraSkillKind,
    },
};

fn unit(uid: i64, position: i32, model: i32) -> FightEntityInfo {
    FightEntityInfo {
        uid: Some(uid),
        model_id: Some(model),
        position: Some(position),
        team_type: Some(if uid > 0 { 1 } else { 2 }),
        skill_group1: match model {
            3136 => vec![31360111, 31360112, 31360113],
            3056 => vec![30560111, 30560112, 30560113],
            _ => Vec::new(),
        },
        current_hp: Some(10_000),
        attr: Some(HeroAttribute {
            hp: Some(10_000),
            attack: Some(1_000),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn status(uid: i64, id: i32, layers: i32) -> BuffInfo {
    BuffInfo {
        uid: Some(uid),
        from_uid: Some(10),
        buff_id: Some(id),
        layer: Some(layers),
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
    fn new(
        hero: i32,
        passives: Vec<i32>,
        buffs: Vec<BuffInfo>,
        rouge2: bool,
        low_hp: bool,
    ) -> Self {
        let game = crate::test_support::game_data();
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![
                    FightEntityInfo {
                        passive_skill: passives,
                        buffs,
                        current_hp: Some(if low_hp { 1_000 } else { 10_000 }),
                        ..unit(10, 1, hero)
                    },
                    unit(11, 2, 3056),
                ],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![unit(-1, 1, 3056)],
                ..Default::default()
            }),
            custom_data: if rouge2 {
                vec![sonettobuf::CustomData {
                    r#type: Some(sonettobuf::custom_data::CustomDataType::Rouge2 as i32),
                    data: Some(r#"{"attrFinalVal":{}}"#.into()),
                }]
            } else {
                vec![]
            },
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
            [31360111, 31360121, 31360131, 31380121, 31380131, 30560111],
            [],
        );
        let mut rng = RoundDeterminism::with_seed(42);
        run_start(
            managers.catalog(),
            &mut managers,
            &pool,
            &catalog,
            &mut rng,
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
        if hero == 3136 {
            managers.card = crate::engine::manager::card::CardManager::new(
                [(10, 31360111), (11, 30560111)]
                    .into_iter()
                    .map(|(uid, skill_id)| CardInfo {
                        uid: Some(uid),
                        skill_id: Some(skill_id),
                        ..Default::default()
                    })
                    .collect(),
            );
            managers.card.seed(&fight);
        }
        Self {
            managers,
            pool,
            catalog,
            rng,
        }
    }

    fn cast(&mut self, source_uid: i64, skill_id: i32, target: i64, extra: bool) -> DrainResult {
        let mut skill = SkillInvocation::from(SkillRequest {
            source_uid,
            skill_id,
        });
        skill.mode = SkillExecutionMode::Active;
        skill.target = SkillTarget::Explicit(target);
        skill.extra_skill_kind = extra.then_some(ExtraSkillKind::FollowUp);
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
fn lake_mode_enhances_only_rouge2_and_holder_actions_grant_layers_to_the_caster() {
    for (rouge2, debuff, buff) in [(false, 31360003, 31360006), (true, 31360005, 31360007)] {
        let mut battle = Battle::new(3136, vec![31360141], vec![], rouge2, false);
        let count = |battle: &Battle| battle.managers.buff.buff_id_amount(10, 31360010);
        let initial = if rouge2 { 2 } else { 0 };
        assert_eq!(count(&battle), initial);
        assert_eq!(battle.managers.buff.has_buff_id(10, 31360011), rouge2);
        battle.cast(10, 31360111, -1, false);
        assert!(battle.managers.buff.has_buff_id(-1, debuff));
        battle.cast(-1, 30560111, 11, true);
        assert_eq!(count(&battle), initial + 1);
        battle.cast(10, 31360121, 11, false);
        assert!(battle.managers.buff.has_buff_id(11, buff));
        battle.cast(11, 30560111, -1, true);
        assert_eq!(count(&battle), initial + 1);
        battle.cast(11, 30560111, -1, false);
        assert_eq!(count(&battle), initial + 2);
    }
}

#[test]
fn lake_ultimate_strips_shield_before_damage_and_preserves_the_card_upgrade_count() {
    for (rouge2, removed) in [(false, 6_000), (true, 12_000)] {
        let mut buffs = vec![status(100, 31360010, 2)];
        if rouge2 {
            buffs.push(status(101, 31360001, 1));
        }
        let mut battle = Battle::new(3136, vec![31360142], buffs, false, false);
        battle.managers.hp.set_shield(-1, 20_000);
        let result = battle.cast(10, 31360131, -1, false);
        let damage = result
            .events
            .iter()
            .filter_map(|event| match event {
                BattleEvent::Hit(hit) if hit.skill_id == 31360131 => Some(hit.resolved_damage),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(damage, [5_500]);
        assert_eq!(battle.managers.hp.shield(-1), 20_000 - removed - 5_500);
        assert_eq!(battle.managers.hp.current(-1), 10_000);
        assert!(!battle.managers.buff.has_buff_id(10, 31360010));
        assert_eq!(battle.managers.buff.buff_id_amount(10, 31360012), 2);
        run_round_start_split(
            &mut battle.managers,
            &battle.pool,
            &battle.catalog,
            &mut battle.rng,
            TargetContext {
                current_round: 2,
                ..Default::default()
            },
            0,
        )
        .unwrap();
        assert!(!battle.managers.buff.has_buff_id(10, 31360012));
        let upgrades = battle
            .managers
            .card
            .hand()
            .iter()
            .filter_map(|card| match (card.uid?, card.skill_id?) {
                (10, id @ 31360111..=31360113) => Some(id - 31360111),
                (11, id @ 30560111..=30560113) => Some(id - 30560111),
                _ => None,
            })
            .sum::<i32>();
        assert_eq!(upgrades, 2);
    }
}

#[test]
fn reed_advances_one_stage_and_evergreen_holds_the_stage() {
    let mut battle = Battle::new(3138, vec![31380140], vec![], false, false);
    assert!(battle.managers.buff.has_buff_id(10, 31380111));
    for next in [31380112, 31380113, 31380114, 31380111, 31380112] {
        battle.cast(10, 31380121, 10, false);
        for stage in 31380111..=31380114 {
            assert_eq!(
                battle.managers.buff.has_buff_id(10, stage),
                stage == next,
                "stage {next}"
            );
        }
    }
    battle.cast(10, 31380131, 10, false);
    assert!(battle.managers.buff.has_buff_id(11, 31380116));
    battle.cast(10, 31380121, 10, false);
    assert!(battle.managers.buff.has_buff_id(10, 31380112));
}

#[test]
fn reed_survives_a_lethal_hit_in_stage_two_then_resets_and_locks() {
    let mut battle = Battle::new(3138, vec![31380140], vec![], false, true);
    battle.cast(10, 31380121, 10, false);
    battle.cast(-1, 30560111, 10, false);
    assert_eq!(battle.managers.hp.current(10), 3_000);
    assert!(battle.managers.buff.has_buff_id(10, 31380111));
    assert!(battle.managers.buff.has_buff_id(10, 31380121));
    assert!(!battle.managers.buff.has_buff_id(10, 31380112));
}
