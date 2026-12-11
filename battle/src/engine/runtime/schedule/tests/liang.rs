use super::*;

#[test]
fn liang_configured_skill_coverage_audit() {
    init_config();
    let catalog = SkillEffectCatalog::from_game_db(config::configs::get());
    let mut found = 0;
    for skill_id in 31100100..=31100599 {
        if catalog.get(skill_id).is_some() {
            found += 1;
            assert!(
                catalog.issues(skill_id).is_empty(),
                "Liang {skill_id}: {:?}",
                catalog.issues(skill_id)
            );
        }
    }
    assert!(found > 100);
}

#[test]
fn liang_euphoria_nuo_dance_counts_other_allies_extra_actions_up_to_five() {
    use crate::engine::skill::{
        action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
        condition::extra::ExtraSkillKind,
    };
    init_config();
    let hero = |uid, model, pos| FightEntityInfo {
        uid: Some(uid),
        model_id: Some(model),
        team_type: Some(1),
        position: Some(pos),
        current_hp: Some(100_000),
        attr: Some(HeroAttribute {
            hp: Some(100_000),
            attack: Some(1000),
            ..Default::default()
        }),
        ..Default::default()
    };
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![
                FightEntityInfo {
                    passive_skill: vec![31100201],
                    skill_group1: vec![31100111],
                    ..hero(10, 3110, 1)
                },
                FightEntityInfo {
                    skill_group1: vec![30230111],
                    ..hero(11, 3023, 2)
                },
            ],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                model_id: Some(1001),
                team_type: Some(2),
                position: Some(1),
                current_hp: Some(1_000_000),
                attr: Some(HeroAttribute {
                    hp: Some(1_000_000),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut rng = RoundDeterminism::with_seed(42);
    let mut attack = |managers: &mut BattleManagers, source_uid, skill_id| {
        let mut skill = SkillInvocation::from(SkillRequest {
            source_uid,
            skill_id,
        });
        skill.mode = SkillExecutionMode::Active;
        skill.extra_skill_kind = Some(ExtraSkillKind::FollowUp);
        skill.target = SkillTarget::Explicit(-1);
        drain::run_action(
            managers,
            &pool,
            &catalog,
            &mut rng,
            TargetContext::default(),
            [],
            skill,
        )
        .unwrap();
    };
    attack(&mut managers, 10, 31100111);
    assert_eq!(
        managers.buff.buff_id_amount(10, 31100201),
        0,
        "Liang's own follow-up does not count as another ally"
    );
    for _ in 0..7 {
        attack(&mut managers, 11, 30230111);
    }
    assert_eq!(managers.buff.buff_id_amount(10, 31100201), 5);
}

#[test]
fn liang_euphoria_round_start_casts_ritual_and_spends_five_moxie() {
    init_config();
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                model_id: Some(3110),
                team_type: Some(1),
                position: Some(1),
                current_hp: Some(100_000),
                ex_point: Some(5),
                ex_point_type: Some(0),
                ex_skill_level: Some(0),
                ex_skill: Some(31100521),
                passive_skill: vec![31100511],
                attr: Some(HeroAttribute {
                    hp: Some(100_000),
                    attack: Some(1_000),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                model_id: Some(1001),
                team_type: Some(2),
                position: Some(1),
                current_hp: Some(100_000),
                attr: Some(HeroAttribute {
                    hp: Some(100_000),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let (result, _) = run_start(
        crate::catalog::BattleCatalog::new(config::configs::get()),
        &mut managers,
        &pool,
        &catalog,
        &mut RoundDeterminism::with_seed(42),
        TargetContext::default(),
        CardSetup {
            hand: vec![],
            draw_pile: vec![],
            deck_num: 0,
        },
        0,
    )
    .unwrap();
    assert!(result.events.iter().any(|event| matches!(event, BattleEvent::SkillAction(action) if action.source_uid == 10 && action.skill_id == 31100521 && action.phase == crate::engine::skill::action::SkillPhase::Immediate)), "ritual must cast, events: {:?}", result.events);
    assert_eq!(managers.ex_point.get(10), 0);
    assert!(
        managers.hp.current(-1) < 100_000,
        "ritual must damage the opposing team"
    );
}

#[test]
fn liang_card_area_extends_only_left_and_overlap_direct_statuses() {
    init_config();
    for (hand_len, selected, skill_id, expected_buff, expected_duration) in [
        (6, 5, 31100541, 31100541, 2),
        (6, 0, 31100541, 31100542, 1),
        (1, 0, 31100541, 31100542, 2),
        (6, 5, 31100543, 31100543, 2),
    ] {
        let hero = |uid, model, pos| FightEntityInfo {
            uid: Some(uid),
            model_id: Some(model),
            team_type: Some(1),
            position: Some(pos),
            current_hp: Some(100_000),
            attr: Some(HeroAttribute {
                hp: Some(100_000),
                attack: Some(1000),
                ..Default::default()
            }),
            ..Default::default()
        };
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![
                    FightEntityInfo {
                        skill_group2: vec![31100541, 31100542, 31100543],
                        buffs: vec![BuffInfo {
                            uid: Some(100),
                            buff_id: Some(31100561),
                            from_uid: Some(10),
                            duration: Some(3),
                            ..Default::default()
                        }],
                        ..hero(10, 3110, 1)
                    },
                    hero(11, 3023, 2),
                ],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(-1),
                    model_id: Some(1001),
                    position: Some(1),
                    team_type: Some(2),
                    current_hp: Some(100_000),
                    attr: Some(HeroAttribute {
                        hp: Some(100_000),
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        managers
            .execute_card(CardCommand::Setup(CardSetup {
                hand: (0..hand_len)
                    .map(|_| CardInfo {
                        uid: Some(10),
                        skill_id: Some(skill_id),
                        ..Default::default()
                    })
                    .collect(),
                draw_pile: vec![],
                deck_num: 0,
            }))
            .unwrap();
        run_player_action_queue(
            &mut managers,
            &pool,
            &catalog,
            &mut RoundDeterminism::with_seed(42),
            TargetContext::default(),
            [CardPlay {
                origin: CARD_PLAY_ORIGIN,
                hand_index: selected,
                target_uid: Some(11),
                chosen_skill_id: None,
                choice: None,
                recorded_skill: None,
            }],
            1,
            crate::engine::manager::emitter::UID,
        )
        .unwrap();
        let buff = managers
            .buff
            .active_for(11)
            .find(|buff| buff.buff_id == Some(expected_buff))
            .expect("selected protection must be granted");
        assert_eq!(
            buff.duration,
            Some(expected_duration),
            "hand length {hand_len}, selected {selected}"
        );
    }
}

#[test]
fn liang_region_cards_trigger_the_three_configured_followups() {
    init_config();
    for (initial, hand_len, selected, expected, speed_layers, points) in [
        ("897#2#2#2#2#2", 6, 0, 31100561, 0, 6),
        ("897#1#1#1#1#1", 6, 5, 31100563, 0, 6),
        ("897#2#2#1#1#3", 1, 0, 31100562, 0, 6),
        ("897#2#2#2", 6, 0, 31100561, 2, 4),
    ] {
        let hero = |uid, model, pos| FightEntityInfo {
            uid: Some(uid),
            model_id: Some(model),
            position: Some(pos),
            team_type: Some(1),
            current_hp: Some(100_000),
            attr: Some(HeroAttribute {
                hp: Some(100_000),
                attack: Some(1000),
                ..Default::default()
            }),
            ..Default::default()
        };
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![
                    FightEntityInfo {
                        buffs: vec![
                            BuffInfo {
                                uid: Some(100),
                                buff_id: Some(31100561),
                                from_uid: Some(10),
                                duration: Some(3),
                                ..Default::default()
                            },
                            BuffInfo {
                                uid: Some(101),
                                buff_id: Some(31100551),
                                from_uid: Some(10),
                                duration: Some(3),
                                act_common_params: Some(initial.into()),
                                ..Default::default()
                            },
                        ]
                        .into_iter()
                        .chain((speed_layers > 0).then_some(BuffInfo {
                            uid: Some(102),
                            buff_id: Some(31100271),
                            from_uid: Some(10),
                            layer: Some(speed_layers),
                            count: Some(1),
                            ..Default::default()
                        }))
                        .collect(),
                        ..hero(10, 3110, 1)
                    },
                    FightEntityInfo {
                        skill_group1: vec![30230111, 30230112, 30230113],
                        ..hero(11, 3023, 2)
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
                    attr: Some(HeroAttribute {
                        hp: Some(1_000_000),
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut random = RoundDeterminism::with_seed(42);
        managers
            .execute_card(CardCommand::Setup(CardSetup {
                hand: (0..hand_len)
                    .map(|_| CardInfo {
                        uid: Some(11),
                        skill_id: Some(30230111),
                        ..Default::default()
                    })
                    .collect(),
                draw_pile: vec![],
                deck_num: 0,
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
                hand_index: selected,
                target_uid: Some(-1),
                chosen_skill_id: None,
                choice: None,
                recorded_skill: None,
            }],
            1,
            crate::engine::manager::emitter::UID,
        )
        .unwrap();
        assert!(result.events.iter().any(|event| matches!(event, BattleEvent::SkillAction(action) if action.source_uid == 10 && action.skill_id == expected && action.phase == crate::engine::skill::action::SkillPhase::Immediate)),
            "initial {initial}, selected {selected}, expected follow-up {expected}; events: {:?}", result.events);
        let played_skill = if selected == 5 { 30230111 } else { 30230112 };
        assert!(result.events.iter().any(|event| matches!(event, BattleEvent::SkillAction(action) if action.source_uid == 11 && action.skill_id == played_skill && action.phase == crate::engine::skill::action::SkillPhase::Immediate)),
            "right/overlap cards must rank up, left cards must keep their rank");
        for uid in [10, 11] {
            assert_eq!(
                managers.buff.buff_id_amount(uid, 31100202),
                points,
                "each spent point grants one stack to the team"
            );
        }
        assert_eq!(
            managers
                .buff
                .snapshot(10, 101)
                .unwrap()
                .act_common_params
                .as_deref(),
            Some("")
        );
    }
}

#[test]
fn liang_peace_applies_ritual_dance_and_attack_time_buffs_to_the_real_hit() {
    init_config();
    let status = |uid, buff_id, source| BuffInfo {
        uid: Some(uid),
        buff_id: Some(buff_id),
        from_uid: Some(source),
        duration: Some(3),
        layer: Some(1),
        ..Default::default()
    };
    let hit = |dance_layers: i64, flocksong: bool, rousing_morale: bool, glow: i32| {
        let mut buffs = vec![
            status(100, 31100561, 10),
            BuffInfo {
                act_common_params: Some("897#1#1#1#1#1".into()),
                ..status(101, 31100551, 10)
            },
        ];
        buffs.extend((0..dance_layers).map(|layer| status(110 + layer, 31100201, 10)));
        buffs.extend(flocksong.then(|| status(120, 31460125, 11)));
        buffs.extend(rousing_morale.then(|| BuffInfo {
            count: Some(1),
            ..status(121, 301, 11)
        }));
        if glow > 0 {
            for (uid, buff_id) in [(122, 31390175), (123, 31390176)] {
                buffs.push(BuffInfo {
                    act_info: buff_act::attr_by_heat_scale::snapshot(buff_id, glow).unwrap(),
                    ..status(uid, buff_id, 11)
                });
            }
        }
        let fight = Fight {
            version: Some(7),
            battle_id: Some(103370111),
            attacker: Some(FightTeam {
                entitys: vec![
                    FightEntityInfo {
                        uid: Some(10),
                        model_id: Some(3110),
                        position: Some(1),
                        team_type: Some(1),
                        current_hp: Some(100_000),
                        attr: Some(HeroAttribute {
                            hp: Some(100_000),
                            attack: Some(2_400),
                            ..Default::default()
                        }),
                        buffs,
                        ..Default::default()
                    },
                    FightEntityInfo {
                        uid: Some(11),
                        model_id: Some(3023),
                        position: Some(2),
                        team_type: Some(1),
                        current_hp: Some(100_000),
                        attr: Some(HeroAttribute {
                            hp: Some(100_000),
                            ..Default::default()
                        }),
                        skill_group2: vec![30230121, 30230122, 30230123],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(-1),
                    model_id: Some(103370111),
                    position: Some(1),
                    team_type: Some(2),
                    current_hp: Some(200_000_000),
                    attr: Some(HeroAttribute {
                        hp: Some(200_000_000),
                        defense: Some(1_400),
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut rng = RoundDeterminism::with_seed(42);
        rng.enqueue_hidden_crits(31100563, 10, [false]);
        managers
            .execute_card(CardCommand::Setup(CardSetup {
                hand: (0..6)
                    .map(|_| CardInfo {
                        uid: Some(11),
                        skill_id: Some(30230121),
                        ..Default::default()
                    })
                    .collect(),
                draw_pile: Vec::new(),
                deck_num: 0,
            }))
            .unwrap();
        let result = run_player_action_queue(
            &mut managers,
            &pool,
            &catalog,
            &mut rng,
            TargetContext::default(),
            [CardPlay {
                origin: CARD_PLAY_ORIGIN,
                hand_index: 5,
                target_uid: Some(10),
                chosen_skill_id: None,
                choice: None,
                recorded_skill: None,
            }],
            1,
            crate::engine::manager::emitter::UID,
        )
        .unwrap();
        assert_eq!(managers.buff.has_buff_id(10, 31390175), glow > 0);
        result
            .events
            .iter()
            .find_map(|event| match event {
                BattleEvent::Hit(hit) if hit.skill_id == 31100563 && hit.target_uid == -1 => {
                    Some(hit.resolved_damage)
                }
                _ => None,
            })
            .expect("six points cast the real Peace attack")
    };
    let introduction = hit(7, false, false, 0);
    let no_flock_eight = hit(8, false, false, 0);
    let flock_seven = hit(7, true, false, 0);
    let flock_eight = hit(8, true, false, 0);
    let with_morale = hit(8, true, true, 0);
    let with_glow = hit(8, true, true, 600);

    assert!(no_flock_eight > introduction);
    assert!(
        i64::from(flock_eight) * i64::from(introduction)
            > i64::from(flock_seven) * i64::from(no_flock_eight),
        "the eight-stack threshold also increases the value of Incantation Might"
    );
    assert!(with_morale > flock_eight, "Rousing Morale must affect the Peace hit");
    assert!(
        with_glow > with_morale * 18 / 10,
        "Lingering Glow's two bonuses must both affect the real hit ({with_morale} -> {with_glow})"
    );
}

#[test]
fn liang_banish_evil_three_ranks_deal_damage_and_extend_allied_resolve() {
    init_config();
    let entity = |uid, model_id, team, position| FightEntityInfo {
        uid: Some(uid),
        model_id: Some(model_id),
        team_type: Some(team),
        position: Some(position),
        current_hp: Some(1_000_000),
        attr: Some(HeroAttribute {
            hp: Some(1_000_000),
            attack: Some(2_000),
            defense: Some(1_000),
            ..Default::default()
        }),
        ..Default::default()
    };
    for (first_skill, resolve, arise, dance) in [
        (31100111, 31100111, 31100131, 0),
        (31100531, 31100202, 31100561, 4),
    ] {
        let buff = |uid, id| BuffInfo {
            uid: Some(uid),
            buff_id: Some(id),
            from_uid: Some(10),
            duration: Some(2),
            layer: Some(1),
            ..Default::default()
        };
        let mut buffs = vec![buff(100, arise), buff(101, resolve)];
        buffs.extend((0..dance).map(|index| buff(110 + index, 31100201)));
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![
                    FightEntityInfo {
                        skill_group1: (first_skill..first_skill + 3).collect(),
                        buffs,
                        ..entity(10, 3110, 1, 1)
                    },
                    FightEntityInfo {
                        buffs: vec![buff(120, resolve)],
                        skill_group1: vec![30230111, 30230112, 30230113],
                        ..entity(11, 3023, 1, 2)
                    },
                ],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![entity(-1, 1001, 2, 1)],
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut last_damage = 0;
        for skill_id in first_skill..first_skill + 3 {
            let mut managers = BattleManagers::seeded(&fight);
            let mut rng = RoundDeterminism::with_seed(42);
            rng.enqueue_hidden_crits(skill_id, 10, [false]);
            managers
                .execute_card(CardCommand::Setup(CardSetup {
                    hand: (0..7)
                        .map(|_| CardInfo {
                            uid: Some(11),
                            skill_id: Some(30230111),
                            ..Default::default()
                        })
                        .chain(std::iter::once(CardInfo {
                            uid: Some(10),
                            skill_id: Some(skill_id),
                            ..Default::default()
                        }))
                        .collect(),
                    draw_pile: Vec::new(),
                    deck_num: 0,
                }))
                .unwrap();
            let result = run_player_action_queue(
                &mut managers,
                &pool,
                &catalog,
                &mut rng,
                TargetContext::default(),
                [CardPlay {
                    origin: CARD_PLAY_ORIGIN,
                    hand_index: 7,
                    target_uid: Some(-1),
                    chosen_skill_id: None,
                    choice: None,
                    recorded_skill: None,
                }],
                1,
                crate::engine::manager::emitter::UID,
            )
            .unwrap();
            let damage = result
                .events
                .iter()
                .find_map(|event| match event {
                    BattleEvent::Hit(hit) if hit.skill_id == skill_id => Some(hit.resolved_damage),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("skill {skill_id} damages the selected enemy"));
            assert!(damage > last_damage, "skill {skill_id}");
            last_damage = damage;
            assert_eq!(managers.buff.snapshot(10, 101).unwrap().duration, Some(3));
            assert_eq!(managers.buff.snapshot(11, 120).unwrap().duration, Some(3));
            let kind = result.events.iter().find_map(|event| match event {
                BattleEvent::AllyAction(action) if action.skill_id == skill_id => {
                    Some(action.extra_skill_kind)
                }
                _ => None,
            });
            assert_eq!(kind, Some(i32::from(dance >= 4)), "skill {skill_id}");
        }
    }
}

#[test]
fn liang_protection_reacts_to_attack_and_being_attacked_and_spends_duration() {
    use crate::engine::skill::action::{
        SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget,
    };
    init_config();
    let combatant = |uid, model, team, pos| FightEntityInfo {
        uid: Some(uid),
        model_id: Some(model),
        position: Some(pos),
        team_type: Some(team),
        current_hp: Some(100_000),
        attr: Some(HeroAttribute {
            hp: Some(100_000),
            attack: Some(1000),
            ..Default::default()
        }),
        ..Default::default()
    };
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![
                combatant(10, 3110, 1, 1),
                FightEntityInfo {
                    skill_group1: vec![30230111],
                    buffs: vec![BuffInfo {
                        uid: Some(101),
                        buff_id: Some(31100541),
                        from_uid: Some(10),
                        duration: Some(2),
                        ..Default::default()
                    }],
                    ..combatant(11, 3023, 1, 2)
                },
            ],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                skill_group1: vec![102611],
                ..combatant(-1, 1001, 2, 1)
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut random = RoundDeterminism::with_seed(42);
    assert!(
        crate::engine::skill::subscriber::for_active_buffs(
            &managers,
            crate::engine::event::kind::EventKind::SkillAction
        )
        .iter()
        .any(|s| s.key.definition.opcode == 899),
        "899 must subscribe to skill actions"
    );
    let mut attack = |managers: &mut BattleManagers, source_uid, skill_id, target_uid| {
        let mut skill = SkillInvocation::from(SkillRequest {
            source_uid,
            skill_id,
        });
        skill.mode = SkillExecutionMode::Active;
        skill.card_index = 1;
        skill.target = SkillTarget::Explicit(target_uid);
        drain::run_action(
            managers,
            &pool,
            &catalog,
            &mut random,
            TargetContext::default(),
            [],
            skill,
        )
        .unwrap()
    };
    let first = attack(&mut managers, 11, 30230111, -1);
    assert_eq!(first.events.iter().filter(|event| matches!(event, BattleEvent::SkillAction(action) if action.source_uid == 10 && action.skill_id == 31100531 && action.phase == crate::engine::skill::action::SkillPhase::Immediate)).count(), 1, "events: {:?}", first.events);
    assert_eq!(managers.buff.snapshot(11, 101).unwrap().duration, Some(1));
    let second = attack(&mut managers, -1, 102611, 11);
    assert_eq!(second.events.iter().filter(|event| matches!(event, BattleEvent::SkillAction(action) if action.source_uid == 10 && action.skill_id == 31100531 && action.phase == crate::engine::skill::action::SkillPhase::Immediate)).count(), 1);
    assert!(managers.buff.snapshot(11, 101).is_none());

    let mut round_managers = BattleManagers::seeded(&fight);
    let round = run_entity_settlement(
        &mut round_managers,
        &pool,
        &catalog,
        &mut RoundDeterminism::with_seed(42),
        TargetContext::default(),
        &[10, 11],
        SettlementSide::Attacker,
    )
    .unwrap();
    assert_eq!(round.output.events.iter().filter(|event| matches!(event, BattleEvent::SkillAction(action) if action.source_uid == 10 && action.skill_id == 31100531 && action.phase == crate::engine::skill::action::SkillPhase::Immediate)).count(), 1);
    assert_eq!(
        round_managers.buff.snapshot(11, 101).unwrap().duration,
        Some(1)
    );
}

#[test]
fn liang_casts_five_rank_three_followups_after_playing_lorentz_prints() {
    use crate::engine::skill::action::{SkillPhase, SkillRequest};
    init_config();

    let combatant = |uid, model, team, position, hp| FightEntityInfo {
        uid: Some(uid),
        model_id: Some(model),
        team_type: Some(team),
        position: Some(position),
        current_hp: Some(hp),
        attr: Some(HeroAttribute {
            hp: Some(hp),
            attack: Some(1000),
            ..Default::default()
        }),
        ..Default::default()
    };
    let blessing = 31100549;
    let ultimate = 31390134;
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![
                FightEntityInfo {
                    ex_point: Some(5),
                    ex_skill: Some(ultimate),
                    passive_skill: vec![31390162],
                    ..combatant(10, 3139, 1, 1, 100_000)
                },
                FightEntityInfo {
                    skill_group2: vec![31100547, 31100548, blessing],
                    ..combatant(11, 3110, 1, 2, 100_000)
                },
                combatant(12, 3023, 1, 3, 100_000),
            ],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![
                combatant(-1, 103370111, 2, 1, 100_000_000),
                combatant(-2, 103370112, 2, 2, 1),
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut rng = RoundDeterminism::with_seed(42);
    let context = TargetContext::default();
    run_start(
        managers.catalog(),
        &mut managers,
        &pool,
        &catalog,
        &mut rng,
        context,
        CardSetup {
            hand: vec![],
            draw_pile: vec![],
            deck_num: 0,
        },
        0,
    )
    .unwrap();
    managers.begin_round();
    managers.ex_point.set(10, 10, 5, 0);
    managers
        .execute_card(CardCommand::Setup(CardSetup {
            hand: vec![
                CardInfo {
                    uid: Some(10),
                    skill_id: Some(ultimate),
                    ..Default::default()
                },
                CardInfo {
                    uid: Some(11),
                    skill_id: Some(blessing),
                    ..Default::default()
                },
            ],
            draw_pile: vec![],
            deck_num: 0,
        }))
        .unwrap();
    run_player_action_queue(
        &mut managers,
        &pool,
        &catalog,
        &mut rng,
        context,
        [CardPlay {
            origin: CARD_PLAY_ORIGIN,
            hand_index: 0,
            target_uid: Some(10),
            chosen_skill_id: None,
            choice: None,
            recorded_skill: Some(SkillRequest {
                source_uid: 11,
                skill_id: blessing,
            }),
        }],
        1,
        crate::engine::manager::emitter::UID,
    )
    .unwrap();
    let recorded = managers.buff.active_for(10)
        .find(|buff| buff.buff_id == Some(235004)).unwrap();
    assert_eq!(
        recorded.act_info[0].str_param.as_deref(),
        Some("5,31100549"),
    );

    run_round_start_split(
        &mut managers,
        &pool,
        &catalog,
        &mut rng,
        TargetContext {
            current_round: 2,
            ..context
        },
        1,
    )
    .unwrap();
    let printed = |card: &CardInfo| {
        card.uid == Some(11) && card.skill_id == Some(blessing) && card.temp_card == Some(true)
    };
    assert_eq!(
        managers
            .card
            .hand()
            .iter()
            .filter(|card| printed(card))
            .count(),
        5
    );
    for _ in 0..5 {
        let hand_index = managers.card.hand().iter().position(printed).unwrap();
        run_player_action_queue(
            &mut managers,
            &pool,
            &catalog,
            &mut rng,
            context,
            [CardPlay {
                origin: CARD_PLAY_ORIGIN,
                hand_index,
                target_uid: Some(12),
                chosen_skill_id: None,
                choice: None,
                recorded_skill: None,
            }],
            1,
            crate::engine::manager::emitter::UID,
        )
        .unwrap();
    }
    let protection = managers
        .buff
        .active_for(12)
        .find(|buff| buff.buff_id == Some(31100546))
        .unwrap();
    assert_eq!(protection.duration, Some(5));

    let settlement =
        run_attacker_round_end(&mut managers, &pool, &catalog, &mut rng, context).unwrap();
    let followups: Vec<_> = settlement
        .events
        .iter()
        .filter_map(|event| match event {
            BattleEvent::SkillAction(action)
                if action.source_uid == 11
                    && action.skill_id == 31100539
                    && action.phase == SkillPhase::Immediate =>
            {
                Some(action.target_uid)
            }
            _ => None,
        })
        .collect();
    assert_eq!(followups, [-2, -1, -1, -1, -1]);
    assert!(managers.hp.current(-1) < 100_000_000);
    assert!(!managers.buff.has_buff_id(12, 31100546));
}
