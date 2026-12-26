use super::*;

#[test]
fn target_1019_selects_bedrock_on_the_casters_team() {
    init_config();
    let labeled = |uid, position| FightEntityInfo {
        model_id: Some(801420403),
        ..entity_at(uid, position)
    };
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![labeled(10, 1)],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![entity_at(-1, 1), labeled(-2, 2)],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    assert_eq!(pool.entity(-2).unwrap().model_label, 19);
    assert_eq!(
        resolve_code(1019, -1, &pool, &mut RoundDeterminism::default()),
        vec![-2]
    );
    assert_eq!(
        resolve_code(1019, 10, &pool, &mut RoundDeterminism::default()),
        vec![10]
    );
}

#[test]
fn old_answers_target_codes_select_the_matching_boss_on_the_same_side() {
    init_config();
    let labeled = |uid, position, model_id| FightEntityInfo {
        model_id: Some(model_id),
        ..entity_at(uid, position)
    };
    let pool = TargetPool::from_fight(&Fight {
        attacker: Some(FightTeam {
            entitys: vec![labeled(10, 1, 801630301)],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![
                entity_at(-1, 1),
                labeled(-2, 2, 801630301),
                labeled(-3, 3, 801630302),
            ],
            ..Default::default()
        }),
        ..Default::default()
    });
    assert_eq!(
        resolve_code(1022, -1, &pool, &mut RoundDeterminism::default()),
        vec![-2]
    );
    assert_eq!(
        resolve_code(1023, -1, &pool, &mut RoundDeterminism::default()),
        vec![-3]
    );
    assert_eq!(
        resolve_code(1022, 10, &pool, &mut RoundDeterminism::default()),
        vec![10]
    );
}

#[test]
fn unmapped_target_codes_are_detectable_before_capture_override() {
    assert!(is_mapped_target_code(
        crate::engine::skill::target::request::SOURCE_TARGET_CODE
    ));
    assert!(is_mapped_target_code(128));
    assert!(is_mapped_target_code(208));
    assert!(is_mapped_target_code(3102));
    assert!(!is_mapped_target_code(999));
}

#[test]
fn afflatus_target_codes_select_matching_allies() {
    let entity = |uid, position, career| FightEntityInfo {
        career: Some(career),
        ..entity_at(uid, position)
    };
    let pool = TargetPool::from_fight(&Fight {
        attacker: Some(FightTeam {
            entitys: vec![entity(10, 1, 2), entity(11, 2, 2), entity(12, 3, 3)],
            ..Default::default()
        }),
        ..Default::default()
    });

    assert_eq!(
        resolve_code(3102, 10, &pool, &mut RoundDeterminism::default()),
        vec![10, 11]
    );
    assert_eq!(
        resolve_code(3103, 10, &pool, &mut RoundDeterminism::default()),
        vec![12]
    );
}

#[test]
fn overlapping_enemy_codes_keep_their_exact_rules() {
    assert_eq!(target_rule(210), Some(TargetRule::LowestHpPercentageEnemy));
    assert_eq!(target_rule(221), Some(TargetRule::PriorityBossEnemy));
    assert_eq!(target_rule(231), Some(TargetRule::EnemyPosition(2)));
    assert_eq!(target_rule(233), Some(TargetRule::Runtime));
    assert_eq!(target_rule(232), Some(TargetRule::EnemyPosition(7)));
    assert_eq!(target_rule(234), Some(TargetRule::AssistBoss));
}

#[test]
fn target_309_is_the_selected_bound_ally() {
    assert_eq!(target_rule(309), Some(TargetRule::BoundAlly));
    assert_eq!(targets_enemy(309), Some(false));
}

#[test]
fn target_203_selects_the_event_source() {
    init_config();
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![entity_at(10, 1)],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![entity_at(-10, 1)],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);

    assert_eq!(
        resolve_code_with_context(
            203,
            -10,
            &pool,
            &mut RoundDeterminism::default(),
            TargetContext {
                runtime_target_uid: -10,
                event_source_uid: 10,
                ..Default::default()
            },
        ),
        vec![10]
    );
}

#[test]
fn adjacent_front_and_behind_targets_keep_their_direction() {
    init_config();
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![entity_at(10, 1), entity_at(11, 2), entity_at(12, 3)],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);

    assert_eq!(
        resolve_code(128, 11, &pool, &mut RoundDeterminism::default()),
        vec![10]
    );
    assert_eq!(
        resolve_code(129, 11, &pool, &mut RoundDeterminism::default()),
        vec![12]
    );
}

#[test]
fn target_131_selects_a_random_other_ally() {
    init_config();
    let fight = Fight {
        defender: Some(FightTeam {
            entitys: vec![entity_at(-3, 1), entity_at(-2, 2), entity_at(-1, 3)],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut determinism = RoundDeterminism::default();
    determinism.enqueue_skill_target_choices([SkillTargetChoice {
        skill_id: 1001,
        source_uid: -3,
        target_code: 131,
        targets: vec![-1],
        additional_targets: Vec::new(),
        crit_targets: Vec::new(),
        additional_crit_targets: Vec::new(),
    }]);

    assert_eq!(resolve_code(131, -3, &pool, &mut determinism), vec![-1]);
}

#[test]
fn captured_ally_slot_targets_select_exact_positions() {
    init_config();
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![
                entity_at(10, 1),
                entity_at(11, 2),
                entity_at(12, 3),
                entity_at(13, 4),
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);

    for (code, uid) in [(124, 10), (125, 11), (126, 12), (127, 13)] {
        assert_eq!(
            resolve_code(code, 0, &pool, &mut RoundDeterminism::default()),
            vec![uid]
        );
    }
}

#[test]
fn scylla_retargets_the_living_front_after_a_ko_without_moving_slot_effects() {
    init_config();
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![entity_at(10, 1), entity_at(12, 3), entity_at(11, 2)],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![entity_at(-1, 1)],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let request = TargetRequest {
        code: 222,
        raw: vec![],
    };
    for expected in [Some(10), Some(11), Some(12), None] {
        let live = pool.runtime_view(&managers);
        let candidates = TargetResolver::resolve_primary_candidates(
            &request,
            116400131,
            -1,
            &live,
            &RoundDeterminism::default(),
            Some(&managers),
            TargetContext {
                active_skill_is_attack: true,
                ..Default::default()
            },
        );
        assert_eq!(candidates, expected.into_iter().collect::<Vec<_>>());
        if expected != Some(10) {
            assert!(resolve_code(222, -1, &live, &mut RoundDeterminism::default()).is_empty());
        }
        if let Some(uid) = expected {
            managers.hp.lose(uid, 100, 0).unwrap();
        }
    }
}

#[test]
fn priority_boss_target_selects_the_first_configured_boss() {
    init_config();
    let enemy = |uid, model_id, position| FightEntityInfo {
        model_id: Some(model_id),
        ..entity_at(uid, position)
    };
    let fight = Fight {
        episode_id: Some(90001601),
        attacker: Some(FightTeam {
            entitys: vec![entity_at(10, 1)],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![enemy(-2, 900016101, 1), enemy(-3, 900016102, 2)],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);

    assert_eq!(
        resolve_code(221, 10, &pool, &mut RoundDeterminism::default()),
        vec![-2]
    );
}

#[test]
fn lowest_hp_percentage_enemy_uses_current_hp_ratio() {
    init_config();
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![entity_at(10, 1)],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![
                entity_stats(-2, 1, 40, 100, 0),
                entity_stats(-3, 2, 60, 200, 0),
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);

    assert_eq!(
        TargetResolver::resolve(
            &TargetRequest {
                code: 210,
                raw: Vec::new(),
            },
            40,
            10,
            &pool,
            &mut RoundDeterminism::default(),
        ),
        vec![-3]
    );
}

#[test]
fn hp_percentage_targets_use_widened_ratio_arithmetic() {
    init_config();
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![entity_at(10, 1)],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![
                entity_stats(-2, 1, 100_000_000, 100_000_000, 0),
                entity_stats(-3, 2, 90_000_000, 100_000_000, 0),
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);

    assert_eq!(
        resolve_code(210, 10, &pool, &mut RoundDeterminism::default()),
        vec![-3]
    );
    assert_eq!(
        resolve_code(208, 10, &pool, &mut RoundDeterminism::default()),
        vec![-2]
    );
}

#[test]
fn target_207_selects_the_enemy_with_the_highest_attack() {
    init_config();
    let enemy = |uid, position, attack| FightEntityInfo {
        attr: Some(HeroAttribute {
            hp: Some(100),
            attack: Some(attack),
            ..Default::default()
        }),
        ..entity_at(uid, position)
    };
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![enemy(10, 1, 300), enemy(11, 2, 700), enemy(12, 3, 500)],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![enemy(-2, 1, 300), enemy(-3, 2, 700), enemy(-4, 3, 500)],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);

    assert_eq!(
        TargetResolver::resolve(
            &TargetRequest {
                code: 207,
                raw: Vec::new(),
            },
            22_302_342,
            -3,
            &pool,
            &mut RoundDeterminism::default(),
        ),
        vec![11]
    );
}

#[test]
fn target_234_selects_the_sources_allied_assist_boss() {
    init_config();
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![entity_at(10, 1)],
            assist_boss: Some(FightEntityInfo {
                uid: Some(-1),
                current_hp: Some(100),
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);

    assert_eq!(
        TargetResolver::resolve(
            &TargetRequest {
                code: 234,
                raw: Vec::new(),
            },
            116331900,
            10,
            &pool,
            &mut RoundDeterminism::default(),
        ),
        vec![-1]
    );
}

#[test]
fn status_targets_partition_allies_from_configured_buff_status() {
    init_config();
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![
                entity_at(10, 1),
                FightEntityInfo {
                    buffs: vec![buff(4010, 0)],
                    ..entity_at(11, 2)
                },
                entity_at(12, 3),
            ],
            sub_entitys: vec![
                FightEntityInfo {
                    buffs: vec![buff(4010, 0)],
                    ..entity_at(13, -1)
                },
                entity_at(14, -1),
            ],
            sp_entitys: vec![
                FightEntityInfo {
                    buffs: vec![buff(4010, 0)],
                    ..entity_at(15, 5)
                },
                entity_at(16, 6),
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut determinism = RoundDeterminism::default();
    let resolve = |code, determinism: &mut RoundDeterminism| {
        TargetResolver::resolve(
            &TargetRequest {
                code,
                raw: vec![BuffStatus::Control as i32],
            },
            1001,
            10,
            &pool,
            determinism,
        )
    };

    assert_eq!(resolve(249, &mut determinism), vec![11, 15]);
    assert_eq!(resolve(250, &mut determinism), vec![10, 12, 16]);
}

#[test]
fn target_132_selects_allies_with_the_configured_battle_tag() {
    init_config();
    let entity = |uid, model_id| FightEntityInfo {
        uid: Some(uid),
        model_id: Some(model_id),
        entity_type: Some(1),
        current_hp: Some(100),
        ..Default::default()
    };
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![
                entity(10, 3127),
                entity(11, 3134),
                FightEntityInfo {
                    destiny_stone: Some(308101),
                    destiny_rank: Some(1),
                    ..entity(12, 3081)
                },
                entity(13, 3081),
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);

    assert_eq!(
        TargetResolver::resolve(
            &TargetRequest {
                code: 132,
                raw: vec![114],
            },
            1,
            10,
            &pool,
            &mut RoundDeterminism::default(),
        ),
        vec![10, 11, 12]
    );
}
