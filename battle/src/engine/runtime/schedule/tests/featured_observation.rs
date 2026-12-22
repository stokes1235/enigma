use super::*;
use crate::engine::manager::eureka::{EurekaChange, EurekaCommand};
use crate::engine::skill::action::{
    SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget,
};

fn entity(uid: i64, team: i32, position: i32) -> FightEntityInfo {
    FightEntityInfo {
        uid: Some(uid),
        team_type: Some(team),
        position: Some(position),
        current_hp: Some(100_000),
        attr: Some(HeroAttribute {
            hp: Some(100_000),
            attack: Some(1000),
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn featured_bond_tiers_have_complete_battle_rules() {
    init_config();
    let tables = config::get();
    let mut skills = Vec::new();
    for tier in tables
        .activity128_expand_bond
        .iter()
        .filter(|tier| tier.activity_id == 13919 && tier.group_id != 10021)
    {
        let rule_ids = if tier.group_id == 10010 {
            vec![120390100 + tier.id, 120391100 + tier.id]
        } else {
            vec![120390100 + tier.id]
        };
        for rule_id in rule_ids {
            let rule = tables
                .rule
                .get(rule_id)
                .expect("missing featured bond rule");
            assert!(matches!(rule.r#type, 1 | 6), "rule {rule_id}");
            skills.push(rule.effect.parse::<i32>().unwrap());
        }
    }
    assert_eq!(skills.len(), 89);
    let catalog = SkillEffectCatalog::from_roots(tables, skills.iter().copied(), []);
    for skill in skills {
        let effect = catalog.get(skill).expect("missing featured bond skill");
        assert!(!effect.slots.is_empty(), "empty skill {skill}");
        assert!(
            catalog.issues(skill).is_empty(),
            "{:?}",
            catalog.issues(skill)
        );
        for slot in &effect.slots {
            assert!(
                slot.compiled_subscriptions().is_ok(),
                "skill {skill}: {slot:?}"
            );
        }
    }
}

#[test]
fn featured_bloodtithe_charges_the_team_only_for_attacks() {
    init_config();
    for (skill_id, target_uid, expected_hp) in [
        (436325, 11, 100_000),
        (434025, 11, 100_000),
        (30020111, -1, 94_000),
    ] {
        let mut hero = entity(10, 1, 1);
        hero.passive_skill = vec![120390123];
        hero.skill_group1 = vec![skill_id];
        let mut ally = entity(11, 1, 2);
        ally.passive_skill = vec![120390123];
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![hero, ally],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![entity(-1, 2, 1)],
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::get(), &fight);
        let mut invocation: SkillInvocation = SkillRequest {
            source_uid: 10,
            skill_id,
        }
        .into();
        invocation.mode = SkillExecutionMode::Active;
        invocation.target = SkillTarget::Explicit(target_uid);
        drain::run_action(
            &mut managers,
            &pool,
            &catalog,
            &mut RoundDeterminism::with_seed(42),
            TargetContext::default(),
            [],
            invocation,
        )
        .unwrap();
        for uid in [10, 11] {
            assert_eq!(
                managers.hp.current(uid),
                expected_hp,
                "skill {skill_id} on {uid}"
            );
        }
    }
}

#[test]
fn featured_counter_bond_grants_one_team_stack_per_enemy_attack() {
    init_config();
    let passive = 120390151;
    let mut allies = vec![entity(10, 1, 1), entity(11, 1, 2), entity(12, 1, 3)];
    for ally in &mut allies {
        ally.passive_skill = vec![passive];
    }
    let mut opponent = entity(-1, 2, 1);
    opponent.skill_group1 = vec![30020111, 31414111];
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: allies,
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![opponent],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::get(), &fight);
    let mut managers = BattleManagers::seeded(&fight);
    for (skill_id, expected) in [(30020111, 1), (31414111, 2)] {
        let mut action: SkillInvocation = SkillRequest {
            source_uid: -1,
            skill_id,
        }
        .into();
        action.mode = SkillExecutionMode::Active;
        action.target = SkillTarget::Explicit(10);
        drain::run_action(
            &mut managers,
            &pool,
            &catalog,
            &mut RoundDeterminism::with_seed(42),
            TargetContext::default(),
            [],
            action,
        )
        .unwrap();
        for uid in [10, 11, 12] {
            assert_eq!(
                managers.buff.buff_id_amount(uid, passive),
                expected,
                "skill {skill_id} on {uid}"
            );
        }
        assert!(!managers.buff.has_buff_id(-1, passive));
    }
}

#[test]
fn mental_cage_counts_played_cards_without_counting_the_generated_attack() {
    init_config();
    let skill_id = 30020111;
    let mut caster = entity(10, 1, 1);
    caster.skill_group1 = vec![skill_id];
    let mut wearer = entity(11, 1, 2);
    wearer.passive_skill = vec![434515];
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![caster, wearer],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![entity(-1, 2, 1)],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::get(), &fight);
    for (cards, stacks) in [(4, 0), (5, 1), (8, 3)] {
        let mut managers = BattleManagers::seeded(&fight);
        managers
            .execute_card(CardCommand::Setup(CardSetup {
                hand: vec![
                    CardInfo {
                        uid: Some(10),
                        skill_id: Some(skill_id),
                        ..Default::default()
                    };
                    cards
                ],
                draw_pile: Vec::new(),
                deck_num: 0,
            }))
            .unwrap();
        let commands = (0..cards).map(|_| RoundCommand::PlayCard {
            card_index: 0,
            target_uid: Some(-1),
            chosen_skill_id: None,
            recorded_skill: None,
        });
        run_player_phase_with_extra_skill(
            &fight,
            &mut managers,
            &pool,
            &catalog,
            &mut RoundDeterminism::with_seed(42),
            TargetContext::default(),
            commands,
            Vec::new(),
            1,
            0,
            Some(SkillRequest {
                source_uid: 10,
                skill_id,
            }),
        )
        .unwrap();
        for uid in [10, 11] {
            assert_eq!(managers.buff.buff_id_amount(uid, 434515), stacks);
        }
    }
}

#[test]
fn featured_eureka_tier_four_grants_one_stack_to_each_ally_per_spend() {
    init_config();
    let mut allies = vec![entity(10, 1, 1), entity(11, 1, 2)];
    for ally in &mut allies {
        ally.passive_skill = vec![120390169];
        ally.power_infos = vec![PowerInfo {
            power_id: Some(1),
            num: Some(4),
            max: Some(5),
        }];
    }
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: allies,
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![entity(-1, 2, 1)],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::get(), &fight);
    let mut rng = RoundDeterminism::with_seed(42);
    for (uid, delta, expected) in [(10, -2, 1), (11, -1, 2), (10, -2, 3)] {
        drain::run(
            &mut managers,
            &pool,
            &catalog,
            &mut rng,
            TargetContext::default(),
            [RuleOp::Command(BattleCommand::Eureka(
                EurekaCommand::Change(EurekaChange {
                    origin: CARD_PLAY_ORIGIN,
                    source_uid: uid,
                    target_uid: uid,
                    power_id: 1,
                    delta,
                    effect_type: 0,
                }),
            ))],
        )
        .unwrap();
        for target in [10, 11] {
            assert_eq!(managers.buff.buff_id_amount(target, 120390169), expected);
        }
        assert_eq!(managers.buff.buff_id_amount(-1, 120390169), 0);
    }
}

#[test]
fn nautika_enhanced_followup_uses_115_percent_of_the_hp_based_hit() {
    init_config();
    let damage = |skill, statuses: &[i32]| {
        let mut hero = entity(10, 1, 1);
        hero.model_id = Some(3120);
        hero.skill_group1 = vec![skill];
        hero.buffs = statuses
            .iter()
            .enumerate()
            .map(|(index, id)| sonettobuf::BuffInfo {
                uid: Some(100 + index as i64),
                buff_id: Some(*id),
                from_uid: Some(10),
                count: Some(1),
                duration: Some(2),
                ..Default::default()
            })
            .collect();
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![hero],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![entity(-1, 2, 1)],
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::get(), &fight);
        let mut attack: SkillInvocation = SkillRequest {
            source_uid: 10,
            skill_id: skill,
        }
        .into();
        attack.mode = SkillExecutionMode::Active;
        attack.target = SkillTarget::Explicit(-1);
        drain::run_action(
            &mut managers,
            &pool,
            &catalog,
            &mut RoundDeterminism::with_seed(42),
            TargetContext::default(),
            [],
            attack,
        )
        .unwrap();
        100000 - managers.hp.current(-1)
    };
    let ordinary = damage(31200192, &[]);
    let enhanced = damage(31201192, &[]);
    let ratios = [
        vec![],
        vec![31200121],
        vec![31200161],
        vec![31200121, 31200161],
    ]
    .map(|status| {
        let normal = damage(31200181, &status);
        let enhanced = damage(31201181, &status);
        (normal, enhanced)
    });
    eprintln!(
        "Nautika ordinary/enhanced follow-up {ordinary}/{enhanced}, ultimate pairs {ratios:?}"
    );
    assert!(
        ratios
            .iter()
            .all(|&(base, enhanced)| base > 0 && enhanced > base)
    );
    let (base, boosted) = ratios[3];
    let (single_base, single_boosted) = ratios[2];
    assert!(
        i64::from(boosted) * i64::from(single_base) > i64::from(single_boosted) * i64::from(base),
        "{ratios:?}"
    );
    assert_eq!((ordinary, enhanced), (26_500, 30_250));
    assert_eq!(ratios[0], (30_000, 33_750));
    assert!(
        enhanced > ordinary,
        "enhanced {enhanced}, ordinary {ordinary}"
    );
}

#[test]
fn faith_uploaded_rotation_preserves_shield_between_enemy_attacks() {
    init_config();
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/faith_capture_628.json"
    )).unwrap();
    let mut fight: Fight = serde_json::from_value(fixture["fight"].clone()).unwrap();
    // Tuning readiness is not included in the uploaded team snapshots.
    let team = fight.attacker.as_mut().unwrap();
    team.power = Some(99);
    team.skill_infos = crate::engine::fight::team::Team::get_player_skills(team.cloth_id);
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
                .unwrap();
            continue;
        }
        let round = command["round"].as_i64().unwrap();
        runtime.managers.card.resync_hand(serde_json::from_value(
            command["handBefore"]["cards"].clone()
        ).unwrap());
        let reply = runtime.advance_round(serde_json::from_value(command["request"].clone()).unwrap())
            .unwrap();
        if round == 9 {
            fn collect<'a>(steps: &'a [sonettobuf::FightStep], hits: &mut Vec<&'a sonettobuf::FightHurtInfo>) {
                for step in steps {
                    for effect in &step.act_effect {
                        if effect.target_id == Some(20000085)
                            && let Some(hurt) = effect.hurt_info.as_ref()
                            && hurt.from_uid == Some(-2) {
                            hits.push(hurt);
                        }
                        if let Some(child) = effect.fight_step.as_ref() {
                            collect(std::slice::from_ref(child), hits);
                        }
                    }
                }
            }
            let mut hits = Vec::new();
            collect(&reply.fight_step, &mut hits);
            assert_eq!(hits.len(), 2, "one normal hit and one Chaos hit");
            let absorbed: i32 = hits.iter().map(|hit| {
                let map: serde_json::Value = serde_json::from_str(hit.absorb_hurt_param.as_deref().unwrap()).unwrap();
                map["reduceShieldBuffMap"].as_str().unwrap().split_once('#').unwrap().1
                    .parse::<i32>().unwrap()
            }).sum();
            assert_eq!(absorbed, 20_052, "both attacks consume exactly the pre-existing shield");
            assert_eq!(hits[0].reduce_hp, Some(0));
            assert_eq!(hits[1].reduce_hp, Some(-13_410));
            assert!(hits[1].damage.unwrap() > 13_410,
                "the post-shield damage is independently lethal; HP loss is clipped to remaining HP");
        }
        reports.push(serde_json::json!({"round": round, "reply": reply,
            "state": runtime.reconnect_state().0}));
        if let Some(path) = std::env::var_os("ENIGMA_FAITH_CAPTURE_REPORT") {
            std::fs::write(path, serde_json::to_vec_pretty(&reports).unwrap()).unwrap();
        }
        eprintln!("Faith captured round {round}: Heron hp={}, shield={}",
            runtime.managers.hp.current(20000085), runtime.managers.hp.shield(20000085));
    }
}

#[test]
fn faith_captured_shield_survives_successive_boss_attacks() {
    init_config();
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/faith_capture_628.json"
    )).unwrap();
    let fight: Fight = serde_json::from_value(fixture["round9Snapshot"].clone()).unwrap();
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let mut catalog = SkillEffectCatalog::from_fight(config::get(), &fight);
    catalog.extend_roots(config::get(), [118353030], []);
    let mut rng = RoundDeterminism::with_seed(42);
    for skill_id in [118353010, 118353030] {
        let mut cast: SkillInvocation = SkillRequest { source_uid: -2, skill_id }.into();
        cast.mode = SkillExecutionMode::Active;
        cast.target = SkillTarget::Explicit(20000087);
        let before = managers.hp.shield(20000085) + managers.hp.current(20000085);
        let result = drain::run_action(&mut managers, &pool, &catalog, &mut rng,
            TargetContext { current_round: 9, ..Default::default() }, [], cast).unwrap();
        let hits = result.events.iter().filter_map(|e| match e {
            BattleEvent::Hit(hit) if hit.target_uid == 20000085 => Some(hit), _ => None,
        }).collect::<Vec<_>>();
        eprintln!("Faith skill {skill_id}, Heron hp={}, shield={}, hits={hits:?}",
            managers.hp.current(20000085), managers.hp.shield(20000085));
        let applied: i32 = hits.iter().map(|hit| hit.amount + hit.shield_absorbed).sum();
        assert_eq!(before - managers.hp.shield(20000085) - managers.hp.current(20000085), applied);
    }
    assert!(managers.hp.current(20000085) > 0,
        "the captured shield must cover the first hit and part of Chaos and Turmoil");
}

#[test]
fn faith_boss_hits_charge_only_the_unshielded_hp_to_the_client() {
    init_config();
    for (skill, echoes, enhanced, raw_damage, shield) in [
        (118353010, 0, false, 2600, 2601),
        (118353010, 0, false, 2600, 2600),
        (118353010, 0, false, 2600, 2599),
        (118353020, 0, false, 1300, 1299),
        (118353030, 0, false, 3900, 3899),
        (118353030, 3, false, 3510, 3509),
        (118353030, 3, true, 6110, 6109),
    ] {
        let mut target = entity(10, 1, 1);
        target.shield_value = Some(shield);
        target.buffs.push(BuffInfo {
            uid: Some(32),
            from_uid: Some(10),
            buff_id: Some(31170027),
            duration: Some(2),
            ..Default::default()
        });
        let mut boss = entity(-1, 2, 1);
        boss.model_id = Some(120395201);
        boss.skill_group1 = vec![skill];
        if echoes > 0 {
            boss.buffs.push(BuffInfo {
                uid: Some(33),
                from_uid: Some(10),
                buff_id: Some(118353081),
                layer: Some(echoes),
                duration: Some(3),
                ..Default::default()
            });
        }
        if enhanced {
            boss.buffs.push(BuffInfo {
                uid: Some(34),
                from_uid: Some(-1),
                buff_id: Some(109320110),
                count: Some(1),
                ..Default::default()
            });
        }
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![target],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![boss],
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut managers = BattleManagers::seeded(&fight);
        let mut cast: SkillInvocation = SkillRequest {
            source_uid: -1,
            skill_id: skill,
        }
        .into();
        cast.mode = SkillExecutionMode::Active;
        cast.target = SkillTarget::Explicit(10);
        let result = drain::run_action(
            &mut managers,
            &TargetPool::from_fight(&fight),
            &SkillEffectCatalog::from_fight(config::get(), &fight),
            &mut RoundDeterminism::with_seed(42),
            TargetContext::default(),
            [],
            cast,
        )
        .unwrap();
        let absorbed = raw_damage.min(shield);
        let hp_loss = raw_damage - absorbed;
        assert_eq!(
            managers.hp.current(10),
            100_000 - hp_loss,
            "skill {skill}, shield {shield}"
        );
        assert_eq!(managers.hp.shield(10), shield - absorbed);
        let steps =
            crate::engine::packet::timeline::project_for_version(&result.frames, 7).unwrap();
        let hits: Vec<_> = steps
            .iter()
            .flat_map(|s| &s.act_effect)
            .filter(|e| e.target_id == Some(10))
            .filter_map(|e| e.hurt_info.as_ref())
            .collect();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].reduce_hp, Some(-hp_loss));
        let shield_changes: serde_json::Value =
            serde_json::from_str(hits[0].absorb_hurt_param.as_deref().unwrap()).unwrap();
        assert_eq!(
            shield_changes["reduceShieldBuffMap"],
            format!("32#{absorbed}")
        );
    }
}

#[test]
fn focus_three_six_stacks_trigger_one_punishment_and_reset_on_either_side() {
    init_config();
    for (source, initial, expected_stacks, punished) in [
        (10, 5, 5, false),
        (10, 6, 0, true),
        (-3, 3, 5, false),
        (-3, 4, 0, true),
    ] {
        let mut hero = entity(10, 1, 1);
        hero.model_id = Some(3003);
        hero.skill_group1 = vec![30030111];
        let mut boss = entity(-3, 2, 3);
        boss.model_id = Some(116390031);
        boss.skill_group1 = vec![116360111];
        boss.passive_skill = vec![116360152];
        boss.buffs.push(BuffInfo {
            uid: Some(1001),
            buff_id: Some(116360002),
            from_uid: boss.uid,
            layer: Some(initial),
            ..Default::default()
        });
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![hero, entity(11, 1, 2)],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![boss],
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut managers = BattleManagers::seeded(&fight);
        let mut cast: SkillInvocation = SkillRequest {
            source_uid: source,
            skill_id: if source == 10 { 30030111 } else { 116360111 },
        }
        .into();
        cast.target = SkillTarget::Explicit(if source == 10 { -3 } else { 10 });
        cast.mode = SkillExecutionMode::Active;
        drain::run_action(
            &mut managers,
            &TargetPool::from_fight(&fight),
            &SkillEffectCatalog::from_fight(config::get(), &fight),
            &mut RoundDeterminism::with_seed(42),
            TargetContext::default(),
            [],
            cast,
        )
        .unwrap();
        assert_eq!(
            managers.buff.buff_id_amount(-3, 116360002),
            expected_stacks,
            "source {source}, initial {initial}"
        );
        assert_eq!(
            managers.buff.buff_id_amount(-3, 90001),
            if punished { 3 } else { 0 }
        );
        for uid in [10, 11] {
            assert_eq!(
                managers.buff.buff_id_amount(uid, 116360001),
                i32::from(punished)
            );
        }
    }
}

#[test]
fn focus_three_urgency_reduces_healing_per_stack_on_its_owner() {
    init_config();
    for (layers, expected) in [(0, 1000), (1, 900), (3, 700), (6, 400)] {
        let mut target = entity(11, 1, 2);
        if layers > 0 {
            target.buffs.push(BuffInfo {
                uid: Some(1001),
                buff_id: Some(116360001),
                from_uid: Some(-3),
                layer: Some(layers),
                ..Default::default()
            });
        }
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![entity(10, 1, 1), target],
                ..Default::default()
            }),
            ..Default::default()
        };
        let managers = BattleManagers::seeded(&fight);
        let heal =
            |uid| crate::engine::damage::handler::modified_heal(1000, 10, uid, &managers, &[]);
        assert_eq!(heal(11), expected, "layers {layers}");
        assert_eq!(heal(10), 1000);
    }
}

#[test]
fn focus_three_protection_expires_before_the_fifth_player_turn() {
    init_config();
    let mut boss = entity(-3, 2, 3);
    boss.model_id = Some(116390031);
    boss.passive_skill = vec![116362110];
    let mut hero = entity(10, 1, 1);
    hero.model_id = Some(3120);
    hero.skill_group1 = vec![31200201];
    let fight = Fight {
        version: Some(7),
        cur_round: Some(1),
        max_round: Some(10),
        attacker: Some(FightTeam {
            entitys: vec![hero],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![boss],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut runtime = crate::engine::runtime::BattleRuntime::new(
        crate::catalog::BattleCatalog::new(config::get()),
        fight,
    )
    .unwrap();
    runtime
        .start_round_with_determinism(RoundDeterminism::with_seed(42))
        .unwrap();
    for turn in 1..=5 {
        let active = (116362001..=116362004)
            .filter(|buff| runtime.managers.buff.has_buff_id(-3, *buff))
            .count();
        assert_eq!(active, usize::from(turn <= 4), "turn {turn}");
        runtime.advance_round(Default::default()).unwrap();
    }
}

#[test]
fn focus_three_nautika_chant_and_attached_damage_reduce_afflatus_toughness() {
    init_config();
    let attack = |skill, career, protected| {
        let mut hero = entity(10, 1, 1);
        hero.model_id = Some(3120);
        hero.career = Some(career);
        hero.skill_group1 = vec![skill];
        let mut boss = entity(-3, 2, 3);
        boss.model_id = Some(116390031);
        boss.current_hp = Some(10_000_000);
        boss.attr.as_mut().unwrap().hp = boss.current_hp;
        boss.career = Some(8);
        boss.weak_careers = vec![6, 5];
        boss.toughness_point = Some(3);
        boss.toughness_value = Some(1_000_000);
        if protected {
            boss.buffs.push(BuffInfo {
                uid: Some(1001),
                from_uid: boss.uid,
                buff_id: Some(116362001),
                count: Some(1),
                duration: Some(1),
                ..Default::default()
            });
        }
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![hero],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![boss],
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::get(), &fight);
        let mut managers = BattleManagers::seeded(&fight);
        managers
            .nuo_di_ka
            .execute(crate::engine::mechanic::nuo_di_ka::NuoDiKaCommand::Set {
                owner_uid: 10,
                points: 3,
                bloodtithe_consumed: 6,
                max_points: 30,
            })
            .unwrap();
        let mut cast: SkillInvocation = SkillRequest {
            source_uid: 10,
            skill_id: skill,
        }
        .into();
        cast.target = SkillTarget::Explicit(-3);
        cast.mode = SkillExecutionMode::Active;
        drain::run_action(
            &mut managers,
            &pool,
            &catalog,
            &mut RoundDeterminism::with_seed(42),
            TargetContext::default(),
            [],
            cast,
        )
        .unwrap();
        (
            10_000_000 - managers.hp.current(-3),
            1_000_000 - managers.toughness.get(-3).unwrap().value,
        )
    };
    for skill in [31200173, 31201173, 31200192] {
        let (damage, depleted) = attack(skill, 5, false);
        assert!(damage > 0);
        assert_eq!(depleted, damage, "skill {skill}");
        let (protected_damage, protected_depletion) = attack(skill, 5, true);
        assert_eq!(protected_damage, protected_depletion);
        assert!(
            (protected_damage * 10 - damage * 7).abs() <= 50,
            "skill {skill}: {damage}, {protected_damage}"
        );
        let (neutral_damage, neutral_depletion) = attack(skill, 1, false);
        assert!((neutral_damage - neutral_depletion * 5).abs() < 10);
    }
}

#[test]
fn neuralgia_uses_all_three_impromptu_hits_even_when_one_target_has_one_hp() {
    init_config();
    let uid = crate::engine::manager::emitter::UID;
    let mut marked = entity(-1, 2, 1);
    marked.buffs.push(BuffInfo {
        uid: Some(2094),
        buff_id: Some(30530501),
        from_uid: Some(10),
        count: Some(3),
        duration: Some(1),
        ..Default::default()
    });
    let mut low = entity(-2, 2, 2);
    low.current_hp = Some(1);
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![entity(10, 1, 1)],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![marked, low, entity(-3, 2, 3)],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut runtime = crate::engine::runtime::BattleRuntime::new(
        crate::catalog::BattleCatalog::new(config::get()),
        fight,
    )
    .unwrap();
    let managers = &mut runtime.managers;
    managers.execute_emitter(crate::engine::manager::emitter::EmitterCommand {
        origin: CARD_PLAY_ORIGIN,
        operation: crate::engine::manager::emitter::EmitterOperation::Enable(
            managers.catalog().impromptu_definition().unwrap(),
        ),
    });
    let skill_id = 31411001;
    let catalog = SkillEffectCatalog::from_roots(config::get(), [skill_id], [30530501]);
    let mut attack: SkillInvocation = SkillRequest {
        source_uid: uid,
        skill_id,
    }
    .into();
    attack.target = SkillTarget::Explicit(-1);
    attack.rate_modifier = Some(crate::engine::skill::action::SkillRateModifier::fixed(
        0, 10001, 1000, true,
    ));
    let result = drain::run_action(
        managers,
        &pool,
        &catalog,
        &mut RoundDeterminism::with_seed(42),
        TargetContext {
            active_skill_source_uid: uid,
            active_skill_id: skill_id,
            active_skill_is_attack: true,
            emitter_attack_index: 1,
            emitter_attack_max: 1,
            extra_damage_target_count: 2,
            direct_skill_body: true,
            ..Default::default()
        },
        [],
        attack,
    )
    .unwrap();
    let hits: Vec<_> = result
        .events
        .iter()
        .filter_map(|event| match event {
            BattleEvent::Hit(hit) if hit.source_uid == uid => {
                Some((hit.target_uid, hit.resolved_damage, hit.amount))
            }
            _ => None,
        })
        .collect();
    assert_eq!(hits.len(), 3, "{hits:?}");
    let total: i32 = hits.iter().map(|hit| hit.1).sum();
    let applied: i32 = hits.iter().map(|hit| hit.2).sum();
    assert!(total > applied, "{hits:?}");
    let amounts: Vec<_> = result
        .outcomes
        .iter()
        .filter_map(|outcome| match outcome {
            RuleOutcome::EffectMarker(m)
                if m.effect_type
                    == sonettobuf::effect_type_enum::EffectType::Emitterextradamage as i32 =>
            {
                m.effect_num1
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        amounts,
        [crate::engine::damage::scale_permille(total, 300)],
        "{hits:?}"
    );
    assert_eq!(managers.buff.buff_id_amount(-1, 30530501), 2);

    let stats = runtime.attack_statistics();
    let emitter = stats
        .iter()
        .find(|row| row.hero_uid == Some(uid))
        .expect("the result must contain Impromptu as its own damage source");
    assert_eq!(emitter.harm, Some(i64::from(total)));
    assert_eq!(
        runtime.managers.hp.total_damage_dealt(uid),
        i64::from(applied)
    );
    assert_eq!(stats.len(), 2);
    assert_eq!(
        stats.iter().filter_map(|row| row.harm).sum::<i64>(),
        [-1, -2, -3]
            .into_iter()
            .map(|target| runtime.managers.hp.resolved_damage_taken(target))
            .sum::<i64>()
    );
}

#[test]
fn inspiration_bond_and_paper_heron_both_reach_the_live_emitter() {
    init_config();
    let tables = config::get();
    for (tier, bonus) in [(28, 160), (29, 240), (30, 400)] {
        let mut hero = entity(10, 1, 1);
        hero.model_id = Some(3141);
        hero.passive_skill = vec![31410141];
        hero.skill_group1 = vec![31410111];
        let mut built = crate::dungeon::BuiltFight::from_rouge_snapshot(
            Fight {
                episode_id: Some(13500426),
                battle_id: Some(120395201),
                cur_round: Some(1),
                version: Some(7),
                attacker: Some(FightTeam {
                    entitys: vec![hero],
                    ..Default::default()
                }),
                defender: Some(FightTeam {
                    entitys: vec![entity(-1, 2, 1)],
                    ..Default::default()
                }),
                ..Default::default()
            },
            0,
            Vec::new(),
            Vec::new(),
            None,
        );
        built
            .apply_attacker_rules(tables, &[120390100 + tier, 120391100 + tier])
            .unwrap();
        let battle =
            crate::Battle::start(crate::catalog::BattleCatalog::new(tables), built, 42).unwrap();
        let uid = crate::engine::manager::emitter::UID;
        let team = battle.reconnect_state().0.attacker.unwrap();
        let emitter = team.emitter.expect("Paper Heron enables the emitter");
        let ids: Vec<_> = emitter.buffs.iter().filter_map(|b| b.buff_id).collect();
        assert!(ids.contains(&31410404), "missing Plant: {ids:?}");
        assert!(
            ids.contains(&(120391100 + tier)),
            "missing Inspiration buff: {ids:?}"
        );
        assert_eq!(battle.entity_info(uid).unwrap(), emitter);
        let stats = battle.attack_statistics();
        let mut rows = stats.iter().filter(|row| row.hero_uid == Some(uid));
        assert_eq!(rows.next().unwrap().harm, Some(0));
        assert!(rows.next().is_none());
        let definition = tables.skill_buff.get(120391100 + tier).unwrap();
        assert_eq!(definition.features, format!("100#205#{bonus}"));
    }
}

fn joint_boss_runtime(model_id: i32, reconstruction: i32) -> crate::engine::runtime::BattleRuntime {
    init_config();
    let mut boss = entity(-1, 2, 1);
    boss.model_id = Some(model_id);
    boss.toughness_point = Some(10);
    boss.toughness_value = Some(100_000);
    boss.passive_skill = vec![reconstruction, 118350001];
    boss.current_hp = Some(200_000_000);
    boss.attr.as_mut().unwrap().hp = Some(200_000_000);

    let mut hero = entity(10, 1, 1);
    hero.model_id = Some(3003);
    hero.skill_group1 = vec![30030111];
    let fight = Fight {
        version: Some(7),
        cur_round: Some(1),
        max_round: Some(15),
        attacker: Some(FightTeam {
            entitys: vec![hero],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![boss, entity(-2, 2, 2), entity(-3, 2, 3)],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut runtime = crate::engine::runtime::BattleRuntime::new(
        crate::catalog::BattleCatalog::new(config::get()),
        fight,
    )
    .unwrap();
    runtime
        .start_round_with_determinism(RoundDeterminism::with_seed(42))
        .unwrap();
    runtime
}

fn break_joint_boss(runtime: &mut crate::engine::runtime::BattleRuntime) {
    assert!(
        runtime
            .managers
            .toughness
            .reduce(-1, 1_000_000, true)
            .unwrap()
            .broke
    );
}

fn broken_timer(runtime: &crate::engine::runtime::BattleRuntime) -> Option<i32> {
    runtime
        .managers
        .buff
        .active_for(-1)
        .find(|buff| buff.buff_id == Some(118350001))?
        .act_info
        .iter()
        .find(|info| info.act_id == Some(1102))?
        .param
        .first()
        .copied()
}

#[test]
fn joint_reconstruction_skips_same_round_breaks_and_uses_the_real_round_threshold() {
    for (model_id, skill_id) in [
        (120395101, 103360263),
        (118353111, 118353140),
        (120395201, 118353140),
        (120395301, 103360263),
    ] {
        let mut runtime = joint_boss_runtime(model_id, skill_id);
        let mut layers = 0;
        for round in 1..=12 {
            let breaks = [2, 6, 9].contains(&round);
            if breaks {
                break_joint_boss(&mut runtime);
            } else {
                layers += 1;
            }

            runtime.advance_round(Default::default()).unwrap();
            assert_eq!(runtime.managers.toughness.is_broken(-1), breaks);
            if breaks {
                assert_eq!(broken_timer(&runtime), Some(1));
            }
            for uid in [-1, -2, -3] {
                assert_eq!(
                    runtime.managers.buff.buff_id_amount(uid, 109320111),
                    layers,
                    "boss {model_id}, round {round}, uid {uid}"
                );
                let power = if uid == -1 {
                    (round - 10).max(0) * 2
                } else {
                    0
                };
                assert_eq!(
                    runtime.managers.buff.buff_id_amount(uid, 109320116),
                    power,
                    "boss {model_id}, round {round}, uid {uid}"
                );
            }
        }
        assert_eq!(runtime.managers.buff.buff_id_amount(-1, 109320111), 9);
        assert_eq!(runtime.managers.buff.buff_id_amount(-1, 109320116), 4);
    }
}

#[test]
fn scarlet_recovers_before_reconstruction_after_a_late_break() {
    let mut runtime = joint_boss_runtime(120395101, 103360263);
    for _ in 1..=5 {
        runtime.advance_round(Default::default()).unwrap();
    }
    // The Scarlet capture broke the bar in the fifth round's final
    // settlement, after its defender-start Reconstruction check.
    runtime.managers.toughness.begin_round(5);
    break_joint_boss(&mut runtime);
    runtime.advance_round(Default::default()).unwrap();

    assert!(!runtime.managers.toughness.is_broken(-1));
    assert_eq!(broken_timer(&runtime), Some(0));
    for uid in [-1, -2, -3] {
        assert_eq!(runtime.managers.buff.buff_id_amount(uid, 109320111), 6);
    }
}

#[test]
fn faith_extra_player_round_does_not_end_the_current_resilience_break() {
    let mut runtime = joint_boss_runtime(120395201, 118353140);
    break_joint_boss(&mut runtime);
    runtime.round_state.grant_extra_round(SkillRequest {
        source_uid: 10,
        skill_id: 30030111,
    });
    runtime.advance_round(Default::default()).unwrap();

    assert_eq!(runtime.round_state.cur_round, 1);
    assert!(runtime.managers.toughness.is_broken(-1));
    assert_eq!(runtime.managers.buff.buff_id_amount(-1, 109320111), 0);
    runtime.advance_round(Default::default()).unwrap();
    assert!(runtime.managers.toughness.is_broken(-1));
    assert_eq!(runtime.managers.buff.buff_id_amount(-1, 109320111), 0);

    runtime.advance_round(Default::default()).unwrap();
    assert!(!runtime.managers.toughness.is_broken(-1));
    assert_eq!(runtime.managers.buff.buff_id_amount(-1, 109320111), 1);
}

#[test]
fn mane_reconstruction_does_not_gain_layers_during_an_extra_player_round() {
    let mut runtime = joint_boss_runtime(109400001, 109320109);
    runtime.advance_round(Default::default()).unwrap();
    assert_eq!(runtime.current_round(), 2);
    assert_eq!(runtime.managers.buff.buff_id_amount(-1, 109320111), 1);

    runtime.round_state.grant_extra_round(SkillRequest {
        source_uid: 10,
        skill_id: 30030111,
    });
    runtime.advance_round(Default::default()).unwrap();
    assert_eq!(runtime.current_round(), 2);
    for uid in [-1, -2, -3] {
        assert_eq!(
            runtime.managers.buff.buff_id_amount(uid, 109320111),
            1,
            "an extra player round must not start another enemy turn, uid {uid}"
        );
    }

    runtime.advance_round(Default::default()).unwrap();
    assert_eq!(runtime.current_round(), 3);
    assert_eq!(runtime.managers.buff.buff_id_amount(-1, 109320111), 2);

    runtime.managers.buff.add(
        &runtime.managers.hp,
        -1,
        crate::engine::fight::rules::ATTACKER_SIDE_UID,
        109320002,
        1,
    ).unwrap();
    runtime.advance_round(Default::default()).unwrap();
    assert_eq!(runtime.current_round(), 4);
    assert_eq!(runtime.managers.buff.buff_id_amount(-1, 109320111), 2,
        "a Witness Round must not add Reconstruction");
    runtime.advance_round(Default::default()).unwrap();
    assert_eq!(runtime.managers.buff.buff_id_amount(-1, 109320111), 3);

    while runtime.current_round() < 11 {
        runtime.advance_round(Default::default()).unwrap();
    }
    assert_eq!(runtime.managers.buff.buff_id_amount(-1, 109320111), 9);
    assert_eq!(runtime.managers.buff.buff_id_amount(-1, 109320116), 0);
    runtime.round_state.grant_extra_round(SkillRequest {
        source_uid: 10,
        skill_id: 30030111,
    });
    runtime.advance_round(Default::default()).unwrap();
    assert_eq!(runtime.current_round(), 11);
    assert_eq!(runtime.managers.buff.buff_id_amount(-1, 109320111), 9);
    assert_eq!(runtime.managers.buff.buff_id_amount(-1, 109320116), 0);
    runtime.advance_round(Default::default()).unwrap();
    assert_eq!(runtime.managers.buff.buff_id_amount(-1, 109320111), 10);
    assert_eq!(runtime.managers.buff.buff_id_amount(-1, 109320116), 2);
}
