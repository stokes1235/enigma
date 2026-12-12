use super::*;
use crate::engine::{
    entity::passive::Passive,
    manager::{buff::BuffGrant, hp::HurtDamageFromType},
    mechanic::lingering_glow,
    skill::action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
};

fn combatant(uid: i64, model_id: i32, team: i32, position: i32) -> FightEntityInfo {
    FightEntityInfo {
        uid: Some(uid),
        model_id: Some(model_id),
        team_type: Some(team),
        position: Some(position),
        current_hp: Some(1_000_000),
        attr: Some(HeroAttribute {
            hp: Some(1_000_000),
            attack: Some(1_000),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn battle() -> Fight {
    let game = crate::test_support::game_data();
    Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![
                FightEntityInfo {
                    ex_point: Some(5),
                    ex_point_type: Some(0),
                    ex_skill: Some(31390131),
                    skill_group1: vec![31390111, 31390112, 31390113],
                    skill_group2: vec![31390121, 31390122, 31390123],
                    passive_skill: Passive::ranked(game, 3139, 4, 0, None, None)
                        .into_iter()
                        .map(|passive| passive.skill_id)
                        .collect(),
                    ..combatant(10, 3139, 1, 1)
                },
                FightEntityInfo {
                    skill_group1: vec![31100111, 31100112, 31100113],
                    ..combatant(11, 3110, 1, 2)
                },
            ],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![combatant(-1, 1001, 2, 1), combatant(-2, 1001, 2, 2)],
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn standalone_glow_team(
    hero: i32,
    portrait: i32,
) -> (BattleManagers, TargetPool, SkillEffectCatalog) {
    let game = crate::test_support::game_data();
    let stone = hero * 100 + 1;
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                ex_skill_level: Some(portrait),
                destiny_stone: Some(stone),
                destiny_rank: Some(4),
                passive_skill: Passive::ranked(game, hero, 4, portrait, None, Some((stone, 4)))
                    .into_iter()
                    .map(|passive| passive.skill_id)
                    .collect(),
                ..combatant(10, hero, 1, 1)
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![combatant(-1, 1001, 2, 1)],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut catalog = SkillEffectCatalog::from_fight(game, &fight);
    catalog.extend_roots(game, [], [4150001, 31340001]);
    let mut managers = BattleManagers::seeded(&fight);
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
    assert_eq!(
        managers
            .gauge
            .get(lingering_glow::key(1))
            .and_then(|g| g.max),
        Some(750)
    );
    (managers, pool, catalog)
}

#[test]
fn standalone_glow_spathodea_doubles_only_burn() {
    let (mut managers, pool, catalog) = standalone_glow_team(3073, 0);
    let key = lingering_glow::key(1);
    assert!(managers.buff.has_buff_id(10, 30730201));
    for (buff_id, expected) in [(4150001, 20_000), (31340001, 10_000)] {
        let before = managers.gauge.raw_value(key).unwrap();
        drain::run(
            &mut managers,
            &pool,
            &catalog,
            &mut RoundDeterminism::with_seed(42),
            TargetContext::default(),
            [RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(
                BuffGrant {
                    origin: CommandOrigin {
                        domain: RuleDomain::Behavior,
                        key: DefinitionKey::new(1, "AddBuff"),
                    },
                    source_uid: 10,
                    target_uid: -1,
                    buff_id,
                    amount: Some(2),
                    occurrences: 1,
                    child_uid_reservations: 0,
                },
            )))],
        )
        .unwrap();
        assert_eq!(
            managers.gauge.raw_value(key),
            Some(before + expected),
            "buff {buff_id}"
        );
    }
}

#[test]
fn standalone_glow_isolde_stores_and_refunds_the_selected_portrait_rate() {
    use crate::engine::manager::gauge::{GaugeCommand, GaugeOperation};
    for (portrait, buff_id, rate, intermezzo) in
        [(0, 30810301, 50, 30810341), (3, 30810403, 100, 30810401)]
    {
        let (mut managers, pool, catalog) = standalone_glow_team(3081, portrait);
        let key = lingering_glow::key(1);
        let mut rng = RoundDeterminism::with_seed(42);
        managers
            .execute_gauge(GaugeCommand::new(
                CommandOrigin {
                    domain: RuleDomain::Behavior,
                    key: DefinitionKey::new(60254, "AddHeatScaleFromBuff"),
                },
                key,
                GaugeOperation::ChangeValue { delta: 100 },
            ))
            .unwrap();
        let before = managers.gauge.raw_value(key).unwrap();
        let stored = |state: &BattleManagers| {
            state
                .buff
                .active_for(10)
                .filter(|buff| buff.buff_id == Some(buff_id))
                .flat_map(|buff| &buff.act_info)
                .find(|info| info.act_id == Some(1062))
                .and_then(|info| info.param.first().copied())
        };
        let initial = stored(&managers).unwrap_or_default();
        run_round_start_split(
            &mut managers,
            &pool,
            &catalog,
            &mut rng,
            TargetContext {
                current_round: 2,
                ..Default::default()
            },
            0,
        )
        .unwrap();
        let remaining = managers.gauge.raw_value(key).unwrap();
        assert_eq!(remaining, before / 2);
        let refund = initial + (before - remaining) * rate / 1000;
        assert_eq!(stored(&managers), Some(refund), "portrait {portrait}");
        let mut skill = SkillInvocation::from(SkillRequest {
            source_uid: 10,
            skill_id: intermezzo,
        });
        skill.mode = SkillExecutionMode::Active;
        skill.target = SkillTarget::Explicit(-1);
        drain::run_action(
            &mut managers,
            &pool,
            &catalog,
            &mut rng,
            TargetContext::default(),
            [],
            skill,
        )
        .unwrap();
        assert_eq!(stored(&managers), Some(0));
        assert!(managers.gauge.raw_value(key).unwrap() >= remaining + refund);
    }
}

#[test]
fn lorentz_without_beryl_enables_glow_gains_from_burn_and_grants_nonzero_round_buffs() {
    let fight = battle();
    let pool = TargetPool::from_fight(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut managers = BattleManagers::seeded(&fight);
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
            hand: Vec::new(),
            draw_pile: Vec::new(),
            deck_num: 0,
        },
        0,
    )
    .unwrap();
    let key = lingering_glow::key(1);
    assert_eq!(
        managers.gauge.get(key).and_then(|g| g.max),
        Some(750),
        "passives={:?}, buffs={:?}",
        fight.attacker.as_ref().unwrap().entitys[0].passive_skill,
        managers
            .buff
            .active_features(&managers.hp)
            .iter()
            .map(|f| (f.buff_id, f.raw.as_str()))
            .collect::<Vec<_>>()
    );
    assert_eq!(managers.gauge.raw_value(key), Some(0));

    drain::run(
        &mut managers,
        &pool,
        &catalog,
        &mut rng,
        TargetContext::default(),
        [RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(
            BuffGrant {
                origin: CommandOrigin {
                    domain: RuleDomain::Behavior,
                    key: DefinitionKey::new(1, "AddBuff"),
                },
                source_uid: 10,
                target_uid: -2,
                buff_id: 4150001,
                amount: Some(20),
                occurrences: 1,
                child_uid_reservations: 0,
            },
        )))],
    )
    .unwrap();
    assert_eq!(managers.gauge.raw_value(key), Some(50_000));
    let (start, _) = run_round_start_split(
        &mut managers,
        &pool,
        &catalog,
        &mut rng,
        TargetContext {
            current_round: 2,
            ..Default::default()
        },
        0,
    )
    .unwrap();
    assert_eq!(managers.gauge.raw_value(key), Some(25_000));
    let projected = crate::engine::packet::timeline::project_for_version(&start.frames, 7).unwrap();
    for uid in [10, 11] {
        // Lorentz snapshots the round-start value before the vessel's depletion.
        for (buff_id, delta) in [(31390171, 13), (31390172, 5)] {
            let buff = managers
                .buff
                .active_for(uid)
                .find(|b| b.buff_id == Some(buff_id))
                .unwrap();
            let value = buff
                .act_info
                .iter()
                .find(|info| info.act_id == Some(1053))
                .unwrap();
            assert_eq!(value.param, [delta], "buff {buff_id} on {uid}");
            assert!(
                has_effect(&projected, &|effect| {
                    effect.target_id == Some(uid)
                        && effect
                            .buff_act_info
                            .as_ref()
                            .is_some_and(|info| info == value)
                }),
                "the buff value must reach the client"
            );
        }
    }
}

#[test]
fn lorentz_glow_and_standard_damage_up_keep_the_stronger_status() {
    use crate::engine::{entity::attr::AttrId, manager::buff::BuffGrantChild};

    let mut managers = BattleManagers::seeded(&battle());
    let origin = CommandOrigin {
        domain: RuleDomain::Behavior,
        key: DefinitionKey::new(1, "AddBuff"),
    };
    let standard = BuffCommand::Grant(BuffGrant {
        origin,
        source_uid: 11,
        target_uid: 11,
        buff_id: 400401,
        amount: None,
        occurrences: 1,
        child_uid_reservations: 0,
    });
    let glow = |points| {
        BuffCommand::GrantStateful(BuffGrantChild {
            origin,
            source_uid: 10,
            target_uid: 11,
            buff_id: 31390175,
            amount: None,
            params: None,
            act_info: buff_act::attr_by_heat_scale::snapshot(31390175, points),
        })
    };
    for (command, expected_buff, expected_bonus) in [
        (standard.clone(), 400401, 150),
        (glow(0), 400401, 150),
        (glow(100), 400401, 150),
        (glow(600), 31390175, 900),
        (standard, 31390175, 900),
    ] {
        managers.execute_buff(command).unwrap();
        let active = managers
            .buff
            .active_for(11)
            .filter_map(|buff| buff.buff_id)
            .collect::<Vec<_>>();
        assert_eq!(active, [expected_buff]);
        assert_eq!(
            managers.persistent_attribute_delta(11, AttrId::DmgBonus),
            expected_bonus
        );
    }
}

#[test]
fn lorentz_rank_two_and_three_apply_recorded_damage_through_the_action_queue() {
    use crate::engine::manager::{
        card::{CardAddPrecast, EnchantedType, temp::runtime_precast_card},
        gauge::{GaugeCommand, GaugeOperation},
    };
    for (skill_id, rate, printed) in [
        (31390112, 35, false),
        (31390113, 70, true),
        (31390115, 36, true),
        (31390116, 72, false),
        (31390118, 37, false),
        (31390119, 74, true),
    ] {
        let mut fight = battle();
        fight.attacker.as_mut().unwrap().entitys[0]
            .skill_group1
            .push(skill_id);
        let pool = TargetPool::from_fight(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut managers = BattleManagers::seeded(&fight);
        let mut rng = RoundDeterminism::with_seed(42);
        let mut ally_attack = |managers: &mut BattleManagers| {
            let mut invocation = SkillInvocation::from(SkillRequest {
                source_uid: 11,
                skill_id: 31100111,
            });
            invocation.mode = SkillExecutionMode::Active;
            invocation.target = SkillTarget::Explicit(-2);
            drain::run_action(
                managers,
                &pool,
                &catalog,
                &mut rng,
                TargetContext::default(),
                [],
                invocation,
            )
            .unwrap();
        };
        ally_attack(&mut managers);
        managers.begin_reaction_round();
        assert_eq!(managers.hp.skill_damage_from_sources(-2, &[11]), 0);
        ally_attack(&mut managers);
        managers.begin_action_round();
        let previous = managers.hp.skill_damage_from_sources(-2, &[11]);
        assert!(
            previous > 0,
            "opening incantation damage belongs to this round"
        );
        let glow = lingering_glow::key(1);
        for operation in [
            GaugeOperation::Enable { max: Some(750) },
            GaugeOperation::AccumulateRawValue {
                amount: 125_000,
                stream: 1,
            },
        ] {
            managers
                .execute_gauge(GaugeCommand::new(CARD_PLAY_ORIGIN, glow, operation))
                .unwrap();
        }
        managers
            .execute_card(CardCommand::Setup(CardSetup {
                hand: (!printed)
                    .then_some(CardInfo {
                        uid: Some(10),
                        skill_id: Some(skill_id),
                        ..Default::default()
                    })
                    .into_iter()
                    .collect(),
                draw_pile: Vec::new(),
                deck_num: 0,
            }))
            .unwrap();
        if printed {
            let mut card = runtime_precast_card(&managers, 10, skill_id);
            card.enchants.push(sonettobuf::CardEnchant {
                enchant_id: Some(EnchantedType::Lorenz.id()),
                duration: Some(1),
                ..Default::default()
            });
            managers
                .execute_card(CardCommand::AddPrecast(CardAddPrecast {
                    origin: CARD_PLAY_ORIGIN,
                    card,
                }))
                .unwrap();
        }
        let hp_before = managers.hp.current(-2);
        let result = run_player_action_queue(
            &mut managers,
            &pool,
            &catalog,
            &mut rng,
            TargetContext::default(),
            [CardPlay {
                origin: CARD_PLAY_ORIGIN,
                hand_index: 0,
                target_uid: Some(-2),
                chosen_skill_id: None,
                choice: None,
                recorded_skill: None,
            }],
            1,
            crate::engine::manager::emitter::UID,
        )
        .unwrap();
        let direct = managers.hp.skill_damage_from_sources(-2, &[10]);
        assert!(direct > 0);
        let recorded = result
            .events
            .iter()
            .filter_map(|event| match event {
                BattleEvent::Hit(hit)
                    if hit.skill_id == skill_id
                        && hit.damage_from == HurtDamageFromType::SkillEffect =>
                {
                    Some((hit.target_uid, hit.resolved_damage))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let expected = (previous + direct) * rate / 1_000;
        assert_eq!(recorded, [(-2, expected)], "skill {skill_id}");
        assert_eq!(hp_before - managers.hp.current(-2), direct + expected);
        let projected =
            crate::engine::packet::timeline::project_for_version(&result.frames, 7).unwrap();
        assert!(
            has_effect(&projected, &|effect| {
                effect.target_id == Some(-2)
                    && effect.effect_type
                        == Some(sonettobuf::effect_type_enum::EffectType::Origindamage as i32)
                    && effect.effect_num == Some(expected)
            }),
            "the recorded damage must reach the client"
        );
    }
}
