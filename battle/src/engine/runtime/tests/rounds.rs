use super::*;

#[test]
fn enemy_116360141_targets_highest_urgency_during_real_round() {
    crate::test_support::init_config();
    let hero = |uid, layer| FightEntityInfo {
        uid: Some(uid),
        team_type: Some(1),
        position: Some((uid - 9) as i32),
        current_hp: Some(100_000),
        attr: Some(sonettobuf::HeroAttribute {
            hp: Some(100_000),
            attack: Some(1_000),
            ..Default::default()
        }),
        skill_group1: vec![30980111],
        skill_group2: vec![30980121],
        buffs: vec![sonettobuf::BuffInfo {
            uid: Some(uid * 10),
            buff_id: Some(116360001),
            layer: Some(layer),
            ..Default::default()
        }],
        ..Default::default()
    };
    let fight = Fight {
        version: Some(7),
        cur_round: Some(1),
        max_round: Some(20),
        attacker: Some(FightTeam {
            entitys: vec![hero(10, 1), hero(11, 3)],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                team_type: Some(2),
                position: Some(1),
                current_hp: Some(100_000),
                attr: Some(sonettobuf::HeroAttribute {
                    hp: Some(100_000),
                    attack: Some(1_000),
                    ..Default::default()
                }),
                ex_point: Some(5),
                ex_skill: Some(116360141),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut runtime = runtime(fight);
    runtime.start_round().expect("battle opening must succeed");
    let ultimate = runtime
        .managers
        .card
        .ai_queue()
        .iter()
        .find(|card| card.skill_id == Some(116360141))
        .expect("enemy ultimate must be queued");
    assert_eq!(ultimate.target_uid, Some(11));
    runtime
        .advance_round(BeginRoundRequest::default())
        .expect("round with enemy ultimate must not reconnect");
}

#[test]
fn mixed_bloodtithe_tags_create_pool_before_opening_skills_change_its_maximum() {
    crate::test_support::init_config();
    let hero = |uid, model_id, position, passive_skill| FightEntityInfo {
        uid: Some(uid),
        model_id: Some(model_id),
        position: Some(position),
        team_type: Some(1),
        current_hp: Some(20_000),
        attr: Some(sonettobuf::HeroAttribute {
            hp: Some(20_000),
            ..Default::default()
        }),
        passive_skill: vec![passive_skill],
        ..Default::default()
    };
    let fight = Fight {
        cur_round: Some(1),
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![hero(10, 3120, 1, 31200146), hero(11, 3125, 2, 31250141)],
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
    let mut runtime = runtime(fight);
    let opening = runtime
        .start_round()
        .expect("mixed bloodtithe team must enter battle");
    assert!(runtime.managers.buff.has_buff_id(10, 6270501));
    assert!(runtime.managers.buff.has_buff_id(11, 31250131));
    let pool = runtime
        .managers
        .gauge
        .get(crate::engine::mechanic::bloodtithe::rule::key(1))
        .expect("bloodtithe gauge must exist");
    // 31200146 pays half of the first ally's HP and adds 16 capacity on
    // top of the team's 40. Opening playback owns those changes exactly once.
    assert_eq!(pool.max, Some(56));
    assert!(pool.current >= 16);
    let (restored, last_round) = runtime.reconnect_state();
    assert_eq!(last_round.as_ref(), Some(&opening));
    let team = restored.attacker.as_ref().unwrap();
    assert_eq!(team.entitys[0].current_hp, Some(10_000));
    let blood = team.blood_pool.as_ref().unwrap();
    assert_eq!((blood.value, blood.max), (Some(pool.current), pool.max));
    assert!(team.heat_scale.is_none());
    assert!(restored.defender.as_ref().unwrap().blood_pool.is_none());
    assert_eq!(runtime.reconnect_state(), (restored, last_round));

    let (original, steps) = runtime.start_state();
    let original = original.attacker.as_ref().unwrap();
    assert_eq!(original.entitys[0].current_hp, Some(20_000));
    assert!(original.blood_pool.is_none());
    assert_eq!(steps, Some(&opening));
}

fn joint_boss_battle(
    ids: [i32; 4],
    equipment: [i32; 4],
    destiny: (i32, i32),
    rules: &[i32],
) -> crate::Battle {
    use crate::dungeon::{BattleFighter, BattleRoster, EquipmentBuildInput, HeroBuildInput};

    let tables = crate::test_support::game_data();
    let catalog = BattleCatalog::new(tables);
    let roster = BattleRoster {
        user_id: 1,
        player_level: 80,
        fighters: ids
            .into_iter()
            .zip(equipment)
            .enumerate()
            .map(|(index, (hero_id, equip_id))| {
                let (destiny_stone, destiny_rank) = if index == 0 { destiny } else { (0, 0) };
                BattleFighter {
                    hero: HeroBuildInput {
                        uid: 10 + index as i64,
                        user_id: 1,
                        hero_id,
                        skin: hero_id * 100 + 1,
                        level: 180,
                        rank: 4,
                        ex_skill_level: 5,
                        destiny_stone,
                        destiny_rank,
                        ..Default::default()
                    },
                    equips: (equip_id != 0)
                        .then_some(EquipmentBuildInput {
                            uid: 100 + index as i64,
                            equip_id,
                            level: 60,
                            break_level: 2,
                            refine_level: 5,
                        })
                        .into_iter()
                        .collect(),
                }
            })
            .collect(),
        ..Default::default()
    };
    let group = sonettobuf::FightGroup {
        hero_list: roster.fighters.iter().map(|f| f.hero.uid).collect(),
        ..Default::default()
    };
    let mut built = crate::dungeon::build_fight(
        catalog,
        &roster,
        13500427,
        120395301,
        &group,
        Default::default(),
        None,
    )
    .unwrap();
    built.apply_attacker_rules(tables, rules).unwrap();
    crate::Battle::start(catalog, built, 42).unwrap()
}

#[test]
fn reconnect_restores_bloodtithe_and_joint_boss_hp_after_a_played_card() {
    use crate::engine::{
        manager::card::{CardCommand, pool::card_for},
        mechanic::bloodtithe,
    };
    let mut battle = joint_boss_battle(
        [3120, 3126, 3146, 3109],
        [1548, 1541, 1568, 1556],
        (312001, 3),
        &[120390123, 120390137, 120390148, 120390170],
    );
    let (opening, _) = battle.reconnect_state();
    let boss_uid = opening.defender.unwrap().entitys[0].uid.unwrap();
    let team = opening.attacker.unwrap();
    let initial = team.blood_pool.unwrap();
    assert!(initial.value.unwrap() > 0);
    assert!(initial.max.unwrap() >= 32);
    let hero = team.entitys.iter().find(|e| e.uid == Some(10)).unwrap();
    for passive in [31201145, 31200146, 31201149, 434815, 120390148] {
        assert!(hero.passive_skill.contains(&passive));
    }

    // Fix the card draw, keeping the configured HP cost, damage and enemy response.
    assert_eq!(hero.skill_group1[0], 31202114);
    let card = card_for(hero, Some(31202114)).unwrap();
    let runtime = battle.runtime_mut();
    runtime
        .managers
        .execute_card(CardCommand::Setup(CardSetup {
            hand: vec![card],
            draw_pile: vec![],
            deck_num: 0,
        }))
        .unwrap();
    let round = runtime
        .advance_round(BeginRoundRequest {
            opers: vec![BeginRoundOper {
                oper_type: Some(2),
                param1: Some(1),
                to_id: Some(boss_uid),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap();
    let (fight, last_round) = runtime.reconnect_state();
    assert_eq!(last_round, Some(round));
    let blood = fight.attacker.unwrap().blood_pool.unwrap();
    let gauge = runtime
        .managers
        .gauge
        .get(bloodtithe::rule::key(1))
        .unwrap();
    assert_ne!(blood, initial);
    assert_eq!((blood.value, blood.max), (Some(gauge.current), gauge.max));

    let defender = fight.defender.unwrap();
    assert!(defender.blood_pool.is_none());
    let boss = defender
        .entitys
        .iter()
        .find(|e| e.uid == Some(boss_uid))
        .unwrap();
    // 1#100000 is a UI segment size. Reconnecting needs the full HP totals.
    let remaining = runtime.managers.hp.current(boss_uid);
    assert!((1..200_000_000).contains(&remaining));
    assert_eq!(boss.current_hp, Some(remaining));
    assert_eq!(boss.attr.as_ref().unwrap().hp, Some(200_000_000));
    assert_eq!(runtime.activity_score(), 200_000_000 - remaining);
}

#[test]
fn joint_boss_finishes_on_the_last_real_hp_and_caps_overkill_score() {
    use crate::engine::manager::card::{CardCommand, pool::card_for};
    let mut battle = joint_boss_battle(
        [3120, 3126, 3146, 3109],
        [1548, 1541, 1568, 1556],
        (312001, 3),
        &[120390123, 120390137, 120390148, 120390170],
    );
    let (fight, _) = battle.reconnect_state();
    let boss = fight.defender.unwrap().entitys[0].uid.unwrap();
    let card = card_for(&fight.attacker.unwrap().entitys[0], Some(31202114)).unwrap();
    let runtime = battle.runtime_mut();
    // Start just before the killing blow, with HP and the score in balance.
    let dealt = 199_999_999;
    runtime.managers.hp.lose(boss, dealt, 0).unwrap();
    runtime.managers.indicator.record_damage(boss, dealt).unwrap();
    assert_eq!(runtime.managers.hp.current(boss), 1);
    assert!(!runtime.is_finished());
    runtime.managers.execute_card(CardCommand::Setup(CardSetup {
        hand: vec![card],
        draw_pile: vec![],
        deck_num: 0,
    })).unwrap();
    let round = runtime.advance_round(BeginRoundRequest {
        opers: vec![BeginRoundOper {
            oper_type: Some(2),
            param1: Some(1),
            to_id: Some(boss),
            ..Default::default()
        }],
        ..Default::default()
    }).unwrap();
    assert_eq!(runtime.managers.hp.current(boss), 0);
    assert_eq!(runtime.activity_score(), 200_000_000);
    assert_eq!(round.is_finish, Some(true));
    assert_eq!(runtime.outcome(), crate::BattleOutcome::Victory);
}

#[test]
fn joint_boss_bloodtithe_opening_respects_lingering_glow_exclusion_on_reconnect() {
    for (ids, glow) in [
        ([3120, 3051, 3109, 3127], true),
        ([3120, 3088, 3051, 3109], false),
    ] {
        let battle = joint_boss_battle(ids, [0; 4], (0, 0), &[120390148]);
        let team = battle.reconnect_state().0.attacker.unwrap();
        assert_eq!(team.heat_scale.is_some(), glow);
        assert_eq!(team.blood_pool.is_some(), !glow);
        let hero = team.entitys.iter().find(|e| e.uid == Some(10)).unwrap();
        assert!(hero.current_hp.unwrap() < hero.attr.as_ref().unwrap().hp.unwrap());
    }
}

#[test]
fn tower_skill_212000242_opens_and_fires_after_every_second_round() {
    crate::test_support::init_config();
    let fight = Fight {
        cur_round: Some(1),
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                current_hp: Some(100),
                passive_skill: vec![212000242],
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };

    fn has_302_update(steps: &[sonettobuf::FightStep]) -> bool {
        steps.iter().any(|step| {
            step.act_effect.iter().any(|effect| {
                let update = effect.effect_type
                    == Some(sonettobuf::effect_type_enum::EffectType::Buffadd as i32)
                    || effect.effect_type
                        == Some(sonettobuf::effect_type_enum::EffectType::Buffupdate as i32);
                (update && effect.buff.as_ref().and_then(|buff| buff.buff_id) == Some(302))
                    || effect
                        .fight_step
                        .as_ref()
                        .is_some_and(|nested| has_302_update(std::slice::from_ref(nested)))
            })
        })
    }

    let mut runtime = runtime(fight);
    let opening = runtime.start_round().expect("tower fight must start");
    assert!(!has_302_update(&opening.fight_step));

    for (destination_round, should_trigger) in [(2, false), (3, true), (4, false), (5, true)] {
        let round = runtime
            .advance_round(BeginRoundRequest::default())
            .expect("tower fight must advance");
        assert_eq!(round.cur_round, Some(destination_round));
        let triggered =
            has_302_update(&round.fight_step) || has_302_update(&round.next_round_begin_step);
        assert_eq!(
            triggered, should_trigger,
            "destination round {destination_round}"
        );
    }
}

#[test]
fn conduit_inherits_the_rounds_selected_enemy() {
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![
                FightEntityInfo {
                    uid: Some(-1),
                    current_hp: Some(100),
                    ..Default::default()
                },
                FightEntityInfo {
                    uid: Some(-3),
                    current_hp: Some(100),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    let commands = vec![
        crate::engine::round::command::RoundCommand::PlayCard {
            card_index: 0,
            target_uid: Some(-3),
            chosen_skill_id: None,
            recorded_skill: None,
        },
        crate::engine::round::command::RoundCommand::PlayCard {
            card_index: 1,
            target_uid: Some(10),
            chosen_skill_id: None,
            recorded_skill: None,
        },
        crate::engine::round::command::RoundCommand::UseAssistBoss {
            skill_id: 1,
            target_uid: Some(-1),
        },
    ];

    assert_eq!(
        crate::engine::runtime::round::selected_enemy_target(
            &commands,
            &crate::engine::skill::target::TargetPool::from_fight(&fight),
        ),
        Some(-1)
    );
}

#[test]
fn destination_begin_round_owns_the_round_transition_and_reply_buckets() {
    crate::test_support::init_config();
    let fight = Fight {
        cur_round: Some(1),
        version: Some(6),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut runtime = runtime(fight);

    let round = runtime
        .build_begin_round_from_schedule(&BeginRoundRequest::default())
        .unwrap();

    assert_eq!(round.cur_round, Some(2));
    assert_eq!(runtime.fight.cur_round, Some(2));
    assert!(round.fight_step.iter().any(|step| {
        step.act_effect.iter().any(|effect| {
            effect.effect_type
                == Some(sonettobuf::effect_type_enum::EffectType::Smallroundend as i32)
        })
    }));
    assert_eq!(
        round.next_round_begin_step[0].act_effect[0].effect_type,
        Some(sonettobuf::effect_type_enum::EffectType::Dealcard1 as i32)
    );
    assert_eq!(
        round
            .next_round_begin_step
            .last()
            .unwrap()
            .act_effect
            .iter()
            .map(|effect| effect.effect_type.unwrap())
            .collect::<Vec<_>>(),
        vec![
            sonettobuf::effect_type_enum::EffectType::Cardspush as i32,
            sonettobuf::effect_type_enum::EffectType::Carddecknum as i32,
        ]
    );
}

#[test]
fn disposable_round_candidate_matches_transactional_advance() {
    crate::test_support::init_config();
    let fight = Fight {
        cur_round: Some(1),
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let request = BeginRoundRequest::default();
    let mut transactional = runtime(fight.clone());
    let mut candidate = runtime(fight);

    let expected = transactional.advance_round(request.clone()).unwrap();
    let actual = candidate.advance_round_candidate(request).unwrap();

    assert_eq!(actual, expected);
    assert_eq!(candidate.reconnect_state(), transactional.reconnect_state());
}

#[test]
fn advance_round_discards_state_after_late_projection_failure() {
    crate::test_support::init_config();
    let fight = Fight {
        battle_id: Some(77),
        cur_round: Some(1),
        version: Some(8),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut runtime = runtime(fight);
    let before = format!("{runtime:?}");

    assert!(runtime.advance_round(BeginRoundRequest::default()).is_err());
    assert_eq!(format!("{runtime:?}"), before);
}

#[test]
fn enabled_impromptu_gauge_without_tag_keeps_the_generic_card_clear() {
    crate::test_support::init_config();
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut runtime = runtime(fight);
    let origin = crate::engine::skill::buff_act::configured_command_origin(
        875,
        crate::engine::skill::buff_act::registry::BuffActKind::EmitterTag,
    )
    .unwrap();
    runtime
        .managers
        .execute_gauge(crate::engine::manager::gauge::GaugeCommand::new(
            origin,
            crate::engine::mechanic::impromptu::inspiration_key(
                crate::engine::manager::emitter::UID,
            ),
            crate::engine::manager::gauge::GaugeOperation::Enable { max: None },
        ))
        .unwrap();
    runtime
        .managers
        .execute_card(crate::engine::manager::card::CardCommand::Setup(
            CardSetup {
                hand: vec![CardInfo {
                    energy: Some(2),
                    ..Default::default()
                }],
                draw_pile: Vec::new(),
                deck_num: 1,
            },
        ))
        .unwrap();

    let round = runtime
        .build_begin_round_from_schedule(&BeginRoundRequest::default())
        .unwrap();

    assert_eq!(runtime.managers.card.hand()[0].energy, Some(0));
    assert!(
        round
            .before_cards2
            .iter()
            .chain(&round.team_a_cards2)
            .all(|card| card.energy == Some(0))
    );
    assert_eq!(
        round
            .fight_step
            .iter()
            .flat_map(|step| &step.act_effect)
            .filter(|effect| {
                effect.effect_type
                    == Some(sonettobuf::effect_type_enum::EffectType::Allocatecardenergy as i32)
                    && effect.effect_num1 == Some(0)
            })
            .count(),
        1
    );
}

#[test]
fn client_conduit_selection_projects_two_top_level_confirmations_before_actions() {
    crate::test_support::init_config();
    let entity = |uid, model_id| FightEntityInfo {
        uid: Some(uid),
        model_id: Some(model_id),
        current_hp: Some(100_000),
        attr: Some(sonettobuf::HeroAttribute {
            hp: Some(100_000),
            attack: Some(1_000),
            ..Default::default()
        }),
        ..Default::default()
    };
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![entity(10, 3149), entity(12, 3149)],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![entity(-1, 1001)],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut runtime = runtime(fight);
    runtime
        .managers
        .execute_card(crate::engine::manager::card::CardCommand::Setup(
            CardSetup {
                hand: vec![
                    CardInfo {
                        uid: Some(10),
                        skill_id: Some(31446011),
                        temp_card: Some(false),
                        card_type: Some(0),
                        hero_id: Some(3149),
                        ..Default::default()
                    },
                    CardInfo {
                        uid: Some(11),
                        energy: Some(3),
                        ..Default::default()
                    },
                ],
                draw_pile: Vec::new(),
                deck_num: 1,
            },
        ))
        .unwrap();
    let round = runtime
        .build_begin_round_from_schedule(&BeginRoundRequest {
            opers: vec![BeginRoundOper {
                oper_type: Some(crate::engine::manager::card::CardOpType::PlayCard as i32),
                param1: Some(1),
                ..Default::default()
            }],
            devices_opers: vec![
                sonettobuf::FightDeviceOper {
                    uid: Some(10),
                    index: Some(1),
                },
                sonettobuf::FightDeviceOper {
                    uid: Some(12),
                    index: Some(2),
                },
            ],
            ..Default::default()
        })
        .unwrap();

    let selection_effects = round
        .fight_step
        .iter()
        .flat_map(|step| &step.act_effect)
        .filter(|effect| {
            effect.effect_type
                == Some(sonettobuf::effect_type_enum::EffectType::Deviceskillindex as i32)
        })
        .collect::<Vec<_>>();

    assert_eq!(selection_effects.len(), 4);
    assert_eq!(selection_effects[0], selection_effects[2]);
    assert_eq!(selection_effects[1], selection_effects[3]);
    let effect = selection_effects[0];
    assert_eq!(effect.target_id, Some(10));
    assert_eq!(effect.effect_num, Some(1));
    assert_eq!(effect.team_type, Some(1));
    assert_eq!(effect.config_effect, Some(0));
    assert_eq!(selection_effects[1].target_id, Some(12));
    assert_eq!(selection_effects[1].effect_num, Some(2));
    let use_cards = &round.fight_step[0].act_effect[0].card_info_list;
    assert_eq!(use_cards.len(), 2);
    assert_eq!(use_cards[0].uid, Some(10));
    assert_eq!(use_cards[0].skill_id, Some(31446011));
    for card in &use_cards[1..] {
        assert_eq!(card.uid, Some(0));
        assert_eq!(card.skill_id, Some(0));
        assert_eq!(card.hero_id, Some(0));
        assert_eq!(
            card.card_type,
            Some(sonettobuf::card_info::CardType::Device as i32)
        );
    }
    assert_eq!(
        round.fight_step[0]
            .act_effect
            .iter()
            .map(|effect| effect.effect_type.unwrap())
            .collect::<Vec<_>>(),
        vec![
            sonettobuf::effect_type_enum::EffectType::Usecards as i32,
            sonettobuf::effect_type_enum::EffectType::Cardspush as i32,
            sonettobuf::effect_type_enum::EffectType::Carddecknum as i32,
        ]
    );
    for step in &round.fight_step[1..=2] {
        assert_eq!(step.act_effect.len(), 2);
        assert_eq!(&step.act_effect[0], effect);
    }
    let card_action_index = round
        .fight_step
        .iter()
        .position(|step| step.act_id == Some(31446011))
        .expect("the selected device card is played");
    assert!(card_action_index > 2);
    let conduit_stop_index = round
        .fight_step
        .iter()
        .position(|step| {
            step.act_effect.iter().any(|effect| {
                effect.effect_type
                    == Some(sonettobuf::effect_type_enum::EffectType::Devicerunning as i32)
                    && effect.effect_num == Some(0)
            })
        })
        .expect("Conduit stop is projected");
    let clear_indices = round
        .fight_step
        .iter()
        .enumerate()
        .filter(|(_, step)| {
            step.act_effect.iter().any(|effect| {
                effect.effect_type
                    == Some(sonettobuf::effect_type_enum::EffectType::Allocatecardenergy as i32)
                    && effect.effect_num1 == Some(0)
            })
        })
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    assert_eq!(clear_indices.len(), 1);
    assert!(clear_indices[0] > conduit_stop_index);
    assert_eq!(runtime.managers.card.hand()[0].energy, Some(0));
}

#[test]
fn opening_round_uses_action_point_buffs_applied_during_setup() {
    crate::test_support::init_config();
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                model_id: Some(3149),
                current_hp: Some(100),
                passive_skill: vec![31490161],
                skill_group1: vec![31490111],
                skill_group2: vec![31490121],
                ex_point_type: Some(4),
                ex_point_max: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-2),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut runtime = runtime(fight);

    let round = runtime.start_round().unwrap();

    assert_eq!(round.act_point, Some(2));
    let reset = round
        .fight_step
        .iter()
        .find(|step| {
            step.act_effect.iter().any(|effect| {
                effect.effect_type
                    == Some(sonettobuf::effect_type_enum::EffectType::Devicepowerclear as i32)
            })
        })
        .unwrap();
    assert!(matches!(
        reset.act_effect.as_slice(),
        [.., clear, restart]
            if clear.effect_type
                == Some(sonettobuf::effect_type_enum::EffectType::Devicepowerclear as i32)
                && clear.target_id == Some(0)
                && restart.effect_type
                    == Some(sonettobuf::effect_type_enum::EffectType::Devicestop as i32)
                && restart.target_id == Some(10)
                && restart.effect_num == Some(0)
    ));
}

#[test]
fn twins_full_harmonization_switches_to_the_special_conduit_group() {
    crate::test_support::init_config();
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                model_id: Some(3149),
                current_hp: Some(100),
                passive_skill: vec![31490161],
                skill_group1: vec![31490111, 31490112, 31490113],
                skill_group2: vec![31490121, 31490122, 31490123],
                ex_skill: Some(31490151),
                ex_point_type: Some(4),
                ex_point_max: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut runtime = runtime(fight);
    runtime.managers.ex_point.set(10, 10, 100, 0);

    let round = runtime.start_round().unwrap();

    assert_eq!(runtime.managers.conduit.selected_group(10), Some(3));
    fn has_switch(step: &sonettobuf::FightStep) -> bool {
        step.act_effect.iter().any(|effect| {
            (effect.effect_type
                == Some(sonettobuf::effect_type_enum::EffectType::Deviceskillindex as i32)
                && effect.target_id == Some(10)
                && effect.effect_num == Some(3))
                || effect.fight_step.as_ref().is_some_and(has_switch)
        })
    }
    assert!(
        round.fight_step.iter().any(has_switch)
            || round.next_round_begin_step.iter().any(has_switch)
    );
}

#[test]
fn opening_round_collects_static_ap_rules_without_runtime_dispatch() {
    crate::test_support::init_config();
    let fight = Fight {
        battle_id: Some(1108),
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut runtime = runtime(fight);

    let round = runtime.start_round().unwrap();

    assert_eq!(round.act_point, Some(2));
}

#[test]
fn round_modifier_with_output_keeps_its_setup_command() {
    crate::test_support::init_config();
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut runtime = runtime(fight);
    runtime.extend_battle_rule_skills([crate::engine::fight::rules::OwnedBattleSkill {
        owner_uid: crate::engine::fight::rules::ATTACKER_SIDE_UID,
        skill_id: 1_182_004,
    }]);

    runtime
        .build_start_steps(CardSetup {
            hand: (1..=5)
                .map(|uid| CardInfo {
                    uid: Some(uid),
                    temp_card: Some(false),
                    ..Default::default()
                })
                .collect(),
            draw_pile: Vec::new(),
            deck_num: 0,
        })
        .unwrap();

    assert_eq!(runtime.managers.card.hand().len(), 5);
    assert_eq!(runtime.managers.card.hand_limit_bonus(), 0);
}

#[test]
fn begin_round_refills_any_normal_hand_deficit() {
    crate::test_support::init_config();
    let fight = Fight {
        version: Some(6),
        attacker: Some(FightTeam {
            entitys: vec![
                FightEntityInfo {
                    uid: Some(10),
                    model_id: Some(1001),
                    current_hp: Some(100),
                    skill_group1: vec![101, 102, 103],
                    skill_group2: vec![201, 202, 203],
                    ..Default::default()
                },
                FightEntityInfo {
                    uid: Some(11),
                    current_hp: Some(100),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let card = |skill_id| CardInfo {
        uid: Some(10),
        skill_id: Some(skill_id),
        temp_card: Some(false),
        ..Default::default()
    };
    let mut runtime = runtime(fight);
    runtime
        .managers
        .execute_card(crate::engine::manager::card::CardCommand::Setup(
            CardSetup {
                hand: vec![card(101), card(201), card(101), card(201), card(101)],
                draw_pile: vec![card(201), card(101)],
                deck_num: 2,
            },
        ))
        .unwrap();
    runtime.determinism.enqueue_card_draws(vec![card(201)]);

    let round = runtime
        .build_begin_round_from_schedule(&BeginRoundRequest {
            opers: vec![BeginRoundOper {
                oper_type: Some(
                    crate::engine::manager::card::CardOpType::SimulateDissolveCard as i32,
                ),
                param1: Some(1),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap();

    assert_eq!(runtime.managers.card.normal_hand_len(), 5);
    assert!(!round.before_cards2.is_empty());
    assert!(!round.team_a_cards2.is_empty());
}

#[cfg(feature = "private-fixtures")]
#[test]
fn round_start_keeps_precast_above_normal_hand_capacity() {
    crate::test_support::init_config();
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../battle_preview/fixtures/battles/battle6/StartDungeonReply.json");
    let mut value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fixture).unwrap()).unwrap();
    sonettobuf::normalize::normalize_live_json(&mut value);
    let fight: Fight = serde_json::from_value(value["fight"].clone()).unwrap();
    let mut runtime = runtime(fight);

    runtime.start_round().unwrap();
    assert!(
        runtime
            .use_cloth_skill(UseClothSkillRequest {
                from_id: Some(248_988_163),
                to_id: Some(110),
                r#type: Some(ClothSkillType::SelectCrystal as i32),
                ..Default::default()
            })
            .is_some()
    );
    let mut request_value: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../battle_preview/fixtures/battles/battle6/BeginRoundRequest_1.json"),
        )
        .unwrap(),
    )
    .unwrap();
    sonettobuf::normalize::normalize_live_json(&mut request_value);
    let request: BeginRoundRequest = serde_json::from_value(request_value).unwrap();
    let round = runtime.build_begin_round_from_schedule(&request).unwrap();
    let normal = runtime.managers.card.normal_hand_len();
    let precast = runtime
        .managers
        .card
        .hand()
        .iter()
        .filter(|card| card.temp_card.unwrap_or_default())
        .count();

    assert_eq!(normal, 8);
    assert_eq!(precast, 1);
    assert_eq!(runtime.managers.card.hand().len(), 9);
    assert_eq!(
        round
            .before_cards1
            .iter()
            .filter(|card| card.temp_card.unwrap_or_default())
            .count(),
        1
    );
    assert!(round.next_round_begin_step.iter().any(|step| {
        step.act_effect.iter().any(|effect| {
            effect.card_info_list.len() == 9
                && effect
                    .card_info_list
                    .iter()
                    .filter(|card| card.temp_card.unwrap_or_default())
                    .count()
                    == 1
        })
    }));
}

#[cfg(feature = "private-fixtures")]
#[test]
fn rank_three_emanation_updates_lingering_glow() {
    crate::test_support::init_config();
    let battle = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../battle_preview/fixtures/battles/battle6");
    let mut value: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(battle.join("StartDungeonReply.json")).unwrap(),
    )
    .unwrap();
    sonettobuf::normalize::normalize_live_json(&mut value);
    let fight: Fight = serde_json::from_value(value["fight"].clone()).unwrap();
    let mut runtime = runtime(fight);
    runtime.start_round().unwrap();
    assert!(
        runtime
            .use_cloth_skill(UseClothSkillRequest {
                from_id: Some(248_988_163),
                to_id: Some(110),
                r#type: Some(ClothSkillType::SelectCrystal as i32),
                ..Default::default()
            })
            .is_some()
    );

    let request = |round| {
        let mut value: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(battle.join(format!("BeginRoundRequest_{round}.json")))
                .unwrap(),
        )
        .unwrap();
        sonettobuf::normalize::normalize_live_json(&mut value);
        serde_json::from_value::<BeginRoundRequest>(value).unwrap()
    };
    runtime
        .build_begin_round_from_schedule(&request(1))
        .unwrap();
    let key = crate::engine::mechanic::lingering_glow::key(1);
    let gained_before = runtime
        .managers
        .gauge
        .accumulated_raw_value(key, i64::MAX, i32::MAX)
        .unwrap();
    let mut emanation = request(2);
    emanation.opers.truncate(1);
    let round = runtime.build_begin_round_from_schedule(&emanation).unwrap();
    let gained_after = runtime
        .managers
        .gauge
        .accumulated_raw_value(key, i64::MAX, i32::MAX)
        .unwrap();
    let json = serde_json::to_string(&round).unwrap();

    assert!(gained_after - gained_before >= 75_000);
    assert!(json.contains("\"actId\":31340163"));
    assert!(json.contains("\"actId\":1050"));
}

#[test]
fn begin_round_projects_the_canonical_hand_after_the_deal_composes() {
    crate::test_support::init_config();
    let fight = Fight {
        version: Some(6),
        attacker: Some(FightTeam {
            entitys: vec![
                FightEntityInfo {
                    uid: Some(10),
                    current_hp: Some(100),
                    skill_group1: vec![100, 101, 102],
                    skill_group2: vec![200, 201, 202],
                    ..Default::default()
                },
                FightEntityInfo {
                    uid: Some(11),
                    current_hp: Some(100),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let card = |skill_id| CardInfo {
        uid: Some(10),
        skill_id: Some(skill_id),
        temp_card: Some(false),
        ..Default::default()
    };
    let original = vec![card(200), card(300), card(400), card(500), card(100)];
    let mut runtime = runtime(fight);
    runtime
        .managers
        .execute_card(crate::engine::manager::card::CardCommand::Setup(
            CardSetup {
                hand: original.clone(),
                draw_pile: vec![card(100), card(200)],
                deck_num: 2,
            },
        ))
        .unwrap();
    runtime
        .determinism
        .enqueue_card_draws(vec![card(100), card(200)]);

    let round = runtime
        .build_begin_round_from_schedule(&BeginRoundRequest {
            opers: vec![BeginRoundOper {
                oper_type: Some(
                    crate::engine::manager::card::CardOpType::SimulateDissolveCard as i32,
                ),
                param1: Some(4),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap();
    let skills = |cards: &[CardInfo]| {
        cards
            .iter()
            .filter_map(|card| card.skill_id)
            .collect::<Vec<_>>()
    };

    assert_eq!(
        skills(&round.before_cards1),
        skills(runtime.managers.card.hand())
    );
    assert_eq!(
        skills(&round.team_a_cards1),
        skills(runtime.managers.card.team_cards())
    );
    assert_eq!(skills(&round.before_cards2), vec![200, 300, 400, 100]);
    assert_eq!(skills(&round.team_a_cards2), vec![100, 200]);
    assert_eq!(
        skills(runtime.managers.card.hand()),
        vec![200, 300, 400, 101, 200]
    );
    assert!(
        round
            .fight_step
            .iter()
            .any(|step| step.act_effect.iter().any(|effect| {
                effect.effect_type
                    == Some(sonettobuf::effect_type_enum::EffectType::Cardscompose as i32)
            }))
    );
}

#[test]
fn phase_two_snapshot_precedes_hedone_energy_absorption() {
    crate::test_support::init_config();
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                model_id: Some(3156),
                team_type: Some(1),
                current_hp: Some(100),
                buffs: vec![sonettobuf::BuffInfo {
                    uid: Some(20),
                    buff_id: Some(31560185),
                    from_uid: Some(10),
                    act_info: vec![sonettobuf::BuffActInfo {
                        act_id: Some(1159),
                        param: vec![0, 10, 0],
                        str_param: Some(String::new()),
                    }],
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
    let card = |skill_id| CardInfo {
        uid: Some(10),
        skill_id: Some(skill_id),
        temp_card: Some(false),
        ..Default::default()
    };
    let hand = vec![
        card(31446012),
        card(31446022),
        card(31446062),
        CardInfo {
            hero_id: Some(3156),
            extra_infos: [5, 8]
                .into_iter()
                .map(|key| sonettobuf::CardExtraInfo {
                    key: Some(key),
                    values: vec!["HedoneCard".to_owned()],
                })
                .collect(),
            ..card(31560181)
        },
    ];
    let mut runtime = runtime(fight);
    runtime
        .managers
        .execute_card(crate::engine::manager::card::CardCommand::Setup(
            CardSetup {
                hand: hand.clone(),
                draw_pile: vec![card(31446012), card(31446022), card(31446062)],
                deck_num: 3,
            },
        ))
        .unwrap();

    let round = runtime
        .build_begin_round_from_schedule(&BeginRoundRequest::default())
        .unwrap();

    assert_eq!(
        round
            .before_cards2
            .iter()
            .filter_map(|card| card.skill_id)
            .collect::<Vec<_>>(),
        hand.iter()
            .filter_map(|card| card.skill_id)
            .collect::<Vec<_>>()
    );
}

#[test]
fn opening_random_pool_never_contains_an_ultimate() {
    crate::test_support::init_config();
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                current_hp: Some(100),
                ex_point: Some(4),
                ex_skill: Some(900),
                skill_group1: vec![100],
                skill_group2: vec![200],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut runtime = runtime(fight);
    runtime.managers.ex_point.add(10, 10, 1, 0);

    assert_eq!(
        super::start::available_player_cards(runtime.managers.catalog(), &runtime.fight)
            .into_iter()
            .filter_map(|card| card.skill_id)
            .collect::<Vec<_>>(),
        vec![100, 200]
    );
}

#[test]
fn finished_round_does_not_promote_reserves_and_still_projects_the_next_round() {
    crate::test_support::init_config();
    let entity = |uid, hp, position| FightEntityInfo {
        uid: Some(uid),
        team_type: Some(if uid > 0 { 1 } else { 2 }),
        current_hp: Some(hp),
        position: Some(position),
        ..Default::default()
    };
    let mut runtime = runtime(Fight {
        cur_round: Some(1),
        version: Some(6),
        attacker: Some(FightTeam {
            entitys: vec![entity(10, 100, 1)],
            sub_entitys: vec![entity(11, 100, -1)],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![entity(-1, 100, 1)],
            ..Default::default()
        }),
        ..Default::default()
    });
    runtime.managers.hp.lose(10, 100, -1);

    let round = runtime
        .build_begin_round_from_schedule(&BeginRoundRequest::default())
        .unwrap();

    assert_eq!(round.is_finish, Some(true));
    assert!(!round.next_round_begin_step.is_empty());
    assert_eq!(
        runtime.fight.attacker.as_ref().unwrap().entitys[0].uid,
        Some(10)
    );
    assert_eq!(
        runtime.fight.attacker.as_ref().unwrap().sub_entitys[0].uid,
        Some(11)
    );
    assert!(round.fight_step.iter().all(|step| {
        step.act_effect.iter().all(|effect| {
            effect.effect_type != Some(sonettobuf::effect_type_enum::EffectType::Changehero as i32)
        })
    }));
}

#[test]
fn rouge_team_action_points_are_used_on_the_next_round_once() {
    crate::test_support::init_config();
    let fight = Fight {
        cur_round: Some(1),
        version: Some(6),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                current_hp: Some(100),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let run = || {
        let mut rt = runtime(fight.clone());
        rt.configure_rouge(crate::rouge::RougeContext::default());
        rt.start_round_with_determinism(
            crate::engine::runtime::determinism::RoundDeterminism::with_seed(17),
        )
        .unwrap();
        let base = rt.round_state.act_point;
        crate::rouge::queue_next_round_action_points(&mut rt.managers, 4);
        let next = rt.advance_round(BeginRoundRequest::default()).unwrap();
        assert_eq!(rt.round_state.act_point, base + 4);
        assert_eq!(crate::rouge::pending_action_point_bonus(&rt.managers), 0);
        let following = rt.advance_round(BeginRoundRequest::default()).unwrap();
        assert_eq!(rt.round_state.act_point, base);
        (next, following)
    };
    assert_eq!(run(), run());
}

#[test]
fn fish_glasses_have_persistent_action_point_only_in_danger_or_crisis() {
    crate::test_support::init_config();
    for danger in [false, true] {
        let fight = Fight {
            cur_round: Some(1),
            version: Some(6),
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(10),
                    current_hp: Some(100),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(-1),
                    current_hp: Some(100),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut rt = runtime(fight);
        rt.configure_rouge(crate::rouge::RougeContext {
            danger_or_crisis: danger,
            artefacts: vec![crate::rouge::Artefact {
                uid: 1,
                item_id: 8330417,
                ..Default::default()
            }],
            ..Default::default()
        });
        rt.start_round_with_determinism(
            crate::engine::runtime::determinism::RoundDeterminism::with_seed(17),
        )
        .unwrap();
        assert_eq!(rt.round_state.act_point, if danger { 2 } else { 1 });
        rt.advance_round(BeginRoundRequest::default()).unwrap();
        assert_eq!(rt.round_state.act_point, if danger { 2 } else { 1 });
    }
}
