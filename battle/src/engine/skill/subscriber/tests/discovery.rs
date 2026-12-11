use super::*;

#[test]
fn filtered_subscribers_match_full_scan_for_poison_and_nested_features() {
    crate::test_support::init_config();
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                team_type: Some(1),
                current_hp: Some(100),
                buffs: vec![
                    BuffInfo {
                        uid: Some(1),
                        buff_id: Some(31260151),
                        from_uid: Some(10),
                        count: Some(1),
                        ..Default::default()
                    },
                    BuffInfo {
                        uid: Some(2),
                        buff_id: Some(31260201),
                        from_uid: Some(10),
                        ..Default::default()
                    },
                    BuffInfo {
                        uid: Some(3),
                        buff_id: Some(30940182),
                        from_uid: Some(10),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                team_type: Some(2),
                current_hp: Some(100),
                buffs: (0..50)
                    .map(|i| BuffInfo {
                        uid: Some(100 + i),
                        buff_id: Some(31420000),
                        from_uid: Some(10),
                        layer: Some(1),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let full = managers.buff.active_features(&managers.hp);
    for event in [
        EventKind::RoundEnd,
        EventKind::Riposte,
        EventKind::BeAttacked,
        EventKind::SkillAction,
        EventKind::BuffAdded,
    ] {
        let expected = for_active_buff_features(&managers, &full, event);
        assert_eq!(
            for_active_buffs(&managers, event),
            expected,
            "event={event:?}"
        );
        let mut expected_owner = expected;
        retain_in_owner_order(&mut expected_owner, &[-1], |item| item.owner_uid);
        assert_eq!(
            active_buffs_for_owners(&managers, event, &[-1]),
            expected_owner,
            "event={event:?}"
        );
    }
    let events = [
        EventKind::RoundEnd,
        EventKind::BeAttacked,
        EventKind::RoundEnd,
    ];
    let mut expected = Vec::new();
    for event in events {
        let mut items = for_active_buff_features(&managers, &full, event);
        items.extend(for_configured_buff_acts(&pool, &managers, &catalog, event));
        for item in items {
            if !expected.contains(&item) {
                expected.push(item);
            }
        }
    }
    let actual = for_compiled_events(&pool, &managers, &catalog, events).unwrap();
    assert_eq!(actual.buff_acts, expected);
    let mut owner_reference = actual.clone();
    retain_in_owner_order(&mut owner_reference.skills, &[-1, 10], |item| {
        item.owner_uid
    });
    retain_in_owner_order(&mut owner_reference.buff_acts, &[-1, 10], |item| {
        item.owner_uid
    });
    assert_eq!(
        for_compiled_owner_events(&pool, &managers, &catalog, events, &[-1, 10]).unwrap(),
        owner_reference
    );
}

#[test]
fn finds_only_rules_subscribed_to_the_published_event() {
    let mut event_slot = SkillEffectSlot::new(
        ParsedBehavior::new(20002, "AddExPoint", vec![1]),
        TargetRequest::self_only(),
    );
    event_slot.conditions = vec![ParsedCondition {
        opcode: 208,
        type_name: "None".to_owned(),
        kind: ParsedConditionKind::None(NoneMode::SkillAction),
        raw_args: Vec::new(),
    }];
    let mut static_slot = SkillEffectSlot::new(
        ParsedBehavior::new(20002, "AddExPoint", vec![1]),
        TargetRequest::self_only(),
    );
    static_slot.conditions = vec![ParsedCondition {
        opcode: 19004,
        type_name: "HasBuffId".to_owned(),
        kind: ParsedConditionKind::BuffId {
            mode: BuffConditionMode::Present,
            buff_ids: vec![1],
        },
        raw_args: vec!["1".to_owned()],
    }];
    let mut catalog = SkillEffectCatalog::default();
    catalog.insert(ParsedSkillEffect {
        skill_id: 100,
        slots: vec![event_slot, static_slot],
    });
    let pool = TargetPool::from_fight(&Fight {
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                current_hp: Some(1),
                passive_skill: vec![100],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    });
    let entity = pool.entity(10).unwrap();

    assert_eq!(
        for_entity(entity, &catalog, EventKind::SkillAction),
        vec![SkillSubscriber {
            owner_uid: 10,
            skill_id: 100,
            slot_index: None,
            key: SubscriptionKey::at_phase(
                EventKind::SkillAction,
                DefinitionKey::new(208, "None"),
                Some(crate::engine::skill::action::SkillPhase::AfterDamage),
            ),
        }]
    );
    assert!(for_entity(entity, &catalog, EventKind::RoundEnd).is_empty());
}

#[test]
fn discovers_configured_late_round_start_passive() {
    crate::test_support::init_config();
    let catalog = SkillEffectCatalog::from_game_db(config::configs::get());
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                current_hp: Some(1),
                passive_skill: vec![31340141],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    assert_eq!(
        for_round_start_priority(&pool, &BattleManagers::seeded(&fight), &catalog, 1,),
        vec![SkillSubscriber {
            owner_uid: 10,
            skill_id: 31340141,
            slot_index: Some(1),
            key: SubscriptionKey::new(EventKind::RoundStart, DefinitionKey::new(103, "None"),),
        }]
    );
}

#[test]
fn reserve_entities_do_not_publish_lifecycle_events() {
    let mut slot = SkillEffectSlot::new(
        ParsedBehavior::new(20002, "AddExPoint", vec![1]),
        TargetRequest::self_only(),
    );
    slot.conditions = vec![ParsedCondition {
        opcode: 208,
        type_name: "None".to_owned(),
        kind: ParsedConditionKind::None(NoneMode::SkillAction),
        raw_args: Vec::new(),
    }];
    let mut catalog = SkillEffectCatalog::default();
    catalog.insert(ParsedSkillEffect {
        skill_id: 100,
        slots: vec![slot],
    });
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                current_hp: Some(1),
                passive_skill: vec![100],
                ..Default::default()
            }],
            sub_entitys: vec![FightEntityInfo {
                uid: Some(11),
                current_hp: Some(1),
                passive_skill: vec![100],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let managers = BattleManagers::seeded(&fight);

    assert_eq!(
        for_event(&pool, &managers, &catalog, EventKind::SkillAction).skills,
        vec![SkillSubscriber {
            owner_uid: 10,
            skill_id: 100,
            slot_index: None,
            key: SubscriptionKey::at_phase(
                EventKind::SkillAction,
                DefinitionKey::new(208, "None"),
                Some(crate::engine::skill::action::SkillPhase::AfterDamage),
            ),
        }]
    );
}

#[test]
fn setup_stages_do_not_discover_reserve_passives_before_promotion() {
    crate::test_support::init_config();
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                current_hp: Some(1),
                ..Default::default()
            }],
            sub_entitys: vec![FightEntityInfo {
                uid: Some(11),
                current_hp: Some(1),
                passive_skill: vec![2_240_002],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);

    let battle_start =
        for_compiled_setup_stage(&pool, &managers, &catalog, SetupStage::BattleStart, 0).unwrap();
    let enter_fight =
        for_compiled_setup_stage(&pool, &managers, &catalog, SetupStage::EnterFight, 0).unwrap();

    assert!(battle_start.is_empty());
    assert!(enter_fight.is_empty());
}

#[test]
fn setup_stages_discover_assist_boss_passives() {
    crate::test_support::init_config();
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                current_hp: Some(100),
                ..Default::default()
            }],
            assist_boss: Some(FightEntityInfo {
                uid: Some(-1),
                current_hp: Some(999_999),
                passive_skill: vec![1_249_102],
                ..Default::default()
            }),
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-2),
                current_hp: Some(100),
                passive_skill: vec![811_453],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);

    let subscribers =
        for_compiled_setup_stage(&pool, &managers, &catalog, SetupStage::EnterFight, 0).unwrap();

    assert!(subscribers.iter().any(|subscriber| {
        subscriber.owner_uid == -1
            && subscriber.skill_id == 1_249_102
            && subscriber.key == DefinitionKey::new(5, "EnterFight")
    }));
    let assist = subscribers
        .iter()
        .position(|subscriber| subscriber.owner_uid == -1)
        .unwrap();
    let defender = subscribers
        .iter()
        .position(|subscriber| subscriber.owner_uid == -2)
        .unwrap();
    assert!(assist < defender);
}

#[test]
fn skill_cast_discovers_assist_boss_attack_passives() {
    crate::test_support::init_config();
    let fight = Fight {
        attacker: Some(FightTeam {
            assist_boss: Some(FightEntityInfo {
                uid: Some(-1),
                current_hp: Some(999_999),
                passive_skill: vec![12_720_012],
                ..Default::default()
            }),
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
    let pool = TargetPool::from_fight(&fight);
    let managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);

    let subscribers = for_compiled_event(&pool, &managers, &catalog, EventKind::SkillCast).unwrap();

    assert!(subscribers.skills.iter().any(|subscriber| {
        subscriber.owner_uid == -1
            && subscriber.skill_id == 12_720_012
            && subscriber.key.definition == DefinitionKey::new(2081, "None")
    }));
}

#[test]
fn discovers_event_passives_linked_by_active_buffs() {
    crate::test_support::init_config();
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                current_hp: Some(100),
                buffs: vec![BuffInfo {
                    uid: Some(2),
                    buff_id: Some(31200124),
                    from_uid: Some(10),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let managers = BattleManagers::seeded(&fight);
    let mut slot = SkillEffectSlot::new(
        ParsedBehavior::new(1, "AddBuff", vec![31200142]),
        TargetRequest::self_only(),
    );
    slot.conditions = vec![ParsedCondition {
        opcode: 22211,
        type_name: "BeAttacked".to_owned(),
        kind: ParsedConditionKind::TargetAttacked,
        raw_args: Vec::new(),
    }];
    let mut catalog = SkillEffectCatalog::default();
    catalog.insert(ParsedSkillEffect {
        skill_id: 31200222,
        slots: vec![slot],
    });

    assert_eq!(
        for_event(&pool, &managers, &catalog, EventKind::TargetAttacked).skills,
        vec![SkillSubscriber {
            owner_uid: 10,
            skill_id: 31200222,
            slot_index: None,
            key: SubscriptionKey::new(
                EventKind::TargetAttacked,
                DefinitionKey::new(22211, "BeAttacked"),
            )
            .with_timing(crate::engine::event::subscription::ReactionTiming::AfterSharedHit),
        }]
    );
}

#[test]
fn combined_event_buff_discovery_matches_individual_events() {
    crate::test_support::init_config();
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: [10, 11]
                .into_iter()
                .map(|uid| FightEntityInfo {
                    uid: Some(uid),
                    team_type: Some(1),
                    current_hp: Some(1),
                    passive_skill: vec![31100531],
                    buffs: vec![BuffInfo {
                        uid: Some(uid + 100),
                        buff_id: Some(8112651),
                        from_uid: Some(uid),
                        count: Some(3),
                        layer: Some(3),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }),
        ..Default::default()
    };
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let pool = TargetPool::from_fight(&fight);
    let managers = BattleManagers::seeded(&fight);
    let events = [
        EventKind::SkillAction,
        EventKind::SkillCast,
        EventKind::RoundStart,
    ];
    let combined = for_compiled_events(&pool, &managers, &catalog, events).unwrap();
    let mut expected = Vec::new();
    for event in events {
        for buff_act in for_compiled_event(&pool, &managers, &catalog, event)
            .unwrap()
            .buff_acts
        {
            if !expected.contains(&buff_act) {
                expected.push(buff_act);
            }
        }
    }
    assert!(!expected.is_empty());
    assert_eq!(combined.buff_acts, expected);
    for owner in [10, 11, 99] {
        let all = managers
            .buff
            .active_features(&managers.hp)
            .into_iter()
            .filter(|feature| feature.owner_uid == owner)
            .collect::<Vec<_>>();
        assert_eq!(
            managers.buff.active_features_for_owner(&managers.hp, owner),
            all
        );
    }
}
