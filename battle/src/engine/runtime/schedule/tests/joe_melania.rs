use super::*;
use crate::engine::{
    entity::attr::AttrId,
    skill::action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
};

fn joe_ultimate_fight(skill: i32, enemy_burn: i32) -> Fight {
    let attr = HeroAttribute {
        hp: Some(1_000_000),
        attack: Some(1_000),
        ..Default::default()
    };
    let hero = |uid, model, position| FightEntityInfo {
        uid: Some(uid),
        model_id: Some(model),
        position: Some(position),
        team_type: Some(1),
        current_hp: Some(1_000_000),
        attr: Some(attr),
        ..Default::default()
    };
    Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![
                FightEntityInfo {
                    ex_skill: Some(skill),
                    ex_point: Some(5),
                    ex_point_max: Some(5),
                    passive_skill: if skill / 100 == 309411 {
                        vec![30941143, 30940151, 30941162]
                    } else {
                        vec![30940143, 30940151, 30940162]
                    },
                    buffs: vec![BuffInfo {
                        uid: Some(41),
                        buff_id: Some(4150001),
                        from_uid: Some(10),
                        layer: Some(6),
                        count: Some(1),
                        ..Default::default()
                    }],
                    ..hero(10, 3094, 1)
                },
                hero(20, 3062, 2),
            ],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: [-1, -2]
                .into_iter()
                .enumerate()
                .map(|(position, uid)| FightEntityInfo {
                    uid: Some(uid),
                    model_id: Some(1001),
                    position: Some(position as i32 + 1),
                    team_type: Some(2),
                    current_hp: Some(1_000_000),
                    attr: Some(attr),
                    buffs: if uid == -1 && enemy_burn > 0 {
                        vec![BuffInfo {
                            uid: Some(42),
                            buff_id: Some(4150001),
                            from_uid: Some(10),
                            layer: Some(enemy_burn),
                            count: Some(1),
                            ..Default::default()
                        }]
                    } else {
                        vec![]
                    },
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn joe_ultimate_copies_burn_resolves_overflow_and_grants_team_bonus() {
    init_config();
    for skill in [30940131, 30940132, 30941131, 30941132] {
        let mut damage_by_burn = Vec::new();
        for enemy_burn in [0, 28] {
            let fight = joe_ultimate_fight(skill, enemy_burn);
            let pool = TargetPool::from_fight(&fight);
            let mut managers = BattleManagers::seeded(&fight);
            let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
            let mut random = RoundDeterminism::with_seed(42);
            assert!(
                catalog
                    .issues(skill)
                    .iter()
                    .all(|issue| !issue.reason.is_blocking()),
                "skill {skill}: {:?}",
                catalog.issues(skill)
            );
            run_start(
                crate::catalog::BattleCatalog::new(config::configs::get()),
                &mut managers,
                &pool,
                &catalog,
                &mut random,
                TargetContext::default(),
                CardSetup {
                    hand: vec![],
                    draw_pile: vec![],
                    deck_num: 0,
                },
                0,
            )
            .unwrap();
            let mut invocation: SkillInvocation = SkillRequest {
                source_uid: 10,
                skill_id: skill,
            }
            .into();
            invocation.mode = SkillExecutionMode::Active;
            invocation.target = SkillTarget::Explicit(-1);
            let result = drain::run_action(
                &mut managers,
                &pool,
                &catalog,
                &mut random,
                TargetContext::default(),
                [],
                invocation,
            )
            .unwrap();
            let damage_main = 1_000_000 - managers.hp.current(-1);
            let damage_other = 1_000_000 - managers.hp.current(-2);
            eprintln!(
                "joe skill {skill}: damage={damage_main}/{damage_other} burn={}/{}/{} bonus={}/{}",
                managers.buff.buff_id_or_type_amount(10, 4150001),
                managers.buff.buff_id_or_type_amount(-1, 4150001),
                managers.buff.buff_id_or_type_amount(-2, 4150001),
                managers.persistent_attribute_delta(10, AttrId::DmgBonus),
                managers.persistent_attribute_delta(20, AttrId::DmgBonus)
            );
            assert!(
                damage_main == damage_other && damage_other > 0,
                "skill {skill} must apply the main target's overflow to the whole attack"
            );
            assert_eq!(
                managers.buff.buff_id_or_type_amount(10, 4150001),
                6,
                "ultimate must not add burn to J"
            );
            assert_eq!(
                managers.buff.buff_id_or_type_amount(-1, 4150001),
                (enemy_burn + 6).min(30),
                "primary burn must respect its 30 layer cap"
            );
            assert_eq!(
                managers.buff.buff_id_or_type_amount(-2, 4150001),
                6,
                "secondary target must receive copied burn"
            );
            if skill / 100 == 309411 {
                assert_eq!(managers.buff.buff_id_or_type_amount(10, 30940004), 1);
                assert_eq!(managers.buff.buff_id_or_type_amount(20, 30940004), 1);
                assert_eq!(
                    managers.persistent_attribute_delta(20, AttrId::DmgBonus),
                    150,
                    "6 burn * 2.5% should grant 15% damage bonus"
                );
            }
            crate::engine::packet::timeline::project(&result.frames)
                .expect("ultimate timeline must serialize");
            damage_by_burn.push(damage_main);
        }
        assert!(
            damage_by_burn[1] > damage_by_burn[0],
            "skill {skill} must increase damage when the main target's burn overflows: {damage_by_burn:?}"
        );
    }
}

#[test]
fn joe_portrait_euphoria_ultimate_is_selected_and_played_as_a_card() {
    use crate::engine::entity::{builder::EntityBuilder, input::HeroBuildInput};
    init_config();
    let input = HeroBuildInput {
        uid: 10,
        user_id: 1,
        hero_id: 3094,
        skin: 309401,
        level: 180,
        rank: 4,
        ex_skill_level: 5,
        destiny_stone: 309401,
        destiny_rank: 4,
        ..Default::default()
    };
    let mut joe = EntityBuilder::new(input, 1, 1, false).build().unwrap();
    assert_eq!(joe.ex_skill, Some(30941132));
    assert!(joe.passive_skill.contains(&30941143));
    let mut fight = joe_ultimate_fight(30941132, 28);
    let example = &fight.attacker.as_ref().unwrap().entitys[0];
    joe.attr = example.attr;
    joe.base_attr = example.attr;
    joe.current_hp = example.current_hp;
    joe.ex_point = Some(5);
    joe.ex_point_max = Some(5);
    joe.buffs = example.buffs.clone();
    fight.attacker.as_mut().unwrap().entitys[0] = joe;
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut random = RoundDeterminism::with_seed(42);
    run_start(
        crate::catalog::BattleCatalog::new(config::configs::get()),
        &mut managers,
        &pool,
        &catalog,
        &mut random,
        TargetContext::default(),
        CardSetup {
            hand: vec![],
            draw_pile: vec![],
            deck_num: 0,
        },
        0,
    )
    .unwrap();
    let card = crate::engine::manager::card::pool::card_for(
        &fight.attacker.as_ref().unwrap().entitys[0],
        Some(30941132),
    )
    .unwrap();
    managers
        .execute_card(CardCommand::Setup(CardSetup {
            hand: vec![card],
            draw_pile: vec![],
            deck_num: 1,
        }))
        .unwrap();
    let result = run_player_action_queue(
        &mut managers,
        &pool,
        &catalog,
        &mut random,
        TargetContext::default(),
        [CardPlay {
            origin: CARD_PLAY_ORIGIN,
            hand_index: 0,
            target_uid: Some(-1),
            chosen_skill_id: None,
            choice: None,
            recorded_skill: None,
        }],
        1,
        crate::engine::manager::emitter::UID,
    )
    .unwrap();
    assert!(managers.hp.current(-1) < 1_000_000);
    assert!(managers.hp.current(-2) < 1_000_000);
    assert_eq!(managers.buff.buff_id_or_type_amount(10, 4150001), 6);
    assert_eq!(managers.buff.buff_id_or_type_amount(-1, 4150001), 30);
    assert_eq!(managers.buff.buff_id_or_type_amount(-2, 4150001), 6);
    assert_eq!(managers.ex_point.get(10), 0);
    crate::engine::packet::timeline::project(&result.frames).unwrap();
}

fn melania_fight() -> Fight {
    use crate::engine::entity::{builder::EntityBuilder, input::HeroBuildInput};
    let hero = HeroBuildInput {
        uid: 10,
        user_id: 1,
        hero_id: 3062,
        skin: 306201,
        level: 180,
        rank: 4,
        ex_skill_level: 5,
        destiny_stone: 306201,
        destiny_rank: 4,
        ..Default::default()
    };
    let mut melania = EntityBuilder::new(hero, 1, 1, false).build().unwrap();
    let attr = HeroAttribute {
        hp: Some(1_000_000),
        attack: Some(1_000),
        ..Default::default()
    };
    melania.current_hp = Some(1_000_000);
    melania.attr = Some(attr);
    melania.base_attr = Some(attr);
    Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![
                melania,
                FightEntityInfo {
                    uid: Some(20),
                    model_id: Some(1002),
                    position: Some(2),
                    team_type: Some(1),
                    current_hp: Some(1_000_000),
                    attr: Some(attr),
                    ex_point: Some(0),
                    ex_point_max: Some(5),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                model_id: Some(1001),
                position: Some(1),
                team_type: Some(2),
                current_hp: Some(1_000_000),
                attr: Some(attr),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn start_melania() -> (
    Fight,
    TargetPool,
    BattleManagers,
    SkillEffectCatalog,
    RoundDeterminism,
) {
    init_config();
    let fight = melania_fight();
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut random = RoundDeterminism::with_seed(19);
    run_start(
        crate::catalog::BattleCatalog::new(config::configs::get()),
        &mut managers,
        &pool,
        &catalog,
        &mut random,
        TargetContext::default(),
        CardSetup {
            hand: vec![],
            draw_pile: vec![],
            deck_num: 0,
        },
        0,
    )
    .unwrap();
    (fight, pool, managers, catalog, random)
}

#[test]
fn melania_euphoria_activates_passives_and_scales_ultimate() {
    let (fight, pool, mut managers, catalog, mut random) = start_melania();
    let melania = &fight.attacker.as_ref().unwrap().entitys[0];
    assert_eq!(melania.ex_skill, Some(30620138));
    assert_eq!(
        managers.ex_point.get(10),
        5,
        "euphoria four grants five opening Moxie"
    );
    assert!(
        managers.buff.has_buff_id_or_type(20, 30620132),
        "allies receive the Moxie storage aura"
    );
    let mut attack: SkillInvocation = SkillRequest {
        source_uid: 10,
        skill_id: melania.skill_group1[0],
    }
    .into();
    attack.mode = SkillExecutionMode::Active;
    attack.target = SkillTarget::Explicit(-1);
    drain::run_action(
        &mut managers,
        &pool,
        &catalog,
        &mut random,
        TargetContext::default(),
        [],
        attack,
    )
    .unwrap();
    assert_eq!(
        managers.buff.buff_id_or_type_amount(-1, 30620111),
        1,
        "active attack applies Moxie Extraction"
    );

    let mut damages = Vec::new();
    for _ in 0..2 {
        let before = managers.hp.current(-1);
        let mut ultimate: SkillInvocation = SkillRequest {
            source_uid: 10,
            skill_id: 30620138,
        }
        .into();
        ultimate.mode = SkillExecutionMode::Active;
        ultimate.target = SkillTarget::Explicit(-1);
        let result = drain::run_action(
            &mut managers,
            &pool,
            &catalog,
            &mut random,
            TargetContext::default(),
            [],
            ultimate,
        )
        .unwrap();
        damages.push(before - managers.hp.current(-1));
        crate::engine::packet::timeline::project(&result.frames).unwrap();
    }
    assert_eq!(
        managers.buff.buff_id_or_type_amount(10, 30620121),
        4,
        "two ultimates grant two Insight stacks each"
    );
    assert_eq!(
        managers.buff.buff_id_or_type_amount(20, 30620121),
        4,
        "Insight applies to the entire team"
    );
    assert!(
        damages[1] > damages[0],
        "the second ultimate must benefit from existing Insight stacks: {damages:?}"
    );
    assert_eq!(
        damages,
        vec![8_640, 12_052],
        "two existing stacks add 100% base skill rate and 24% ultimate might"
    );
}

#[test]
fn melania_euphoria_stores_team_overflow_until_round_end() {
    use crate::engine::manager::ex_point::{ExPointChange, ExPointCommand};
    let (_, pool, mut managers, catalog, mut random) = start_melania();
    let origin = CommandOrigin {
        domain: RuleDomain::Behavior,
        key: DefinitionKey::new(20002, "AddExPoint"),
    };
    let change = |delta| {
        RuleOp::Command(BattleCommand::ExPoint(ExPointCommand::Change(
            ExPointChange {
                origin,
                source_uid: 20,
                target_uid: 20,
                delta,
                config_effect: 0,
                effect_type: 0,
            },
        )))
    };
    drain::run_command_group(
        &mut managers,
        &pool,
        &catalog,
        &mut random,
        TargetContext::default(),
        [change(8)],
    )
    .unwrap();
    let bank_uid = managers
        .buff
        .buff_id_or_type_uid(20, 30620132)
        .expect("team storage aura");
    let stored = |managers: &BattleManagers| {
        managers
            .buff
            .snapshot(20, bank_uid)
            .unwrap()
            .act_common_params
            .unwrap_or_default()
    };
    assert_eq!(managers.ex_point.get(20), 5);
    assert_eq!(stored(&managers), "806#3");
    drain::run_command_group(
        &mut managers,
        &pool,
        &catalog,
        &mut random,
        TargetContext::default(),
        [change(-3)],
    )
    .unwrap();
    assert_eq!(managers.ex_point.get(20), 2);
    run_post_action_refill_settlement(
        &mut managers,
        &pool,
        &catalog,
        &mut random,
        TargetContext::default(),
    )
    .unwrap();
    assert_eq!(
        managers.ex_point.get(20),
        2,
        "bank should not replenish before enemy actions"
    );
    run_after_ai_round_end(
        &mut managers,
        &pool,
        &catalog,
        &mut random,
        TargetContext::default(),
    )
    .unwrap();
    assert_eq!(managers.ex_point.get(20), 5);
    assert_eq!(stored(&managers), "806#0");
}
