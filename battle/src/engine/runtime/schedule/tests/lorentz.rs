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

#[test]
fn lorentz_matching_queued_incantation_enables_the_recorded_damage_before_casting() {
    let mut fight = battle();
    let ally = &mut fight.attacker.as_mut().unwrap().entitys[1];
    ally.model_id = Some(3158);
    ally.skill_group1 = vec![31580117, 31580118, 31580119];
    let pool = TargetPool::from_fight(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::get(), &fight);
    let mut managers = BattleManagers::seeded(&fight);
    managers.execute_card(CardCommand::Setup(CardSetup {
        hand: vec![
            CardInfo { uid: Some(11), skill_id: Some(31580117), ..Default::default() },
            CardInfo { uid: Some(10), skill_id: Some(31390111), ..Default::default() },
        ],
        draw_pile: Vec::new(),
        deck_num: 0,
    })).unwrap();
    let result = run_player_action_queue(
        &mut managers,
        &pool,
        &catalog,
        &mut RoundDeterminism::with_seed(42),
        TargetContext::default(),
        (0..2).map(|_| CardPlay {
            origin: CARD_PLAY_ORIGIN,
            hand_index: 0,
            target_uid: Some(-2),
            chosen_skill_id: None,
            choice: None,
            recorded_skill: None,
        }),
        1,
        crate::engine::manager::emitter::UID,
    ).unwrap();
    assert!(result.events.iter().any(|event| matches!(event,
        BattleEvent::SkillAction(action) if action.source_uid == 10 && action.skill_id == 31390112
    )), "a matching basic incantation in the queue must rewrite rank one to rank two");
    let recorded = result.events.iter().filter_map(|event| match event {
        BattleEvent::Hit(hit) if hit.source_uid == 10
            && hit.damage_from == HurtDamageFromType::SkillEffect => Some(hit.resolved_damage),
        _ => None,
    }).collect::<Vec<_>>();
    let incantation_damage = managers.hp.skill_damage_from_sources(-2, &[10, 11]);
    assert_eq!(recorded, vec![incantation_damage * 30 / 1000]);
}

#[test]
fn lorentz_ultimate_prints_the_selected_card_next_round_after_its_original_is_used() {
    use sonettobuf::{BeginRoundOper, BeginRoundRequest};
    for (portrait, ultimate, count) in [(0, 31390131, 3), (5, 31390134, 5)] {
        let mut fight = battle();
        fight.cur_round = Some(1);
        fight.max_round = Some(20);
        let hero = &mut fight.attacker.as_mut().unwrap().entitys[0];
        hero.ex_skill_level = Some(portrait);
        hero.ex_skill = Some(ultimate);
        hero.passive_skill = Passive::ranked(config::get(), 3139, 4, portrait, None, None)
            .into_iter().map(|passive| passive.skill_id).collect();
        let mut runtime = crate::engine::runtime::BattleRuntime::new(
            crate::catalog::BattleCatalog::new(config::get()), fight,
        ).unwrap();
        runtime.start_round_with_determinism(RoundDeterminism::with_seed(42)).unwrap();
        for cycle in 1..=2 {
        runtime.managers.ex_point.resync_current(10, 5);
        runtime.managers.card.resync_hand(vec![
            CardInfo { uid: Some(10), skill_id: Some(ultimate), ..Default::default() },
            CardInfo { uid: Some(11), skill_id: Some(31100111), ..Default::default() },
        ]);
        let reply = runtime.advance_round(BeginRoundRequest {
            opers: vec![
                BeginRoundOper {
                    oper_type: Some(2), param1: Some(1), to_id: Some(10),
                    card_param1: Some("31100111#11".into()), ..Default::default()
                },
                BeginRoundOper {
                    oper_type: Some(2), param1: Some(1), to_id: Some(-2),
                    ..Default::default()
                },
            ], ..Default::default()
        }).unwrap();
        let printed = runtime.managers.card.hand().iter().filter(|card|
            card.uid == Some(11) && card.skill_id == Some(31100111)
            && card.enchants.iter().any(|enchant| enchant.enchant_id == Some(10010))
        ).count();
        assert_eq!(printed, count, "portrait {portrait}, cycle {cycle}: selected original may be consumed before printing");
        let record = runtime.managers.buff.active_for(10)
            .flat_map(|buff| &buff.act_info)
            .find(|info| info.act_id == Some(1104)).unwrap();
        assert_eq!(record.param, vec![1, 2, 3, 4, 5, 6, 9, 13],
            "the client must retain its selectable card types for the next ultimate");
        assert_eq!(record.str_param.as_deref(), Some(format!("{count},0,0").as_str()),
            "clear only the pending selection, retaining the next printing count");
        let reconnect = runtime.reconnect_state().0;
        let reconnect_record = reconnect.attacker.as_ref().unwrap().entitys.iter()
            .find(|entity| entity.uid == Some(10)).unwrap().buffs.iter()
            .flat_map(|buff| &buff.act_info)
            .find(|info| info.act_id == Some(1104)).unwrap();
        assert_eq!(reconnect_record.param, record.param,
            "reconnecting must preserve the same card-selection contract");
        assert!(has_effect(&reply.next_round_begin_step, &|effect|
            effect.effect_type == Some(sonettobuf::effect_type_enum::EffectType::Butterflyaddhandcard as i32)
            && effect.card_info.as_ref().is_some_and(|card| card.uid == Some(11)
                && card.skill_id == Some(31100111))
        ));
        }
    }
}

#[test]
fn lorentz_recorded_damage_includes_beryl_destined_doom_and_its_followup() {
    let mut fight = battle();
    let ally = &mut fight.attacker.as_mut().unwrap().entitys[1];
    ally.model_id = Some(3134);
    ally.skill_group1 = vec![31345111, 31345112, 31345113];
    let pool = TargetPool::from_fight(&fight);
    let mut catalog = SkillEffectCatalog::from_fight(config::get(), &fight);
    catalog.extend_roots(config::get(), [313451514, 313451524], []);
    let mut managers = BattleManagers::seeded(&fight);
    let mut rng = RoundDeterminism::with_seed(42);
    let mut beryl_damage = 0;
    for skill_id in [313451514, 313451524] {
        let mut skill = SkillInvocation::from(SkillRequest { source_uid: 11, skill_id });
        skill.mode = SkillExecutionMode::NestedExtra;
        skill.target = SkillTarget::Explicit(-2);
        let result = drain::run_action(
            &mut managers, &pool, &catalog, &mut rng,
            TargetContext::default(), [], skill,
        ).unwrap();
        let damage: i32 = result.events.iter().filter_map(|event| match event {
            BattleEvent::Hit(hit) if hit.source_uid == 11 && hit.target_uid == -2
                && hit.damage_from == HurtDamageFromType::Skill => Some(hit.resolved_damage),
            _ => None,
        }).sum();
        assert!(damage > 0, "Beryl skill {skill_id} must actually deal damage");
        beryl_damage += damage;
    }
    managers.card.resync_hand(vec![CardInfo {
        uid: Some(10), skill_id: Some(31390112), ..Default::default()
    }]);
    let result = run_player_action_queue(
        &mut managers, &pool, &catalog, &mut rng, TargetContext::default(),
        [CardPlay {
            origin: CARD_PLAY_ORIGIN, hand_index: 0, target_uid: Some(-2),
            chosen_skill_id: None, choice: None, recorded_skill: None,
        }], 1, crate::engine::manager::emitter::UID,
    ).unwrap();
    let mut direct = 0;
    let mut recorded = Vec::new();
    for event in &result.events {
        if let BattleEvent::Hit(hit) = event {
            if hit.source_uid == 10 && hit.target_uid == -2 {
                match hit.damage_from {
                    HurtDamageFromType::Skill => direct += hit.resolved_damage,
                    HurtDamageFromType::SkillEffect => recorded.push(hit.resolved_damage),
                    _ => {},
                }
            }
        }
    }
    assert_eq!(recorded, vec![(beryl_damage + direct) * 30 / 1000],
        "both Destined Doom casts belong to the allied incantation damage recorded this round");
}

#[test]
fn beryl_doom_focus_follows_the_most_halo_instead_of_the_first_enemy() {
    crate::test_support::init_config();
    for (skill_id, halo_id, listener_id) in [
        (31340151, 31340001, 31340005),
        (31340152, 31340001, 31340005),
        (313451514, 31340022, 313400234),
        (313451524, 31340022, 313400234),
        (313451534, 31340022, 313400234),
        (313451554, 31340022, 313400234),
        (313451574, 31340022, 313400234),
    ] {
        for most_halo_uid in [-1, -2, -3] {
            let mut caster = combatant(10, 3134, 1, 1);
            caster.skill_group1 = vec![skill_id];
            caster.buffs = vec![BuffInfo {
                uid: Some(100), buff_id: Some(listener_id), from_uid: Some(10),
                ..Default::default()
            }];
            let enemies = [-1, -2, -3].into_iter().enumerate().map(|(i, uid)| {
                let mut entity = combatant(uid, 1001, 2, i as i32 + 1);
                entity.buffs = vec![BuffInfo {
                    uid: Some(200 + i as i64), buff_id: Some(halo_id), from_uid: Some(10),
                    layer: Some(if uid == most_halo_uid { 18 } else { 2 }),
                    ..Default::default()
                }];
                entity
            }).collect();
            let fight = Fight {
                version: Some(7),
                attacker: Some(FightTeam { entitys: vec![caster], ..Default::default() }),
                defender: Some(FightTeam { entitys: enemies, ..Default::default() }),
                ..Default::default()
            };
            let pool = TargetPool::from_fight(&fight);
            let catalog = SkillEffectCatalog::from_fight(config::get(), &fight);
            let mut managers = BattleManagers::seeded(&fight);
            let mut rng = RoundDeterminism::with_seed(42);
            let mut skill = SkillInvocation::from(SkillRequest { source_uid: 10, skill_id });
            skill.mode = SkillExecutionMode::Nested;
            let result = drain::run_action(
                &mut managers, &pool, &catalog, &mut rng, TargetContext::default(), [], skill,
            ).unwrap();
            let damage = |uid| result.events.iter().filter_map(|event| match event {
                BattleEvent::Hit(hit) if hit.source_uid == 10 && hit.skill_id == skill_id
                    && hit.target_uid == uid && hit.damage_from == HurtDamageFromType::Skill =>
                        Some(hit.resolved_damage),
                _ => None,
            }).sum::<i32>();
            let others = [-1, -2, -3].into_iter().filter(|uid| *uid != most_halo_uid)
                .map(damage).collect::<Vec<_>>();
            assert!(damage(most_halo_uid) > others[0],
                "skill={skill_id} highest={most_halo_uid} damage={:?}",
                [-1,-2,-3].map(damage));
            assert_eq!(others[0], others[1], "only the most-Halo enemy receives the extra coefficient");
        }
    }
}

#[test]
fn drake_chant_releases_each_glow_threshold_once_without_spending_the_shared_pool() {
    use crate::engine::manager::gauge::{GaugeCommand, GaugeOperation};
    crate::test_support::init_config();
    let mut drake = combatant(10, 3158, 1, 1);
    drake.buffs = vec![BuffInfo {
        uid: Some(100), buff_id: Some(31580140), from_uid: Some(10),
        ..Default::default()
    }];
    let mut ally = combatant(11, 3134, 1, 2);
    ally.skill_group1 = vec![31340121];
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam { entitys: vec![drake, ally], ..Default::default() }),
        defender: Some(FightTeam { entitys: vec![combatant(-1, 1001, 2, 1)], ..Default::default() }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::get(), &fight);
    let mut managers = BattleManagers::seeded(&fight);
    let origin = CommandOrigin {
        domain: RuleDomain::BuffAct,
        key: DefinitionKey::new(1172, "HeatScaleMultiUseSkill"),
    };
    let key = lingering_glow::key(1);
    managers.execute_gauge(GaugeCommand::new(
        origin, key, GaugeOperation::Enable { max: Some(1500) },
    )).unwrap();
    managers.execute_gauge(GaugeCommand::new(
        origin, key, GaugeOperation::ChangeValue { delta: 450 },
    )).unwrap();
    let mut rng = RoundDeterminism::with_seed(42);
    for (added_glow, expected_casts, expected_pool) in [(0, 3, 450_000), (0, 0, 450_000),
        (149, 0, 599_000), (1, 1, 600_000), (0, 0, 600_000),
        (-300, 0, 300_000), (300, 0, 600_000)]
    {
        if added_glow != 0 {
            managers.execute_gauge(GaugeCommand::new(
                origin, key, GaugeOperation::ChangeValue { delta: added_glow },
            )).unwrap();
        }
        let mut skill = SkillInvocation::from(SkillRequest { source_uid: 11, skill_id: 31340121 });
        skill.mode = SkillExecutionMode::Active;
        skill.target = SkillTarget::Explicit(11);
        let result = drain::run_action(
            &mut managers, &pool, &catalog, &mut rng, TargetContext::default(), [], skill,
        ).unwrap();
        let casts = result.events.iter().filter(|event| matches!(event,
            BattleEvent::Hit(hit) if hit.source_uid == 10 && hit.skill_id == 31580184
                && hit.target_uid == -1 && hit.damage_from == HurtDamageFromType::Skill
        )).count();
        assert_eq!(casts, expected_casts, "newly reached notches trigger once per chant");
        assert_eq!(managers.gauge.raw_value(key), Some(expected_pool),
            "Drake's follow-ups read shared Lingering Glow without spending it");
    }
    let state = managers.entity_snapshot(10).unwrap();
    assert_eq!(state.buffs.iter().find(|buff| buff.uid == Some(100)).unwrap()
        .act_info.iter().find(|info| info.act_id == Some(1172)).unwrap().param,
        vec![4], "the settled snapshot retains the released notches");
    managers.execute_gauge(GaugeCommand::new(
        origin, key, GaugeOperation::ChangeValue { delta: 150 },
    )).unwrap();
    let mut followup = SkillInvocation::from(SkillRequest { source_uid: 11, skill_id: 31340121 });
    followup.mode = SkillExecutionMode::NestedExtra;
    followup.target = SkillTarget::Explicit(11);
    let result = drain::run_action(
        &mut managers, &pool, &catalog, &mut rng, TargetContext::default(), [], followup,
    ).unwrap();
    assert_eq!(result.events.iter().filter(|event| matches!(event,
        BattleEvent::Hit(hit) if hit.source_uid == 10 && hit.skill_id == 31580184
            && hit.target_uid == -1 && hit.damage_from == HurtDamageFromType::Skill
    )).count(), 1, "allied extra actions can release a newly reached notch");
    assert_eq!(managers.gauge.raw_value(key), Some(750_000));
    drain::run(
        &mut managers, &pool, &catalog, &mut rng, TargetContext::default(),
        [
            RuleOp::Command(BattleCommand::Buff(BuffCommand::Remove(
                crate::engine::manager::buff::BuffRemove {
                    origin, target_uid: 10,
                    selector: crate::engine::manager::buff::BuffRemoveSelector::Uid(100),
                },
            ))),
            RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(BuffGrant {
                origin, source_uid: 10, target_uid: 10, buff_id: 31580140,
                amount: None, occurrences: 1, child_uid_reservations: 0,
            }))),
        ],
    ).unwrap();
    let mut skill = SkillInvocation::from(SkillRequest { source_uid: 11, skill_id: 31340121 });
    skill.mode = SkillExecutionMode::Active;
    skill.target = SkillTarget::Explicit(11);
    let result = drain::run_action(
        &mut managers, &pool, &catalog, &mut rng, TargetContext::default(), [], skill,
    ).unwrap();
    assert_eq!(result.events.iter().filter(|event| matches!(event,
        BattleEvent::Hit(hit) if hit.source_uid == 10 && hit.skill_id == 31580184
            && hit.target_uid == -1 && hit.damage_from == HurtDamageFromType::Skill
    )).count(), 5, "a new chant starts a new set of thresholds");
    assert_eq!(managers.gauge.raw_value(key), Some(750_000));
}

#[test]
fn beryl_automatic_focus_uses_alive_halo_targets_and_keeps_explicit_targeting() {
    crate::test_support::init_config();
    let mut caster = combatant(10, 3134, 1, 1);
    caster.skill_group1 = vec![313451514];
    caster.buffs = vec![BuffInfo {
        uid: Some(100), buff_id: Some(313400234), from_uid: Some(10), ..Default::default()
    }];
    let enemies = [-1, -2, -3].into_iter().enumerate().map(|(i, uid)| {
        let mut entity = combatant(uid, 1001, 2, i as i32 + 1);
        entity.buffs = vec![BuffInfo {
            uid: Some(200 + i as i64), buff_id: Some(31340022), from_uid: Some(10),
            layer: Some(if uid == -3 { 30 } else { 12 }), ..Default::default()
        }];
        if uid == -3 { entity.current_hp = Some(0); }
        entity
    }).collect();
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam { entitys: vec![caster], ..Default::default() }),
        defender: Some(FightTeam { entitys: enemies, ..Default::default() }), ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::get(), &fight);
    let managers = BattleManagers::seeded(&fight);
    assert_eq!(lingering_glow::crystal_focus_target(&managers, &catalog, &pool, 10, 313451514, 0),
        Some(-1), "equal Halo uses stable living-enemy order, excluding the dead maximum");
    assert_eq!(lingering_glow::crystal_focus_target(&managers, &catalog, &pool, 10, 313451514, -2),
        Some(-2), "the player's selected enemy remains primary when Halo is tied");
    assert_eq!(lingering_glow::crystal_focus_target(&managers, &catalog, &pool, 10, 31345111, -2),
        None, "ordinary incantations keep their configured target rules");
    let mut unequal_fight = fight.clone();
    unequal_fight.defender.as_mut().unwrap().entitys[0].buffs[0].layer = Some(15);
    let mut managers = BattleManagers::seeded(&unequal_fight);
    assert_eq!(lingering_glow::crystal_focus_target(&managers, &catalog, &pool, 10, 313451514, -2),
        Some(-1), "automatic focus must prefer more Halo over the player's selected enemy");
    let mut skill = SkillInvocation::from(SkillRequest { source_uid: 10, skill_id: 313451514 });
    skill.mode = SkillExecutionMode::Nested;
    skill.target = SkillTarget::Explicit(-2);
    let result = drain::run_action(
        &mut managers, &pool, &catalog, &mut RoundDeterminism::with_seed(42),
        TargetContext::default(), [], skill,
    ).unwrap();
    let damage = |uid| result.events.iter().filter_map(|event| match event {
        BattleEvent::Hit(hit) if hit.skill_id == 313451514 && hit.target_uid == uid => Some(hit.resolved_damage),
        _ => None,
    }).sum::<i32>();
    assert!(damage(-2) > damage(-1), "an explicit primary target takes precedence over automatic focus");
    assert_eq!(damage(-3), 0);
}

#[test]
fn drake_lorentz_uploaded_four_round_rotation_retains_ap_discount_and_card_selection() {
    crate::test_support::init_config();
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/drake_lorentz_capture_627.json"
    )).unwrap();
    let mut fight: Fight = serde_json::from_value(fixture["fight"].clone()).unwrap();
    let team = fight.attacker.as_mut().unwrap();
    team.power = Some(99);
    team.skill_infos = crate::engine::fight::team::Team::get_player_skills(team.cloth_id);
    let mut runtime = crate::engine::runtime::BattleRuntime::new(
        crate::catalog::BattleCatalog::new(crate::test_support::game_data()), fight,
    ).unwrap();
    runtime.start_round_with_determinism(RoundDeterminism::with_seed(
        fixture["seed"].as_u64().unwrap()
    )).unwrap();
    for command in fixture["commands"].as_array().unwrap() {
        if command["event"] == "clothSkill" {
            runtime.use_cloth_skill(serde_json::from_value(command["request"].clone()).unwrap()).unwrap();
            continue;
        }
        runtime.managers.card.resync_hand(serde_json::from_value(
            command["handBefore"]["cards"].clone()
        ).unwrap());
        runtime.advance_round(serde_json::from_value(command["request"].clone()).unwrap()).unwrap();
        assert!(runtime.managers.buff.has_buff_id(20000136, 31580171),
            "Drake must retain Simplification beyond the first ultimate");
        assert!(!crate::engine::mechanic::card::CardMechanic.uses_action_point(
            &CardInfo { uid: Some(20000136), skill_id: Some(31580139), ..Default::default() },
            20000136, 31580139, &runtime.managers, &runtime.catalog),
            "Drake's later ultimates must remain AP-free");
        assert!(!runtime.managers.buff.has_buff_id(20000136, 31340022),
            "Drake's self-directed effects must not grant Halo to Drake");
        let record = runtime.managers.buff.active_for(20000066)
            .flat_map(|buff| &buff.act_info).find(|info| info.act_id == Some(1104)).unwrap();
        assert_eq!(record.param, vec![1, 2, 3, 4, 5, 6, 9, 13],
            "the fourth-round client must still have its selectable card types");
    }
}

#[test]
fn lorentz_user_capture_624_prints_five_cards_and_rewrites_the_rank_one_debuff() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/lorentz_capture_624.json"
    )).unwrap();
    let fight: Fight = serde_json::from_value(fixture["fight"].clone()).unwrap();
    let mut runtime = crate::engine::runtime::BattleRuntime::new(
        crate::catalog::BattleCatalog::new(crate::test_support::game_data()), fight,
    ).unwrap();
    runtime.start_round_with_determinism(RoundDeterminism::with_seed(
        fixture["seed"].as_u64().unwrap()
    )).unwrap();
    let mut reports = Vec::new();
    for command in fixture["commands"].as_array().unwrap() {
        if command["event"] == "clothSkill" {
            runtime.use_cloth_skill(serde_json::from_value(command["request"].clone()).unwrap())
                .expect("captured cloth skill must remain valid");
            continue;
        }
        runtime.managers.card.resync_hand(serde_json::from_value(
            command["handBefore"]["cards"].clone()
        ).unwrap());
        let reply = runtime.advance_round(serde_json::from_value(command["request"].clone()).unwrap())
            .expect("captured ordinary inputs must remain valid");
        let round = command["round"].as_i64().unwrap();
        reports.push(serde_json::json!({"round": round, "reply": &reply,
            "score": runtime.activity_score(), "state": runtime.reconnect_state().0}));
        if let Some(path) = std::env::var_os("ENIGMA_LORENTZ_CAPTURE_REPORT") {
            std::fs::write(path, serde_json::to_vec_pretty(&reports).unwrap()).unwrap();
        }
        if round == 2 {
            let printed = runtime.managers.card.hand().iter().filter(|card|
                card.uid == Some(20000072) && card.skill_id == Some(313441214)
                && card.enchants.iter().any(|enchant| enchant.enchant_id == Some(10010))
            ).count();
            assert_eq!(printed, 5, "captured P5 ultimate prints five selected Beryl cards for round3");
        }
        if round == 3 {
            // Drake's debuff and Mane's Disarm card (118353040 ->
            // effect118353041, also tagged Debuff) provide two matching
            // incantations, so this captured queue rewrites rank one to three.
            assert!(has_effect(&reply.fight_step, &|effect|
                effect.target_id == Some(-2)
                && effect.effect_type == Some(sonettobuf::effect_type_enum::EffectType::Origindamage as i32)
                && effect.hurt_info.as_ref().is_some_and(|hurt|
                    hurt.from_uid == Some(20000066)
                    && hurt.skill_id == Some(31390119))
                && effect.effect_num.unwrap_or_default() > 0
            ), "the captured rank-one debuff must become rank three and record the preceding incantation damage");
        }
    }
    if let Some(path) = std::env::var_os("ENIGMA_LORENTZ_CAPTURE_REPORT") {
        std::fs::write(path, serde_json::to_vec_pretty(&reports).unwrap()).unwrap();
    }
}
