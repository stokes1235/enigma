use super::*;

#[test]
fn vila_legacy_song_slots_are_kept_when_their_source_exists() {
    init_config();
    let db = config::configs::get();
    let catalog = SkillEffectCatalog::from_roots(db, (30870131..=30870136).chain(30870331..=30870336), []);
    let mut inactive = 0;
    for id in 30870131..=30870136 {
        let ordinary = catalog.get(id).unwrap();
        let live = ordinary.slots.iter().filter(|s| s.behavior.spec.key.opcode == 60029).collect::<Vec<_>>();
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].behavior.slot, 3);
        let excluded = catalog.inactive_buff_conversions(id).collect::<Vec<_>>();
        assert_eq!(excluded.len(), 2);
        for old in excluded {
            inactive += 1;
            let source = old.arg(0).unwrap();
            assert!(db.skill_buff.get(source).is_none());
            assert!(db.skill_bufftype.get(source).is_none());
            assert!(matches!(old.slot, 4 | 5));
            let mut candidate = (*live[0]).clone();
            candidate.behavior = old.clone();
            let omit = super::super::build::inactive_vila_conversion;
            let has_buff = |id| db.skill_buff.get(id).is_some();
            let has_type = |id| db.skill_bufftype.get(id).is_some();
            assert!(omit(&candidate, &ordinary.slots, has_buff, has_type));
            // A legacy table may define either a concrete ID or a type.
            assert!(!super::super::build::inactive_vila_conversion(
                &candidate, &ordinary.slots, |id| id == source || has_buff(id), has_type,
            ));
            assert!(!super::super::build::inactive_vila_conversion(
                &candidate, &ordinary.slots, has_buff, |id| id == source || has_type(id),
            ));
            assert!(!omit(&candidate, &[], has_buff, has_type));
            candidate.behavior.effect_id = 30870331;
            assert!(!omit(&candidate, &ordinary.slots, has_buff, has_type));
        }
        let upgraded = catalog.get(id + 200).unwrap();
        assert_eq!(upgraded.slots.iter().filter(|s| s.behavior.spec.key.opcode == 60029).count(), 2);
        assert_eq!(catalog.inactive_buff_conversions(id + 200).count(), 0);
    }
    assert_eq!(inactive, 12);
}

#[test]
fn liang_third_facet_expires_the_correct_counter_for_each_portrait() {
    init_config();
    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), 31100501..=31100505, []);
    for index in 0..5 {
        let passive = catalog.get(31100501 + index).unwrap();
        let expiry = passive
            .slots
            .iter()
            .find(|slot| slot.behavior.slot == 3)
            .unwrap();
        let cleanup = 31100266 + index;
        assert_eq!(expiry.behavior.arg(0), Some(cleanup));
        let effect = catalog.get(cleanup).expect("cleanup skill reachable");
        assert!(effect.slots.iter().any(|slot| {
            slot.behavior.spec.key.opcode == 60010 && slot.behavior.arg(0) == Some(31100261 + index)
        }));
    }
}

#[test]
fn willow_ultimate_reaches_its_configured_channel_followup() {
    init_config();
    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [31040131], []);
    assert!(
        catalog.get(310401311).is_some(),
        "Willow's ultimate channel must include its followup skill"
    );
}

#[test]
fn configured_behaviors_keep_their_effect_and_slot_identity() {
    init_config();
    let catalog = SkillEffectCatalog::from_game_db(config::configs::get());
    let mut shell_rules = 0;

    for (&effect_id, effect) in &catalog.effects {
        for (index, slot) in effect.slots.iter().enumerate() {
            if slot.behavior.spec.kind
                != crate::engine::skill::behavior::classify::BehaviorKind::ShellUseSkill
            {
                continue;
            }
            shell_rules += 1;
            assert_eq!(slot.behavior.effect_id, effect_id);
            assert_eq!(slot.behavior.slot, index as u8 + 1);
        }
    }

    assert!(shell_rules > 0);
}

#[test]
fn fight_catalog_excludes_unrelated_heroes() {
    init_config();
    let fight = Fight {
        attacker: Some(sonettobuf::FightTeam {
            entitys: vec![sonettobuf::FightEntityInfo {
                passive_skill: vec![31270148],
                skill_group1: vec![31270111],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };

    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);

    assert!(catalog.get(31270148).is_some());
    assert!(catalog.get(31270111).is_some());
    assert!(catalog.get(31430141).is_none());
}

#[test]
fn interval_skills_are_identified_by_their_stop_behavior() {
    init_config();
    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [31450111, 31450121], []);

    assert!(catalog.is_interval(31450111));
    assert!(!catalog.is_interval(31450121));
}

#[test]
fn fight_catalog_includes_assist_boss_active_skills() {
    init_config();
    let fight = Fight {
        attacker: Some(sonettobuf::FightTeam {
            assist_boss_info: Some(sonettobuf::AssistBossInfo {
                skills: vec![sonettobuf::AssistBossSkillInfo {
                    skill_id: Some(116331205),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    };

    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);

    assert!(catalog.get(116331205).is_some());
}

#[test]
fn fight_catalog_compiles_enigmas_round_start_field_condition() {
    init_config();
    let fight = Fight {
        defender: Some(sonettobuf::FightTeam {
            entitys: vec![sonettobuf::FightEntityInfo {
                passive_skill: vec![31430149],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };

    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let effect = catalog.get(31430149).unwrap();

    assert!(catalog.issues(31430149).is_empty());
    assert!(effect.slots.iter().all(|slot| slot.compiled_route.is_ok()));
}

#[test]
fn dynamic_current_battle_roots_compile_enigmas_field_condition() {
    init_config();
    let mut catalog = SkillEffectCatalog::default();

    catalog.extend_roots_and_warn(config::configs::get(), [31430149], []);

    assert!(catalog.issues(31430149).is_empty());
    assert!(
        catalog
            .get(31430149)
            .unwrap()
            .slots
            .iter()
            .all(|slot| slot.compiled_route.is_ok())
    );
    assert!(catalog.get(31430149).is_some());
    assert!(catalog.get(31270148).is_none());
}

#[test]
fn layer_gated_urgency_buff_preloads_its_passive_skill() {
    init_config();
    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [], [116360001]);

    assert!(catalog.get(116362101).is_some());
}

#[test]
fn add_summoned_expands_configured_unique_skills() {
    init_config();
    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [307401612], []);

    assert!(catalog.get(307401612).is_some());
    assert!(catalog.get(307401711).is_some());
    assert!(catalog.get(307401721).is_some());
}

#[test]
fn eagle_exit_cleanup_compiles_its_exact_buff_family_dispel() {
    init_config();
    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [30060141], []);
    let effect = catalog.get(30060141).unwrap();

    assert!(catalog.issues(30060141).is_empty());
    let cleanup = effect
        .slots
        .iter()
        .filter(|slot| {
            slot.behavior.spec.key.opcode == 90002
                && slot.behavior.spec.key.type_name == "Disperse2"
        })
        .collect::<Vec<_>>();
    assert_eq!(cleanup.len(), 2);
    assert!(cleanup.iter().all(|slot| slot.compiled_route.is_ok()));
    assert!(cleanup.iter().all(|slot| slot.target.code == 202));
}

#[test]
fn exact_enemy_damage_routes_compile_without_runtime_gaps() {
    init_config();
    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [260341, 750331], [5112]);

    for skill_id in [260341, 750331] {
        let effect = catalog.get(skill_id).unwrap();
        assert!(catalog.issues(skill_id).is_empty());
        assert!(effect.slots.iter().all(|slot| slot.compiled_route.is_ok()));
        assert!(
            effect
                .slots
                .iter()
                .all(|slot| crate::engine::skill::behavior::has_destination(&slot.behavior))
        );
    }
}

#[test]
fn joe_missing_hp_rate_condition_compiles_as_an_active_modifier() {
    init_config();
    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [30940171], []);
    let effect = catalog.get(30940171).unwrap();

    assert!(catalog.issues(30940171).is_empty());
    assert!(effect.slots.iter().all(|slot| slot.compiled_route.is_ok()));
    assert_eq!(effect.slots[0].conditions[0].opcode, 623203);
    assert!(crate::engine::skill::behavior::has_destination(
        &effect.slots[0].behavior
    ));
}

#[test]
fn missing_hp_attack_and_defense_modifiers_compile_as_separate_exact_lanes() {
    init_config();
    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [342440140], []);
    let effect = catalog.get(342440140).unwrap();

    assert!(catalog.issues(342440140).is_empty());
    assert!(effect.slots.iter().all(|slot| slot.compiled_route.is_ok()));
    assert_eq!(effect.slots[0].conditions[0].opcode, 623204);
    assert_eq!(effect.slots[1].conditions[0].opcode, 623203);
    assert!(
        effect
            .slots
            .iter()
            .all(|slot| crate::engine::skill::behavior::has_destination(&slot.behavior))
    );
}

#[test]
fn anjo_negative_status_rate_condition_compiles_as_an_active_modifier() {
    init_config();
    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [31000441], []);
    let effect = catalog.get(31000441).unwrap();

    assert!(catalog.issues(31000441).is_empty());
    assert!(effect.slots.iter().all(|slot| slot.compiled_route.is_ok()));
    assert_eq!(effect.slots[1].conditions[0].opcode, 539203);
    assert!(crate::engine::skill::behavior::has_destination(
        &effect.slots[1].behavior
    ));
}

#[test]
fn kaalaa_baunaa_planet_removal_compiles_through_its_exact_behavior() {
    init_config();
    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [307001333], []);
    let effect = catalog.get(307001333).unwrap();

    assert!(catalog.issues(307001333).is_empty());
    assert!(effect.slots.iter().all(|slot| slot.compiled_route.is_ok()));
    assert_eq!(effect.slots[1].behavior.spec.key.opcode, 60252);
    assert_eq!(
        effect.slots[1].behavior.spec.kind,
        crate::engine::skill::behavior::classify::BehaviorKind::DisperseForce3
    );
    assert!(crate::engine::skill::behavior::has_destination(
        &effect.slots[1].behavior
    ));
}

#[test]
fn entering_entities_extend_the_scoped_catalog_from_their_own_roots() {
    init_config();
    let mut catalog = SkillEffectCatalog::default();
    let entrant = sonettobuf::FightEntityInfo {
        passive_skill: vec![2531, 2370],
        ..Default::default()
    };

    catalog.extend_entities_and_warn(config::configs::get(), [&entrant]);

    assert!(catalog.get(2531).is_some());
    assert!(catalog.get(2370).is_some());
    assert!(catalog.get(31270148).is_none());
}

#[test]
fn fight_catalog_follows_heat_scale_cast_skills() {
    init_config();

    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [], [31340021]);

    assert!(catalog.get(31345153).is_some());
}

#[test]
fn fight_catalog_follows_master_halo_linked_passives() {
    init_config();

    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [31260143], []);

    assert!(catalog.get(31260183).is_some());
}

#[test]
fn fight_catalog_follows_paper_circle_continuation_skill() {
    init_config();

    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [], [31050131]);

    assert!(catalog.get(31050151).is_some());
}

#[test]
fn fight_catalog_follows_count_continue_channel_skill() {
    init_config();

    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [], [31000133]);

    assert!(catalog.get(31000193).is_some());
}

#[test]
fn fight_catalog_follows_buff_act_linked_skill_aliases() {
    init_config();

    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [], [31260131]);

    assert!(catalog.get(31260171).is_some());
    assert_eq!(catalog.damage_rate(31260171), 1300);

    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [], [31200184]);
    assert!(catalog.get(31200192).is_some());
}

#[test]
fn fight_catalog_follows_shield_counter_skill() {
    init_config();

    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [], [30940181]);

    assert!(catalog.get(30940171).is_some());
}

#[test]
fn scoped_catalog_follows_configured_reinforced_skill_effects() {
    init_config();

    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [30860143], []);

    assert_eq!(catalog.reinforced_skill(30860143), Some(30861143));
    assert!(catalog.get(30861143).is_some());
    assert!(catalog.issues(30861143).is_empty());
}

#[test]
fn scoped_catalog_follows_buff_replacement_passive_links() {
    init_config();

    let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [], [116385669]);

    assert!(catalog.reachable_buffs.contains(&116385670));
    assert!(catalog.get(116385685).is_some());
}

#[test]
fn scoped_catalog_follows_buff_owned_charge_linked_skill() {
    init_config();
    for (buff_id, skill_id) in [
        (115370004, 30110131),
        (31460141, 31460181),
        (31460142, 31460182),
        (31460143, 31460183),
    ] {
        let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [], [buff_id]);
        assert!(catalog.reachable_buffs.contains(&buff_id));
        assert!(catalog.get(skill_id).is_some());
    }
}

#[test]
fn scoped_catalog_follows_configured_hero_upgrade_outcomes() {
    init_config();
    let fight = Fight {
        attacker: Some(sonettobuf::FightTeam {
            entitys: vec![sonettobuf::FightEntityInfo {
                passive_skill: vec![30860151],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };

    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);

    assert!(catalog.get(30861111).is_some());
    assert!(catalog.get(30861121).is_some());
    assert!(catalog.get(30861131).is_some());
    assert!(catalog.get(30861171).is_some());
    assert!(catalog.issues(30861171).is_empty());
    assert!(catalog.compiled_subscription_lanes(30861171).is_ok());
    assert!(catalog.reachable_buffs.contains(&30860173));
}
