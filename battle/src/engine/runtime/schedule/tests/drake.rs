use super::*;
use crate::engine::{
    damage::handler::crit_chance,
    entity::attr::AttrId,
    manager::{
        buff::BuffGrant,
        gauge::{GaugeCommand, GaugeOperation},
    },
    mechanic::lingering_glow,
    skill::action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
};
use sonettobuf::{BuffActInfo, HeroExAttribute};

fn combatant(uid: i64, model_id: i32, team: i32, position: i32) -> FightEntityInfo {
    FightEntityInfo {
        uid: Some(uid),
        model_id: Some(model_id),
        team_type: Some(team),
        position: Some(position),
        level: Some(180),
        current_hp: Some(1_000_000),
        attr: Some(HeroAttribute {
            hp: Some(1_000_000),
            attack: Some(1_000),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn cast(
    managers: &mut BattleManagers,
    pool: &TargetPool,
    catalog: &SkillEffectCatalog,
    random: &mut RoundDeterminism,
    source: i64,
    skill: i32,
) -> DrainResult {
    let mut invocation = SkillInvocation::from(SkillRequest {
        source_uid: source,
        skill_id: skill,
    });
    invocation.mode = SkillExecutionMode::Active;
    invocation.target = SkillTarget::Explicit(-1);
    drain::run_action(
        managers,
        pool,
        catalog,
        random,
        TargetContext::default(),
        [],
        invocation,
    )
    .unwrap()
}

#[test]
fn drake_ritual_cleanses_control_and_preserves_marsha_and_true_will_buffs() {
    init_config();
    for (chant, will, buff_skill) in [
        (31580131, 31580121, 31580121),
        (31580133, 31580121, 31580121),
        (31580135, 31580124, 31580124),
        (31580137, 31580124, 31580124),
        (31580139, 31580124, 31580124),
    ] {
        for round in [1, 15] {
            let mut drake = combatant(10, 3158, 1, 1);
            drake.skill_group2 = vec![buff_skill];
            drake.buffs = vec![BuffInfo {
                uid: Some(100),
                buff_id: Some(chant),
                from_uid: Some(10),
                act_info: vec![BuffActInfo {
                    act_id: Some(1171),
                    param: vec![100_000],
                    ..Default::default()
                }],
                ..Default::default()
            }];
            let mut marsha = combatant(11, 3127, 1, 2);
            marsha.ex_skill = Some(31270135);
            marsha.buffs = vec![BuffInfo {
                uid: Some(101),
                buff_id: Some(31270101),
                from_uid: Some(11),
                layer: Some(7),
                ..Default::default()
            }];
            let fight = Fight {
                version: Some(7),
                attacker: Some(FightTeam {
                    entitys: vec![drake, marsha, combatant(12, 3134, 1, 3)],
                    ..Default::default()
                }),
                defender: Some(FightTeam {
                    entitys: vec![combatant(-1, 1001, 2, 1)],
                    ..Default::default()
                }),
                ..Default::default()
            };
            let pool = TargetPool::from_fight(&fight);
            let mut catalog = SkillEffectCatalog::from_fight(config::get(), &fight);
            catalog.extend_roots(config::get(), [], [4061]);
            let mut managers = BattleManagers::seeded(&fight);
            let mut random = RoundDeterminism::with_seed(42);
            assert!(
                managers
                    .buff
                    .active_features(&managers.hp)
                    .iter()
                    .any(|feature| feature.act_id() == Some(1171)),
                "the completed chant must be active in the initial state"
            );
            cast(&mut managers, &pool, &catalog, &mut random, 11, 31270135);
            cast(&mut managers, &pool, &catalog, &mut random, 10, buff_skill);
            let retained = [31270308, 31270309, will].map(|id| {
                managers
                    .buff
                    .active_for(10)
                    .find(|buff| buff.buff_id == Some(id))
                    .unwrap_or_else(|| panic!("buff {id} must be granted before transition"))
                    .clone()
            });
            managers
                .execute_buff(BuffCommand::Grant(BuffGrant {
                    origin: CommandOrigin {
                        domain: RuleDomain::Behavior,
                        key: DefinitionKey::new(1, "AddBuff"),
                    },
                    source_uid: -1,
                    target_uid: 10,
                    buff_id: 4061,
                    amount: None,
                    occurrences: 1,
                    child_uid_reservations: 0,
                }))
                .unwrap();
            assert!(managers.buff.has_buff_id(10, 4061));
            assert!(
                managers.buff.has_buff_id(10, chant),
                "the chant must survive until the round starts"
            );

            drain::run_event(
                &mut managers,
                &pool,
                &catalog,
                &mut random,
                TargetContext {
                    current_round: round,
                    ..Default::default()
                },
                BattleEvent::RoundStart,
            )
            .unwrap();

            for before in &retained {
                let after = managers.buff.snapshot(10, before.uid.unwrap());
                assert_eq!(
                    after.as_ref(),
                    Some(before),
                    "round {round}, chant {chant}: entering Rebellious Act must preserve positive buffs"
                );
            }
            assert!(
                !managers.buff.has_buff_id(10, 4061),
                "the Control status must be cleansed"
            );
            assert!(!managers.buff.has_buff_id(10, chant));
            assert!(managers.buff.has_buff_id(10, chant + 1));

            cast(&mut managers, &pool, &catalog, &mut random, 10, buff_skill);
            cast(&mut managers, &pool, &catalog, &mut random, 11, 31270135);
            assert!(managers.buff.has_buff_id(10, 31270308));
            assert!(managers.buff.has_buff_id(10, 31270309));
            assert_eq!(
                managers
                    .buff
                    .snapshot(10, retained[2].uid.unwrap())
                    .unwrap()
                    .duration,
                Some(4),
                "reapplying True Will during Rebellious Act extends its existing duration"
            );
        }
    }
}

#[test]
fn drake_opening_chant_precedes_the_boosted_burn_conversion() {
    init_config();
    // 22 Burn gives 132 glow. Marsha's 14% bonus takes it across Drake's first notch.
    for (with_bonus, initial, expected_raw) in [
        (false, 0, 132_000),
        (true, 0, 150_480),
        (true, 150, 300_480),
    ] {
        let mut drake = combatant(10, 3158, 1, 1);
        drake.passive_skill = vec![31580145];
        drake.buffs = vec![
            BuffInfo {
                uid: Some(100),
                buff_id: Some(31580139),
                from_uid: Some(10),
                act_info: vec![BuffActInfo {
                    act_id: Some(1171),
                    param: vec![100_000],
                    ..Default::default()
                }],
                ..Default::default()
            },
            BuffInfo {
                uid: Some(101), buff_id: Some(4150001), from_uid: Some(10),
                layer: Some(22), ..Default::default()
            },
        ];
        let mut beryl = combatant(11, 3134, 1, 2);
        beryl.skill_group1 = vec![31340121];
        beryl.buffs = vec![BuffInfo {
            uid: Some(102), buff_id: Some(313400234), from_uid: Some(11),
            ..Default::default()
        }];
        let mut marsha = combatant(12, 3127, 1, 3);
        if with_bonus {
            marsha.buffs.push(BuffInfo {
                uid: Some(103), buff_id: Some(31270414), from_uid: Some(12),
                ..Default::default()
            });
        }
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam { entitys: vec![drake, beryl, marsha], ..Default::default() }),
            defender: Some(FightTeam { entitys: vec![combatant(-1, 1001, 2, 1)], ..Default::default() }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut catalog = SkillEffectCatalog::from_fight(config::get(), &fight);
        catalog.extend_roots(config::get(), [31580184, 313451514], [31580140]);
        let mut managers = BattleManagers::seeded(&fight);
        let key = lingering_glow::key(1);
        managers.execute_gauge(GaugeCommand::new(
            CommandOrigin { domain: RuleDomain::BuffAct, key: DefinitionKey::new(1052, "HeatScaleTag") },
            key,
            GaugeOperation::Enable { max: Some(750) },
        )).unwrap();
        if initial > 0 {
            managers.execute_gauge(GaugeCommand::new(
                CommandOrigin { domain: RuleDomain::BuffAct, key: DefinitionKey::new(1052, "HeatScaleTag") },
                key,
                GaugeOperation::ChangeValue { delta: initial },
            )).unwrap();
        }
        let mut rng = RoundDeterminism::with_seed(42);
        let (opening, _) = run_round_start_split(
            &mut managers, &pool, &catalog, &mut rng,
            TargetContext { current_round: 4, ..Default::default() }, 0,
        ).unwrap();
        assert!(managers.buff.has_buff_id(10, 31580140));
        assert!(!managers.buff.has_buff_id(10, 4150001));
        assert_eq!(managers.gauge.raw_value(key), Some(expected_raw));
        let hits = |result: &DrainResult| result.events.iter().filter_map(|event| match event {
            BattleEvent::Hit(hit) if hit.target_uid == -1 => Some(hit.skill_id),
            _ => None,
        }).collect::<Vec<_>>();
        let drake_hits = |result| hits(result).iter().filter(|&&id| id == 31580184).count();
        assert_eq!(drake_hits(&opening), usize::from(initial > 0));
        let first = cast(&mut managers, &pool, &catalog, &mut rng, 11, 31340121);
        assert_eq!(drake_hits(&first), usize::from(with_bonus));
        let second = cast(&mut managers, &pool, &catalog, &mut rng, 11, 31340121);
        assert_eq!(drake_hits(&second), 0, "spent thresholds cannot be reused");
    }
}

#[test]
fn drake_opening_checks_beryl_between_reserved_casts_on_the_wire() {
    fn collect(step: &sonettobuf::FightStep, order: &mut Vec<i32>) {
        if let Some(skill @ (31580184 | 313451514)) = step.act_id {
            order.push(skill);
        }
        for child in step.act_effect.iter().filter_map(|e| e.fight_step.as_ref()) {
            collect(child, order);
        }
    }

    init_config();
    // One blue crystal adds one Halo per chant hit against the single enemy:
    // 70 + 5 reaches the Vision threshold on hit one, 62 + 5 + 5 stops at 72.
    for (pending, expected) in [
        (70, vec![31580184, 313451514, 31580184]),
        (62, vec![31580184, 31580184]),
    ] {
        let buff = |uid, id, source| BuffInfo {
            uid: Some(uid), buff_id: Some(id), from_uid: Some(source), ..Default::default()
        };
        let mut drake = combatant(10, 3158, 1, 1);
        drake.buffs = vec![
            BuffInfo {
                act_info: vec![BuffActInfo {
                    act_id: Some(1171), param: vec![100_000], ..Default::default()
                }],
                ..buff(100, 31580139, 10)
            },
            buff(101, 31340028, 11),
        ];
        let mut beryl = combatant(11, 3134, 1, 2);
        beryl.buffs = vec![
            buff(102, 313400234, 11),
            buff(103, 31340003, 11),
            BuffInfo { layer: Some(1), ..buff(104, 31340002, 11) },
        ];
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam { entitys: vec![drake, beryl], ..Default::default() }),
            defender: Some(FightTeam { entitys: vec![combatant(-1, 1001, 2, 1)], ..Default::default() }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut catalog = SkillEffectCatalog::from_fight(config::get(), &fight);
        catalog.extend_roots(config::get(), [31580184, 313451514], [31580140, 31340022]);
        let mut managers = BattleManagers::seeded(&fight);
        assert!(managers.emanation.select(11, 100));
        let key = lingering_glow::key(1);
        let origin = CommandOrigin {
            domain: RuleDomain::BuffAct, key: DefinitionKey::new(1052, "HeatScaleTag"),
        };
        managers.execute_gauge(GaugeCommand::new(
            origin, key, GaugeOperation::Enable { max: Some(750) },
        )).unwrap();
        // 600 halves to 300, reserving exactly two 150-point releases.
        managers.execute_gauge(GaugeCommand::new(
            origin, key, GaugeOperation::ChangeValue { delta: 600 },
        ).with_progress_raw_delta(pending * 1000)).unwrap();
        let (opening, _) = run_round_start_split(
            &mut managers, &pool, &catalog, &mut RoundDeterminism::with_seed(42),
            TargetContext { current_round: 4, ..Default::default() }, 0,
        ).unwrap();
        let mut order = Vec::new();
        for step in crate::engine::packet::timeline::project_for_version(&opening.frames, 7).unwrap() {
            collect(&step, &mut order);
        }
        let remaining = managers.gauge.accumulated_raw_value(key, 102, 1050);
        assert_eq!(order, expected, "initial progress {pending}, remaining {remaining:?}");
        if pending == 62 {
            assert_eq!(remaining, Some(72_000));
        }
    }
}

#[test]
fn lingering_glow_snapshot_and_marsha_crit_rate_apply_to_both_destined_doom_attacks() {
    init_config();
    let mut beryl = combatant(10, 3134, 1, 1);
    beryl.attr.as_mut().unwrap().technic = Some(650);
    beryl.skill_group1 = vec![313451514, 313451524];
    beryl.buffs = [201, 31340003, 31340008]
        .into_iter()
        .enumerate()
        .map(|(i, id)| BuffInfo {
            uid: Some(100 + i as i64),
            buff_id: Some(id),
            from_uid: Some(10),
            ..Default::default()
        })
        .collect();
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![beryl],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: (1..=3).map(|i| combatant(-i, 1001, 2, i as i32)).collect(),
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut catalog = SkillEffectCatalog::from_fight(config::get(), &fight);
    catalog.extend_roots(config::get(), [], [31270309]);
    let origin = CommandOrigin {
        domain: RuleDomain::BuffAct,
        key: DefinitionKey::new(1052, "HeatScaleTag"),
    };
    for (points, bonus) in [
        (0, 0),
        (35, 17),
        (100, 50),
        (528, 264),
        (750, 375),
        (1000, 500),
        (1500, 500),
    ] {
        for marsha in [false, true] {
            let mut managers = BattleManagers::seeded(&fight);
            managers.attribute.override_ex(
                10,
                &HeroExAttribute {
                    cri: Some(420),
                    ..Default::default()
                },
            );
            assert_eq!(crit_chance(10, -1, &pool, &managers), 736);
            let key = lingering_glow::key(1);
            managers
                .execute_gauge(GaugeCommand::new(
                    origin,
                    key,
                    GaugeOperation::Enable { max: Some(1500) },
                ))
                .unwrap();
            if points > 0 {
                managers
                    .execute_gauge(GaugeCommand::new(
                        origin,
                        key,
                        GaugeOperation::ChangeValue { delta: points },
                    ))
                    .unwrap();
            }
            let ops =
                lingering_glow::round_start_attribute_rule_ops_for_team(&managers, &catalog, 1);
            drain::run(
                &mut managers,
                &pool,
                &catalog,
                &mut RoundDeterminism::with_seed(42),
                TargetContext::default(),
                ops,
            )
            .unwrap();
            assert_eq!(
                managers.persistent_attribute_delta(10, AttrId::CriticalRate),
                100 + bonus
            );
            assert_eq!(managers.gauge.get(key).unwrap().current, points / 2);
            if marsha {
                managers
                    .execute_buff(BuffCommand::Grant(BuffGrant {
                        origin: CommandOrigin {
                            domain: RuleDomain::Behavior,
                            key: DefinitionKey::new(1, "AddBuff"),
                        },
                        source_uid: 10,
                        target_uid: 10,
                        buff_id: 31270309,
                        amount: None,
                        occurrences: 1,
                        child_uid_reservations: 0,
                    }))
                    .unwrap();
            }
            let raw_chance = 736 + bonus + if marsha { 400 } else { 0 };
            let chance = raw_chance.min(1000);
            assert_eq!(crit_chance(10, -1, &pool, &managers), chance);
            managers.attribute.override_ex(
                -1,
                &HeroExAttribute {
                    recri: Some(200),
                    ..Default::default()
                },
            );
            assert_eq!(
                crit_chance(10, -1, &pool, &managers),
                (raw_chance - 200).clamp(0, 1000)
            );
            managers.attribute.override_ex(
                -1,
                &HeroExAttribute {
                    recri: Some(0),
                    ..Default::default()
                },
            );
            // Gauge gained during the round must not rewrite the current round's snapshot.
            managers
                .execute_gauge(GaugeCommand::new(
                    origin,
                    key,
                    GaugeOperation::ChangeValue { delta: 50 },
                ))
                .unwrap();
            assert_eq!(crit_chance(10, -1, &pool, &managers), chance);
            if chance < 1000 {
                continue;
            }
            for seed in 1..=20 {
                for skill in [313451514, 313451524] {
                    let result = cast(
                        &mut managers.clone(),
                        &pool,
                        &catalog,
                        &mut RoundDeterminism::with_seed(seed),
                        10,
                        skill,
                    );
                    let hits = result
                        .outcomes
                        .iter()
                        .flat_map(|outcome| match outcome {
                            RuleOutcome::Hp(hp) => vec![hp.as_ref()],
                            RuleOutcome::HpBatch(hps) => hps.iter().collect(),
                            _ => Vec::new(),
                        })
                        .filter_map(|hp| hp.changes.hp.and_then(|change| change.hurt))
                        .filter(|hurt| hurt.skill_id == skill)
                        .collect::<Vec<_>>();
                    assert_eq!(hits.len(), 3, "both follow-up variants hit every enemy");
                    assert!(
                        hits.iter().all(|hurt| hurt.is_crit),
                        "glow={points}, Marsha={marsha}, seed={seed}, skill={skill}: capped crit rate cannot miss"
                    );
                }
            }
        }
    }
}
