use super::*;
use sonettobuf::{AutoRoundRequest, FightQteInfo, HeroAttribute, UseQteSkillRequest};

fn lilya_observation_runtime() -> BattleRuntime {
    lilya_observation_runtime_with_seed(3670653820458432632)
}

fn lilya_observation_runtime_with_seed(seed: u64) -> BattleRuntime {
    let catalog = crate::catalog::BattleCatalog::new(crate::test_support::game_data());
    let group = sonettobuf::FightGroup {
        cloth_id: Some(6),
        trial_hero_list: (1..=4)
            .map(|index| sonettobuf::TrialHero {
                trial_id: Some(114400000 + index),
                pos: Some(index),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let built = crate::dungeon::build_fight(
        catalog,
        &crate::dungeon::BattleRoster::default(),
        4081001,
        114400001,
        &group,
        crate::dungeon::FightOptions::default(),
        None,
    )
    .unwrap();
    let mut runtime = BattleRuntime::new_with_attributes(
        catalog,
        built.fight,
        built.ex_attributes,
        built.sp_attributes,
    )
    .unwrap();
    runtime.extend_battle_rule_skills(built.battle_rule_skills);
    runtime
        .start_round_with_determinism(RoundDeterminism::with_seed(seed))
        .unwrap();
    runtime
}

fn observation_action(
    runtime: &mut BattleRuntime,
    source: i64,
    skill: i32,
) -> super::super::drain::DrainResult {
    use crate::engine::skill::{
        action::{SkillInvocation, SkillRequest, SkillTarget},
        target::{TargetContext, TargetPool},
    };
    let mut action = SkillInvocation::from(SkillRequest {
        source_uid: source,
        skill_id: skill,
    });
    action.mode = crate::engine::skill::action::SkillExecutionMode::Active;
    action.card_index = 1;
    let target = runtime.fight.defender.as_ref().unwrap().entitys[0]
        .uid
        .unwrap();
    action.target = SkillTarget::Explicit(target);
    let pool = TargetPool::from_fight_with_catalog(runtime.catalog_data.unwrap(), &runtime.fight)
        .runtime_view(&runtime.managers);
    super::super::drain::run_action(
        &mut runtime.managers,
        &pool,
        &runtime.catalog,
        &mut runtime.determinism,
        TargetContext {
            battle_id: 114400001,
            current_round: runtime.round_state.cur_round,
            runtime_target_uid: target,
            ..Default::default()
        },
        [],
        action,
    )
    .unwrap()
}

fn grant_observation_buff(runtime: &mut BattleRuntime, owner: i64, buff_id: i32) {
    use crate::engine::{
        manager::buff::{BuffCommand, BuffGrant},
        skill::rule::{CommandOrigin, DefinitionKey, RuleDomain},
    };
    runtime
        .managers
        .execute_buff(BuffCommand::Grant(BuffGrant {
            origin: CommandOrigin {
                domain: RuleDomain::Behavior,
                key: DefinitionKey::new(1, "AddBuff"),
            },
            source_uid: owner,
            target_uid: owner,
            buff_id,
            amount: Some(1),
            occurrences: 1,
            child_uid_reservations: 0,
        }))
        .unwrap();
}

fn version4_owned_pair(rank: i32, portrait: i32, reverie: i32) -> BattleRuntime {
    use crate::dungeon::{BattleFighter, BattleRoster, FightOptions, HeroBuildInput};
    let catalog = BattleCatalog::new(crate::test_support::game_data());
    let db = catalog.game_data();
    let roster = BattleRoster {
        user_id: 1,
        fighters: [(10, 3155), (20, 3066)]
            .into_iter()
            .map(|(uid, hero)| BattleFighter {
                hero: HeroBuildInput {
                    uid,
                    user_id: 1,
                    hero_id: hero,
                    skin: db.character.get(hero).unwrap().skin_id,
                    rank,
                    level: db.character_rank_level_limit(hero, rank).unwrap(),
                    ex_skill_level: portrait,
                    destiny_stone: if hero == 3066 && reverie > 0 {
                        306601
                    } else {
                        0
                    },
                    destiny_rank: if hero == 3066 { reverie } else { 0 },
                    ..Default::default()
                },
                equips: vec![],
            })
            .collect(),
        ..Default::default()
    };
    let built = crate::dungeon::build_fight(
        catalog,
        &roster,
        4081001,
        114400001,
        &sonettobuf::FightGroup {
            hero_list: vec![10, 20],
            ..Default::default()
        },
        FightOptions::default(),
        None,
    )
    .unwrap();
    let mut runtime = BattleRuntime::new_with_attributes(
        catalog,
        built.fight,
        built.ex_attributes,
        built.sp_attributes,
    )
    .unwrap();
    runtime.extend_battle_rule_skills(built.battle_rule_skills);
    runtime
        .start_round_with_determinism(RoundDeterminism::with_seed(43))
        .unwrap();
    runtime
}

#[test]
fn version4_insight_and_portrait_matrix_applies_only_unlocked_lilya_traits() {
    use crate::engine::entity::attr::AttrId;
    for rank in 1..=4 {
        for portrait in 0..=5 {
            let mut runtime = version4_owned_pair(rank, portrait, 0);
            let label = format!("insight {} portrait {portrait}", rank - 1);
            let lilya = &runtime.fight.attacker.as_ref().unwrap().entitys[0];
            let dive =
                [31550111, 31550111, 31552111, 31552111, 31554111, 31554111][portrait as usize];
            let ultimate =
                [31550131, 31550131, 31550131, 31553131, 31554131, 31555131][portrait as usize];
            let group = [315500, 315501, 315501, 315501, 315504, 315505][portrait as usize];
            assert_eq!(lilya.skill_group1[0], dive, "{label}");
            assert_eq!(lilya.ex_skill, Some(ultimate), "{label}");
            assert_eq!(lilya.qte_skill_group, Some(group), "{label}");
            assert_eq!(
                runtime.managers.qte.info(1).unwrap().r#type.len(),
                if portrait == 0 { 4 } else { 6 },
                "{label}"
            );
            assert_eq!(
                runtime.managers.buff.has_buff_id(10, 205),
                rank >= 3,
                "{label}"
            );
            assert_eq!(
                runtime.managers.buff.has_buff_id(10, 31550009),
                rank == 4,
                "{label}"
            );
            assert_eq!(
                runtime.managers.buff.has_buff_id(20, 203),
                rank >= 3,
                "37 {label}"
            );
            assert_eq!(
                runtime.managers.buff.has_buff_id(20, 306601611),
                rank == 4,
                "37 {label}"
            );
            assert_eq!(
                runtime
                    .managers
                    .buff
                    .has_buff_id(20, if portrait == 0 { 306601612 } else { 306601613 }),
                rank == 4,
                "37 {label}"
            );
            assert_eq!(
                runtime.managers.buff.attribute_delta(10, AttrId::DmgBonus),
                if rank >= 3 { 80 } else { 0 },
                "{label}"
            );
            assert_eq!(
                runtime
                    .managers
                    .buff
                    .attribute_delta(20, AttrId::CriticalDmg),
                if rank >= 3 { 150 } else { 0 },
                "37 {label}"
            );
            assert_eq!(
                runtime
                    .managers
                    .buff
                    .attribute_delta(20, AttrId::CriticalRate),
                if rank == 4 {
                    if portrait == 0 { 200 } else { 400 }
                } else {
                    0
                },
                "37 {label}"
            );
            observation_action(&mut runtime, 10, dive + 10);
            let pressure = if rank == 4 {
                if portrait >= 2 { 5 } else { 3 }
            } else {
                0
            };
            assert_eq!(
                runtime.managers.buff.buff_id_or_type_amount(10, 31550003),
                pressure,
                "{label}"
            );
            assert_eq!(
                runtime.managers.buff.buff_id_or_type_amount(10, 31550004),
                if rank == 4 { 6 } else { 0 },
                "{label}"
            );
            assert!(!runtime.managers.buff.has_buff_id(10, 31550009), "{label}");
            observation_action(&mut runtime, 10, dive + 10);
            assert_eq!(
                runtime.managers.buff.buff_id_or_type_amount(10, 31550003),
                pressure,
                "{label}"
            );
            assert_eq!(
                runtime.managers.buff.buff_id_or_type_amount(10, 31550004),
                if rank == 4 { 7 } else { 1 },
                "{label}"
            );
        }
    }
}

#[test]
fn version4_lilya_all_portraits_fill_once_and_repeat_preparation_each_full_speed_round() {
    use crate::engine::entity::attr::AttrId;
    use crate::engine::manager::card::{CardCommand, CardSetup};
    for portrait in 0..=5 {
        let mut runtime = version4_owned_pair(4, portrait, 0);
        let dive = runtime.fight.attacker.as_ref().unwrap().entitys[0].skill_group1[0];
        let ultimate = runtime.fight.attacker.as_ref().unwrap().entitys[0]
            .ex_skill
            .unwrap();
        observation_action(&mut runtime, 10, dive + 10);
        let first_pressure = if portrait >= 2 { 5 } else { 3 };
        observation_action(&mut runtime, 10, dive);
        let pressure_after_dive = first_pressure + if portrait >= 2 { 2 } else { 1 };
        assert_eq!(
            runtime.managers.buff.buff_id_or_type_amount(10, 31550003),
            pressure_after_dive,
            "portrait {portrait}"
        );
        observation_action(&mut runtime, 10, dive);
        assert_eq!(
            runtime.managers.buff.buff_id_or_type_amount(10, 31550003),
            pressure_after_dive,
            "portrait {portrait}"
        );
        let pressure_buff = if portrait >= 4 { 31554003 } else { 31550003 };
        while runtime.managers.buff.buff_id_or_type_amount(10, 31550003) < 10 {
            grant_observation_buff(&mut runtime, 10, pressure_buff);
        }
        let moxie = runtime.managers.ex_point.get(10);
        runtime
            .build_begin_round_from_schedule(&BeginRoundRequest::default())
            .unwrap();
        let speed = if portrait >= 4 { 31554002 } else { 31550002 };
        assert!(
            runtime.managers.buff.has_buff_id(10, speed),
            "portrait {portrait}"
        );
        assert_eq!(
            runtime
                .managers
                .buff
                .attribute_delta(10, AttrId::IncantationMight),
            if portrait >= 4 { 3000 } else { 1800 },
            "portrait {portrait}"
        );
        assert_eq!(
            runtime.managers.ex_point.get(10),
            (moxie + 2).min(5),
            "portrait {portrait}"
        );
        assert!(
            runtime
                .managers
                .card
                .hand()
                .iter()
                .any(|c| c.uid == Some(10)
                    && c.skill_id == Some(dive + 2)
                    && c.temp_card == Some(true)),
            "portrait {portrait}"
        );
        let before = runtime.managers.qte.info(1).unwrap().r#type.len();
        observation_action(&mut runtime, 10, ultimate);
        assert_eq!(
            runtime.managers.qte.info(1).unwrap().r#type.len(),
            before + if portrait == 5 { 5 } else { 4 },
            "portrait {portrait}"
        );
        observation_action(&mut runtime, 10, ultimate);
        assert_eq!(
            runtime.managers.qte.info(1).unwrap().r#type.len(),
            before + if portrait == 5 { 5 } else { 4 },
            "portrait {portrait}"
        );
        for expected_speed in [true, false] {
            runtime
                .managers
                .execute_card(CardCommand::Setup(CardSetup {
                    hand: vec![],
                    draw_pile: vec![],
                    deck_num: 0,
                }))
                .unwrap();
            runtime
                .build_begin_round_from_schedule(&BeginRoundRequest::default())
                .unwrap();
            assert_eq!(
                runtime.managers.buff.has_buff_id(10, speed),
                expected_speed,
                "portrait {portrait}"
            );
            assert_eq!(
                runtime
                    .managers
                    .card
                    .hand()
                    .iter()
                    .any(|c| c.uid == Some(10)
                        && c.skill_id == Some(dive + 2)
                        && c.temp_card == Some(true)),
                expected_speed,
                "portrait {portrait}"
            );
        }
        assert_eq!(
            runtime.managers.buff.buff_id_or_type_amount(10, 31550003),
            0,
            "portrait {portrait}"
        );
        assert!(
            !runtime.managers.buff.has_buff_id(10, 31550005),
            "portrait {portrait}"
        );
        assert!(
            !runtime.managers.buff.has_buff_id(10, 31550006),
            "portrait {portrait}"
        );
    }
}

#[test]
fn version4_37_reverie_and_portrait_matrix_counts_actions_and_limits_point_refills() {
    use crate::engine::event::payload::BattleEvent;
    for reverie in 0..=4 {
        for portrait in 0..=5 {
            let mut runtime = version4_owned_pair(4, portrait, reverie);
            let initial = runtime.managers.qte.info(1).unwrap().r#type.len();
            assert_eq!(
                initial,
                if portrait == 0 { 4 } else { 6 } + if reverie > 0 { 2 } else { 0 }
            );
            assert_eq!(
                runtime.managers.eureka.get(20, 1).max,
                if reverie == 4 { 10 } else { 5 }
            );
            assert_eq!(
                runtime.managers.ex_point.get(20),
                if reverie == 4 {
                    if portrait == 0 { 3 } else { 5 }
                } else {
                    0
                }
            );
            let own = runtime.fight.attacker.as_ref().unwrap().entitys[1].skill_group1[0];
            let ally = runtime.fight.attacker.as_ref().unwrap().entitys[0].skill_group1[0];
            observation_action(&mut runtime, 10, ally);
            assert_eq!(
                runtime.managers.eureka.get(20, 1).current,
                if reverie >= 2 { 1 } else { 0 }
            );
            let follow = match (reverie, portrait) {
                (0, 0..=1) => 30660181,
                (0, 2..=3) => 30660182,
                (0, _) => 30660183,
                (1..=2, 0..=1) => 306601811,
                (1..=2, 2..=3) => 306601821,
                (1..=2, _) => 306601831,
                (_, 0..=1) => 306601841,
                (_, 2..=3) => 306601851,
                _ => 306601861,
            };
            let mut casts = 0;
            for _ in 0..10 {
                let result = observation_action(&mut runtime, 20, own);
                casts+=result.events.iter().filter(|e|matches!(e,BattleEvent::AllyAction(a)if a.source_uid==20&&a.skill_id==follow)).count();
            }
            assert_eq!(casts, 2, "reverie {reverie} portrait {portrait}");
            assert_eq!(
                runtime.managers.eureka.get(20, 1).current,
                if reverie >= 2 { 1 } else { 0 }
            );
            assert_eq!(
                runtime.managers.qte.info(1).unwrap().r#type.len(),
                initial + if reverie > 0 { 1 } else { 0 },
                "reverie {reverie} portrait {portrait}"
            );
        }
    }
}

#[test]
fn version4_37_final_reverie_portraits_apply_ultimate_resources_and_qte_upgrades() {
    for portrait in 0..=5 {
        let mut runtime = version4_owned_pair(4, portrait, 4);
        let hero = &runtime.fight.attacker.as_ref().unwrap().entitys[1];
        let ultimate = [
            306601311, 306611321, 306611321, 306631321, 306641321, 306651321,
        ][portrait as usize];
        let group = [306600, 306600, 306602, 306602, 306602, 306605][portrait as usize];
        assert_eq!(hero.ex_skill, Some(ultimate));
        assert_eq!(hero.qte_skill_group, Some(group));
        assert!(
            runtime
                .managers
                .buff
                .has_buff_id(20, if portrait == 0 { 306600051 } else { 306600061 })
        );
        let result = observation_action(&mut runtime, 20, ultimate);
        // The ultimate grants its configured Eureka, then the action itself grants one.
        let gained = if portrait < 3 {
            3
        } else if portrait < 5 {
            4
        } else {
            5
        };
        assert_eq!(
            runtime.managers.eureka.get(20, 1).current,
            gained % 5,
            "portrait {portrait}"
        );
        assert!(
            runtime
                .managers
                .buff
                .has_buff_id(20, if portrait == 0 { 306600021 } else { 306601021 })
        );
        assert!(runtime.managers.buff.has_buff_id(
            10,
            if portrait == 0 {
                306600011
            } else if portrait < 3 {
                306601011
            } else {
                306604011
            }
        ));
        let followups = result
            .events
            .iter()
            .filter(|event| {
                matches!(event,
                    crate::engine::event::payload::BattleEvent::AllyAction(action)
                        if action.source_uid == 20 && action.skill_id == 306601861
                )
            })
            .count();
        assert_eq!(followups, usize::from(portrait == 5), "portrait {portrait}");
        // P5 reaches five Eureka and immediately spends one Enlightenment on Formula.
        let enlightenment = if portrait < 3 { 2 } else { 3 } - i32::from(portrait == 5);
        assert_eq!(
            runtime.managers.buff.buff_id_or_type_amount(20, 306601312),
            enlightenment,
            "portrait {portrait}"
        );
    }
}

#[test]
fn version4_native_two_round_rotation_reaches_fourteen_points_without_missing_insight() {
    use crate::engine::manager::card::{CardCommand, CardSetup};
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/lilya_native_ordinary.json")).unwrap();
    let mut runtime = lilya_observation_runtime();
    assert_eq!(
        runtime.round_state.power, 25,
        "Unfinished Tune uses its configured starting power"
    );
    for (index, round) in fixture["rounds"].as_array().unwrap().iter().enumerate() {
        for cloth in round["cloth"].as_array().unwrap() {
            runtime
                .use_cloth_skill(serde_json::from_value(cloth.clone()).unwrap())
                .unwrap();
        }
        runtime
            .managers
            .execute_card(CardCommand::Setup(CardSetup {
                hand: serde_json::from_value(round["hand"].clone()).unwrap(),
                draw_pile: vec![],
                deck_num: 0,
            }))
            .unwrap();
        runtime
            .build_begin_round_from_schedule(
                &serde_json::from_value(round["request"].clone()).unwrap(),
            )
            .unwrap();
        assert_eq!(
            runtime
                .managers
                .qte
                .info(1)
                .expect("QTE eye remains initialized")
                .r#type
                .len(),
            round["points"].as_u64().expect("fixture point count") as usize,
            "native round {}",
            index + 1
        );
        assert!(runtime.managers.buff.has_buff_id(-1, 31550002));
        assert!(
            runtime
                .managers
                .card
                .hand()
                .iter()
                .any(|c| c.uid == Some(-1)
                    && c.skill_id == Some(31552113)
                    && c.temp_card == Some(true))
        );
        if index == 0 {
            assert_eq!(
                runtime.round_state.power, 41,
                "the second round's captured tuning is affordable"
            );
        }
        eprintln!(
            "native ordinary round {}: points={} prepared_rank_three=true",
            index + 1,
            runtime.managers.qte.info(1).unwrap().r#type.len()
        );
    }
}

#[test]
fn version4_lilya_insight_first_maneuver_is_consumed_once() {
    let mut runtime = lilya_observation_runtime();
    assert!(runtime.managers.buff.has_buff_id(-1, 31550009));
    observation_action(&mut runtime, -1, 31552121);
    assert!(!runtime.managers.buff.has_buff_id(-1, 31550009));
    assert_eq!(
        runtime.managers.buff.buff_id_or_type_amount(-1, 31550003),
        5
    );
    assert_eq!(
        runtime.managers.buff.buff_id_or_type_amount(-1, 31550004),
        6
    );
    observation_action(&mut runtime, -1, 31552121);
    assert_eq!(
        runtime.managers.buff.buff_id_or_type_amount(-1, 31550003),
        5
    );
    assert_eq!(
        runtime.managers.buff.buff_id_or_type_amount(-1, 31550004),
        7
    );
}

#[test]
fn version4_lilya_insight_report_enters_full_speed_and_deals_prepared_rank_three() {
    use crate::engine::manager::card::{CardCommand, CardSetup};
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/lilya_insight_report.json")).unwrap();
    let mut runtime = lilya_observation_runtime_with_seed(fixture["seed"].as_u64().unwrap());
    for round in fixture["rounds"].as_array().unwrap().iter().take(2) {
        for cloth in round["cloth"].as_array().unwrap() {
            runtime
                .use_cloth_skill(serde_json::from_value(cloth.clone()).unwrap())
                .unwrap();
        }
        runtime
            .managers
            .execute_card(CardCommand::Setup(CardSetup {
                hand: serde_json::from_value(round["hand"].clone()).unwrap(),
                draw_pile: Vec::new(),
                deck_num: 0,
            }))
            .unwrap();
        runtime
            .build_begin_round_from_schedule(
                &serde_json::from_value(round["request"].clone()).unwrap(),
            )
            .unwrap();
        eprintln!(
            "insight trial round {}: pressure={} full_speed={} qte={} hand={:?}",
            round["round"],
            runtime.managers.buff.buff_id_or_type_amount(-1, 31550003),
            runtime.managers.buff.has_buff_id(-1, 31550002),
            runtime.managers.qte.info(1).unwrap().r#type.len(),
            runtime
                .managers
                .card
                .hand()
                .iter()
                .filter(|c| c.temp_card == Some(true))
                .map(|c| c.skill_id)
                .collect::<Vec<_>>()
        );
    }
    assert!(runtime.managers.buff.has_buff_id(-1, 31550002));
    assert!(
        runtime
            .managers
            .card
            .hand()
            .iter()
            .any(|card| card.uid == Some(-1)
                && card.skill_id == Some(31552113)
                && card.temp_card == Some(true)),
        "Full Speed must generate its rank-three preparatory Dive at round start"
    );
}

#[test]
fn version4_observation_37_gains_eureka_from_allied_actions_and_fills_on_followup() {
    let mut runtime = lilya_observation_runtime();
    assert_eq!(runtime.managers.qte.info(1).unwrap().r#type.len(), 8);
    for count in 1..=4 {
        observation_action(&mut runtime, -1, 31552111);
        assert_eq!(
            runtime.managers.eureka.get(-2, 1).current,
            count,
            "37 reverie must gain Eureka after allied action {count}"
        );
    }
    let result = observation_action(&mut runtime, -1, 31552111);
    assert!(
        result.events.iter().any(|event| matches!(event,
        crate::engine::event::payload::BattleEvent::AllyAction(action)
        if action.source_uid == -2 && action.skill_id == 306601851)),
        "five allied actions must consume five Eureka and cast Supplementary Formula"
    );
    assert_eq!(runtime.managers.eureka.get(-2, 1).current, 0);
    assert_eq!(runtime.managers.qte.info(1).unwrap().r#type.len(), 9);
}

#[test]
fn version4_observation_37_counts_own_incantations_but_not_its_followup() {
    let mut runtime = lilya_observation_runtime();
    for count in 1..=4 {
        observation_action(&mut runtime, -2, 306601111);
        assert_eq!(runtime.managers.eureka.get(-2, 1).current, count);
    }
    observation_action(&mut runtime, -2, 306601111);
    assert_eq!(runtime.managers.eureka.get(-2, 1).current, 0);
    assert_eq!(runtime.managers.qte.info(1).unwrap().r#type.len(), 9);
    for _ in 0..5 {
        observation_action(&mut runtime, -2, 306601211);
    }
    assert_eq!(
        runtime.managers.qte.info(1).unwrap().r#type.len(),
        9,
        "Supplementary Formula fills at most one point each round"
    );
}

#[test]
fn version4_observation_lilya_ultimate_fills_once_per_full_speed_channel() {
    let mut runtime = lilya_observation_runtime();
    grant_observation_buff(&mut runtime, -1, 31550002);
    observation_action(&mut runtime, -1, 31550131);
    assert_eq!(runtime.managers.qte.info(1).unwrap().r#type.len(), 12);
    observation_action(&mut runtime, -1, 31550131);
    assert_eq!(runtime.managers.qte.info(1).unwrap().r#type.len(), 12);
}

#[test]
fn version4_lilya_ultimate_refills_in_witness_round_once_per_full_speed_channel() {
    for portrait in 0..=5 {
        let mut runtime = version4_owned_pair(4, portrait, 0);
        runtime.managers.buff.add(
            &runtime.managers.hp,
            10,
            crate::engine::fight::rules::ATTACKER_SIDE_UID,
            109320002,
            1,
        ).unwrap();
        let ultimate = runtime.fight.attacker.as_ref().unwrap().entitys[0]
            .ex_skill.unwrap();
        let before = runtime.managers.qte.info(1).unwrap().r#type.len();
        observation_action(&mut runtime, 10, ultimate);
        assert_eq!(runtime.managers.qte.info(1).unwrap().r#type.len(), before,
            "portrait {portrait}: an ultimate outside Full Speed does not refill");

        let speed = if portrait >= 4 { 31554002 } else { 31550002 };
        grant_observation_buff(&mut runtime, 10, speed);
        observation_action(&mut runtime, 10, ultimate);
        let expected = (before + if portrait == 5 { 5 } else { 4 }).min(15);
        assert_eq!(runtime.managers.qte.info(1).unwrap().r#type.len(), expected,
            "portrait {portrait}: a Witness Round must allow the first Full Speed refill");
        assert!(runtime.managers.buff.has_buff_id(10, 31550005));

        observation_action(&mut runtime, 10, ultimate);
        assert_eq!(runtime.managers.qte.info(1).unwrap().r#type.len(), expected,
            "portrait {portrait}: subsequent ultimates in the same Full Speed do not refill");
    }
}

#[test]
fn version4_observation_qte_actions_gain_eureka_without_triggering_normal_formula() {
    fn has_formula(steps: &[sonettobuf::FightStep]) -> bool {
        steps.iter().any(|step| {
            step.act_id == Some(306601851)
                || step
                    .act_effect
                    .iter()
                    .filter_map(|effect| effect.fight_step.as_ref())
                    .any(|child| has_formula(std::slice::from_ref(child)))
        })
    }
    let mut runtime = lilya_observation_runtime();
    runtime.enter_qte_round().unwrap();
    for (index, source) in [-1, -2, -1, -2, -1].into_iter().enumerate() {
        let reply = runtime
            .use_qte_skill(UseQteSkillRequest {
                from_id: Some(source),
                to_id: Some(-5),
            })
            .unwrap();
        assert_eq!(
            runtime.managers.eureka.get(-2, 1).current,
            index as i32 + 1,
            "37 also gains Eureka from her own QTE, as in the capture"
        );
        assert!(
            !has_formula(&reply.round.unwrap().fight_step),
            "isQteBlock keeps normal Supplementary Formula outside the QTE phase"
        );
    }
}

#[test]
fn version4_qte_paradox_adds_stable_damage_to_each_allied_hit_and_consumes_once() {
    for (paradox, rate) in [(306600071, 400), (306602071, 600), (306605071, 800)] {
        let mut fight = qte_runtime().fight;
        let mut second = fight.defender.as_ref().unwrap().entitys[0].clone();
        second.uid = Some(-2);
        second.attr.as_mut().unwrap().defense = Some(600);
        fight.defender.as_mut().unwrap().entitys.push(second);
        let mut normal = runtime(fight);
        normal.start_round().unwrap();
        normal.enter_qte_round().unwrap();
        let cast = UseQteSkillRequest {
            from_id: Some(10),
            to_id: Some(-1),
        };
        // The third Lilya cast is an area attack, and the two defenses differ.
        normal.use_qte_skill(cast.clone()).unwrap();
        normal.use_qte_skill(cast.clone()).unwrap();
        let mut enhanced = normal.clone();
        grant_observation_buff(&mut enhanced, 20, paradox);
        let before = [-1, -2].map(|uid| normal.managers.hp.current(uid));
        normal.use_qte_skill(cast.clone()).unwrap();
        let reply = enhanced.use_qte_skill(cast.clone()).unwrap();
        let received: i64 = [-1, -2]
            .into_iter()
            .map(|uid| i64::from(enhanced.managers.hp.max(uid) - enhanced.managers.hp.current(uid)))
            .sum();
        assert_eq!(
            reply.round.unwrap().qte_total_hurt,
            Some(received as i32),
            "QTE total includes the stable Genesis damage credited to 37"
        );
        for (index, uid) in [-1, -2].into_iter().enumerate() {
            let base = before[index] - normal.managers.hp.current(uid);
            let bonus = normal.managers.hp.current(uid) - enhanced.managers.hp.current(uid);
            assert!(base > 0);
            assert_eq!(
                bonus,
                crate::engine::damage::scale_permille(base, rate),
                "stable damage uses this target's actual QTE damage without scaling again"
            );
        }
        assert!(!enhanced.managers.buff.has_buff_id(20, paradox));
        let before_normal = normal.managers.hp.current(-1);
        let before_enhanced = enhanced.managers.hp.current(-1);
        normal.use_qte_skill(cast.clone()).unwrap();
        enhanced.use_qte_skill(cast).unwrap();
        assert_eq!(
            before_normal - normal.managers.hp.current(-1),
            before_enhanced - enhanced.managers.hp.current(-1),
            "the next cast cannot reuse the consumed Paradox or prior cast's damage"
        );
    }
}

#[test]
fn version4_lilya_portrait_qte_upgrades_change_actual_hits_and_finishers() {
    for portrait in 0..=5 {
        let group = [315500, 315501, 315501, 315501, 315504, 315505][portrait];
        let passive = [31550154, 31551154, 31551154, 31551154, 31554154, 31555154][portrait];
        let rates = match portrait {
            0 => [9000, 20000, 45000],
            5 => [22000, 48000, 105000],
            _ => [15000, 32000, 75000],
        };
        let mut fight = qte_runtime().fight;
        let target = &mut fight.defender.as_mut().unwrap().entitys[0];
        target.model_id = Some(0);
        target.career = Some(2);
        let target_attr = target.attr.as_mut().unwrap();
        target_attr.defense = Some(0);
        target_attr.mdefense = Some(0);
        target_attr.technic = Some(0);
        let team = fight.attacker.as_mut().unwrap();
        team.entitys.truncate(1);
        let lilya = &mut team.entitys[0];
        lilya.qte_skill_group = Some(group);
        lilya.ex_skill_level = Some(portrait as i32);
        lilya.passive_skill = vec![passive];
        let mut battle = runtime(fight);
        battle.start_round().unwrap();
        // Fixed 1000 attack, zero defense, and no crits isolate each portrait's
        // actual QTE damage, including every third cast and the action-count finisher.
        battle.managers.attribute.override_ex(
            10,
            &sonettobuf::HeroExAttribute {
                cri: Some(-2000),
                ..Default::default()
            },
        );
        battle.enter_qte_round().unwrap();
        for index in 1..=11 {
            let before = battle.managers.hp.current(-1);
            battle
                .use_qte_skill(UseQteSkillRequest {
                    from_id: Some(10),
                    to_id: Some(-1),
                })
                .unwrap();
            let expected = if index == 11 {
                rates[2]
            } else if index % 3 == 0 {
                rates[1]
            } else {
                rates[0]
            };
            assert_eq!(
                before - battle.managers.hp.current(-1),
                expected,
                "portrait {portrait}, QTE action {index}"
            );
        }
        assert_eq!(battle.managers.qte.info(1).unwrap().status, Some(0));
    }
}

#[test]
fn version4_qte_carries_ten_points_and_returns_the_other_four_after_exit() {
    use crate::engine::manager::qte::QteCommand;
    let mut runtime = qte_runtime();
    runtime.start_round().unwrap();
    runtime.managers.qte.apply(QteCommand::AddEnergy {
        team_type: 1,
        kind: 2,
        amount: 4,
    });
    assert_eq!(runtime.managers.qte.info(1).unwrap().r#type.len(), 14);
    runtime.enter_qte_round().unwrap();
    assert_eq!(runtime.managers.qte.info(1).unwrap().r#type.len(), 10);
    while runtime.managers.qte.info(1).unwrap().status == Some(1) {
        let source = if runtime.managers.qte.info(1).unwrap().r#type.is_empty() { 20 } else { 10 };
        runtime
            .use_qte_skill(UseQteSkillRequest {
                from_id: Some(source),
                to_id: Some(-1),
            })
            .unwrap();
    }
    runtime
        .use_qte_skill(UseQteSkillRequest {
            from_id: Some(10),
            to_id: Some(-1),
        })
        .unwrap();
    let info = runtime.managers.qte.info(1).unwrap();
    assert_eq!(info.status, Some(0));
    assert_eq!(info.r#type.len(), 4);
}

#[test]
fn version4_qte_last_point_preserves_a_free_37_cast_before_the_finisher() {
    use crate::engine::manager::qte::QteCommand;
    let mut fight = qte_runtime().fight;
    // This test controls the last waiver explicitly, independently of 1178 RNG.
    fight.attacker.as_mut().unwrap().entitys[1].passive_skill.clear();
    let mut runtime = runtime(fight);
    runtime.start_round().unwrap();
    runtime.managers.qte.apply(QteCommand::AddEnergy {
        team_type: 1,
        kind: 2,
        amount: 4,
    });
    runtime.enter_qte_round().unwrap();
    for _ in 0..9 {
        runtime.use_qte_skill(UseQteSkillRequest {
            from_id: Some(10), to_id: Some(-1),
        }).unwrap();
    }
    grant_observation_buff(&mut runtime, 20, 306600081);
    runtime.use_qte_skill(UseQteSkillRequest {
        from_id: Some(10), to_id: Some(-1),
    }).unwrap();
    assert!(runtime.managers.qte.info(1).unwrap().r#type.is_empty());
    assert_eq!(runtime.managers.qte.info(1).unwrap().status, Some(1),
        "native video79s: ten paid Lilya casts leave a playable zero-cost37 before phase2");
    let before = runtime.reconnect_state();
    assert!(runtime.use_qte_skill(UseQteSkillRequest {
        from_id: Some(10), to_id: Some(-1),
    }).is_none(), "a paid skill cannot skip the remaining free cast");
    assert_eq!(runtime.reconnect_state(), before);
    let plan = runtime.plan_auto_round(&AutoRoundRequest::default()).cloth_skill.unwrap();
    assert_eq!(plan.from_id, Some(20));
    let before_37 = runtime.managers.qte.use_count(20);
    runtime.use_qte_skill(UseQteSkillRequest {
        from_id: Some(20), to_id: Some(-1),
    }).unwrap();
    assert_eq!(runtime.managers.qte.use_count(20), before_37 + 1);
    assert_eq!(runtime.managers.qte.info(1).unwrap().status, Some(2));
    assert!(runtime.managers.buff.has_buff_id(20, 306602071),
        "the last37 grants Paradox for Lilya's finisher");
    let before_37_damage = runtime.managers.hp.resolved_damage_dealt(20);
    runtime.use_qte_skill(UseQteSkillRequest {
        from_id: Some(10), to_id: Some(-1),
    }).unwrap();
    assert!(runtime.managers.hp.resolved_damage_dealt(20) > before_37_damage,
        "the finisher receives the last Paradox bonus");
    assert_eq!(runtime.managers.qte.info(1).unwrap().status, Some(0));
    assert_eq!(runtime.managers.qte.info(1).unwrap().r#type.len(), 4);
}

#[test]
fn version4_qte_resistance_shares_the_qte_multiplier_and_keeps_regular_reduction_separate() {
    let mut fight = qte_runtime().fight;
    let team = fight.attacker.as_mut().unwrap();
    team.entitys.retain(|entity| entity.uid == Some(10));
    team.entitys[0].passive_skill.clear();
    let mut normal = runtime(fight);
    normal.start_round().unwrap();
    normal.managers.attribute.override_sp(
        10,
        &sonettobuf::HeroSpAttribute {
            qte_skill_dmg_add: Some(100),
            ..Default::default()
        },
    );
    normal.managers.attribute.override_ex(
        -1,
        &sonettobuf::HeroExAttribute {
            drop_dmg: Some(300),
            ..Default::default()
        },
    );
    normal.enter_qte_round().unwrap();
    let mut resisted = normal.clone();
    resisted.managers.attribute.override_sp(
        -1,
        &sonettobuf::HeroSpAttribute {
            qte_skill_dmg_reduce: Some(500),
            ..Default::default()
        },
    );
    let before = normal.managers.hp.current(-1);
    let cast = UseQteSkillRequest {
        from_id: Some(10),
        to_id: Some(-1),
    };
    normal.use_qte_skill(cast.clone()).unwrap();
    resisted.use_qte_skill(cast).unwrap();
    assert_eq!(
        before - normal.managers.hp.current(-1),
        11550,
        "1000 attack * 1500% * (1 + 10%) * (1 - 30%)"
    );
    assert_eq!(
        before - resisted.managers.hp.current(-1),
        6300,
        "1000 attack * 1500% * (1 + 10% - 50%) * (1 - 30%)"
    );
}

#[test]
fn version4_observation_replays_reported_rotation_and_fills_points_each_round() {
    use crate::engine::manager::card::{CardCommand, CardSetup};
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/lilya_observation.json")).unwrap();
    let mut runtime = lilya_observation_runtime();
    for round in fixture["rounds"].as_array().unwrap() {
        for cloth in round["cloth"].as_array().unwrap() {
            runtime
                .use_cloth_skill(serde_json::from_value(cloth.clone()).unwrap())
                .unwrap();
        }
        runtime
            .managers
            .execute_card(CardCommand::Setup(CardSetup {
                hand: serde_json::from_value(round["hand"].clone()).unwrap(),
                draw_pile: Vec::new(),
                deck_num: 0,
            }))
            .unwrap();
        let request: BeginRoundRequest = serde_json::from_value(round["request"].clone()).unwrap();
        runtime.build_begin_round_from_schedule(&request).unwrap();
        eprintln!(
            "reported trial round {}: points={} boss_hp={}",
            round["round"],
            runtime.managers.qte.info(1).unwrap().r#type.len(),
            runtime.managers.hp.current(-5)
        );
    }
    assert_eq!(
        runtime.managers.qte.info(1).unwrap().r#type.len(),
        15,
        "four Formula refills and Full Speed's ultimate refill reach the storage limit"
    );
}

#[test]
fn version4_native_observation_fourteen_point_burst_matches_real_damage() {
    let catalog = crate::catalog::BattleCatalog::new(crate::test_support::game_data());
    let built = lilya_observation_runtime();
    let fight: sonettobuf::Fight =
        serde_json::from_str(include_str!("fixtures/lilya_qte_native.json")).unwrap();
    let mut runtime = BattleRuntime::new(catalog, fight).unwrap();
    // Preserve the configured trial's intrinsic critical and damage attributes.
    runtime.managers.attribute = built.managers.attribute.clone();
    let before = runtime.managers.hp.current(-5);
    runtime.enter_qte_round().unwrap();
    assert_eq!(runtime.managers.qte.info(1).unwrap().r#type.len(), 10);
    let mut uses = 0;
    while runtime.managers.qte.info(1).unwrap().status != Some(0)
        && runtime.outcome() == BattleOutcome::Unfinished
    {
        let plan = runtime
            .plan_auto_round(&AutoRoundRequest::default())
            .cloth_skill
            .unwrap();
        let before_cast = runtime.managers.hp.current(-5);
        runtime
            .use_qte_skill(UseQteSkillRequest {
                from_id: plan.from_id,
                to_id: plan.to_id,
            })
            .unwrap();
        uses += 1;
        if uses == 1 {
            assert_eq!(plan.from_id, Some(-1));
            assert_eq!(
                before_cast - runtime.managers.hp.current(-5),
                607580,
                "first Lilya QTE must match the captured trial's critical hit"
            );
        }
        if uses == 2 {
            assert_eq!(plan.from_id, Some(-2));
            assert_eq!(
                before_cast - runtime.managers.hp.current(-5),
                319653,
                "37's QTE must match the captured trial without consuming its newly granted Paradox"
            );
        }
        eprintln!(
            "native trial QTE action {uses}: source={:?}, damage={}",
            plan.from_id,
            before_cast - runtime.managers.hp.current(-5)
        );
        assert!(uses <= 40);
    }
    let damage = before - runtime.managers.hp.current(-5);
    eprintln!("reported trial QTE damage={damage}; actions={uses}");
    assert!(
        damage >= 30_000_000,
        "the configured trial burst, including its native break effect, must exceed 30 million: {damage}"
    );
}

#[test]
fn version4_qte_overkill_keeps_targets_and_finisher_until_phase_end() {
    let mut fight = qte_runtime().fight;
    let first = &mut fight.defender.as_mut().unwrap().entitys[0];
    first.current_hp = Some(100);
    first.attr.as_mut().unwrap().hp = Some(100);
    let mut second = first.clone();
    second.uid = Some(-2);
    second.position = Some(2);
    fight.defender.as_mut().unwrap().entitys.push(second);
    let mut runtime = runtime(fight);
    runtime.start_round().unwrap();
    runtime.enter_qte_round().unwrap();
    for _ in 0..3 {
        runtime
            .use_qte_skill(UseQteSkillRequest {
                from_id: Some(10),
                to_id: Some(-1),
            })
            .unwrap();
        assert_eq!(runtime.outcome(), BattleOutcome::Unfinished);
    }
    for uid in [-1, -2] {
        assert_eq!(
            runtime.managers.hp.get(uid).current,
            0,
            "actual HP reaches zero during QTE"
        );
        assert!(
            runtime.managers.hp.current(uid) > 0,
            "QTE retains the target for later hits"
        );
    }
    let resolved: i64 = [-1, -2]
        .into_iter()
        .map(|uid| runtime.managers.hp.resolved_damage_taken(uid))
        .sum();
    assert_eq!(runtime.managers.qte.damage(1), resolved);
    assert!(resolved > 20_000, "total includes overkill on both targets");
    assert_eq!(
        [-1, -2]
            .into_iter()
            .map(|uid| runtime.managers.hp.total_damage_taken(uid))
            .sum::<i64>(),
        200
    );
    while runtime.managers.qte.info(1).unwrap().status == Some(1) {
        let source = if runtime.managers.qte.info(1).unwrap().r#type.is_empty() { 20 } else { 10 };
        runtime
            .use_qte_skill(UseQteSkillRequest {
                from_id: Some(source),
                to_id: Some(-1),
            })
            .unwrap();
    }
    assert_eq!(runtime.managers.qte.info(1).unwrap().status, Some(2));
    let before = runtime.managers.hp.resolved_damage_dealt(10);
    let ending = runtime
        .use_qte_skill(UseQteSkillRequest {
            from_id: Some(10),
            to_id: Some(-1),
        })
        .unwrap()
        .round
        .unwrap();
    assert!(
        runtime.managers.hp.resolved_damage_dealt(10) > before,
        "finisher still executes against defeated QTE targets"
    );
    assert_eq!(ending.qte_total_hurt, Some(0));
    let final_display = ending
        .fight_step
        .iter()
        .flat_map(|step| &step.act_effect)
        .find(|effect| effect.effect_type == Some(388))
        .unwrap();
    assert_eq!(final_display.team_type, Some(1));
    assert_eq!(
        final_display.effect_num,
        Some([-1, -2].into_iter().map(|uid|runtime.managers.hp.resolved_damage_taken(uid)).sum::<i64>() as i32)
    );
    assert_eq!(runtime.outcome(), BattleOutcome::Victory);
    assert_eq!(runtime.managers.hp.current(-1), 0);
    assert_eq!(runtime.managers.hp.current(-2), 0);
    assert_eq!(runtime.defeated_defender_count(), 2);
}

#[test]
fn version4_qte_paradox_uses_unclipped_damage_on_low_hp_targets() {
    let mut fight = qte_runtime().fight;
    let target = &mut fight.defender.as_mut().unwrap().entitys[0];
    target.current_hp = Some(100);
    target.attr.as_mut().unwrap().hp = Some(100);
    let mut runtime = runtime(fight);
    runtime.start_round().unwrap();
    runtime.enter_qte_round().unwrap();
    grant_observation_buff(&mut runtime, 20, 306605071);
    let before = runtime.managers.hp.resolved_damage_dealt(20);
    runtime
        .use_qte_skill(UseQteSkillRequest {
            from_id: Some(10),
            to_id: Some(-1),
        })
        .unwrap();
    let base = runtime.managers.hp.resolved_damage_dealt(10);
    let stable = runtime.managers.hp.resolved_damage_dealt(20) - before;
    assert!(base > 100);
    assert_eq!(stable, base * 800 / 1000);
    assert_eq!(runtime.managers.hp.total_damage_taken(-1), 100);
    assert_eq!(runtime.managers.qte.damage(1), base + stable);
    assert!(!runtime.managers.buff.has_buff_id(20, 306605071));
}

#[test]
fn version4_qte_paradox_does_not_repeat_on_previously_defeated_retained_targets() {
    let mut fight = qte_runtime().fight;
    let mut add = fight.defender.as_ref().unwrap().entitys[0].clone();
    add.uid = Some(-2);
    add.position = Some(2);
    add.current_hp = Some(100);
    add.attr.as_mut().unwrap().hp = Some(100);
    fight.defender.as_mut().unwrap().entitys.push(add);
    let mut runtime = runtime(fight);
    runtime.start_round().unwrap();
    runtime.enter_qte_round().unwrap();
    for target in [-2, -1] {
        runtime.use_qte_skill(UseQteSkillRequest {
            from_id: Some(10), to_id: Some(target),
        }).unwrap();
    }
    assert_eq!(runtime.managers.hp.get(-2).current, 0);
    assert_eq!(runtime.managers.hp.current(-2), 1, "QTE still retains the target");
    grant_observation_buff(&mut runtime, 20, 306605071);
    let before_add = runtime.managers.hp.resolved_damage_taken(-2);
    let before_37 = runtime.managers.hp.resolved_damage_dealt(20);
    runtime.use_qte_skill(UseQteSkillRequest {
        from_id: Some(10), to_id: Some(-1),
    }).unwrap();
    let area_skill = 31551152;
    let add_direct = runtime.managers.hp.action_damage(10, area_skill, -2);
    let boss_direct = runtime.managers.hp.action_damage(10, area_skill, -1);
    assert!(add_direct > 0 && boss_direct > 0);
    assert_eq!(runtime.managers.hp.action_applied_damage(10, area_skill, -2), 0);
    assert_eq!(runtime.managers.hp.resolved_damage_taken(-2) - before_add, i64::from(add_direct),
        "direct area overkill remains visible, without another stable bonus on an earlier-dead add");
    assert_eq!(runtime.managers.hp.resolved_damage_dealt(20) - before_37,
        i64::from(boss_direct * 800 / 1000), "Paradox still applies to the living boss");
}

#[test]
fn version4_native_qte_request_trace_matches_captured_damage_totals() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/lilya_qte_native_trace.json")).unwrap();
    let catalog = crate::catalog::BattleCatalog::new(crate::test_support::game_data());
    let built = lilya_observation_runtime();
    let fight: Fight = serde_json::from_str(include_str!("fixtures/lilya_qte_native.json")).unwrap();
    let mut runtime = BattleRuntime::new(catalog, fight).unwrap();
    runtime.managers.attribute = built.managers.attribute.clone();
    runtime.enter_qte_round().unwrap();
    for cast in fixture["casts"].as_array().unwrap() {
        let request: UseQteSkillRequest = serde_json::from_value(cast["request"].clone()).unwrap();
        if request.from_id == Some(-1) && runtime.managers.qte.info(1).unwrap().status == Some(1) {
            runtime.determinism.enqueue_permille_rolls([
                if cast["waiverGranted"].as_bool().unwrap() { 0 } else { 999 }
            ]);
        }
        let reply = runtime.use_qte_skill(request).unwrap().round.unwrap();
        eprintln!("native request trace{}: local={} official={}",cast["index"],
            reply.qte_total_hurt.unwrap_or_default(),cast["total"]);
        assert_eq!(reply.qte_total_hurt.unwrap_or_default(), cast["total"].as_i64().unwrap() as i32,
            "official reply{}",cast["index"]);
        fn last_total(steps: &[sonettobuf::FightStep]) -> Option<i32> {
            let mut total = None;
            for step in steps {
                for effect in &step.act_effect {
                    if let Some(nested) = &effect.fight_step {
                        total = last_total(std::slice::from_ref(nested)).or(total);
                    }
                    if effect.effect_type == Some(388) { total = effect.effect_num; }
                }
            }
            total
        }
        assert_eq!(last_total(&reply.fight_step), Some(cast["finalDisplay"].as_i64().unwrap() as i32),
            "official native HUD effect388 atreply{}",cast["index"]);
        if cast["total"] == 0 {
            assert_eq!(runtime.outcome(), BattleOutcome::Victory);
            assert_eq!(runtime.managers.hp.get(-5).current, 0);
            assert_eq!(runtime.managers.qte.info(1).unwrap().r#type.len(), 4);
            eprintln!("native final HUD matches36862992; boss defeated;4reserved points returned");
        }
    }
}

#[test]
fn version4_mane_replay_keeps_minions_in_the_whole_burst_without_inflating_boss_score() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/mane_qte_622.json")).unwrap();
    let fight: Fight = serde_json::from_value(fixture["fight"].clone()).unwrap();
    let mut burst = runtime(fight);
    let boss_hp = burst.managers.hp.current(-3);
    burst.enter_qte_round().unwrap();
    let mut casts = 0;
    let mut saw_defeated_minion = false;
    while burst.managers.qte.info(1).unwrap().status != Some(0) {
        let action = burst
            .plan_auto_round(&AutoRoundRequest::default())
            .cloth_skill
            .unwrap();
        burst
            .use_qte_skill(UseQteSkillRequest {
                from_id: action.from_id,
                to_id: action.to_id,
            })
            .unwrap();
        if burst.managers.qte.info(1).unwrap().status != Some(0) {
            assert_eq!(
                burst
                    .managers
                    .entity
                    .alive_combatants(2, &burst.managers.hp)
                    .len(),
                3
            );
            saw_defeated_minion |=
                burst.managers.hp.get(-6).current == 0 || burst.managers.hp.get(-7).current == 0;
        }
        casts += 1;
        assert!(casts <= 40);
    }
    let displayed: i64 = [-6, -7, -3]
        .into_iter()
        .map(|uid| burst.managers.hp.resolved_damage_taken(uid))
        .sum();
    let applied: i64 = [-6, -7, -3]
        .into_iter()
        .map(|uid| burst.managers.hp.total_damage_taken(uid))
        .sum();
    assert!(saw_defeated_minion);
    assert!(
        displayed > applied * 2,
        "QTE display includes the repeated overkill visible in the reference video"
    );
    let boss_lost = boss_hp - burst.managers.hp.current(-3);
    assert_eq!(
        burst.activity_score(),
        boss_lost + 500_000,
        "Mane scores actual boss damage plus this stage's configured vulnerability-break bonus"
    );
    eprintln!(
        "mane replay controlled burst: casts={casts}, displayed={displayed}, actual_all_targets={applied}, boss_score={boss_lost}"
    );
}

#[test]
fn version4_qte_auto_and_untargeted_casts_do_not_waste_damage_on_defeated_adds() {
    let mut fight = qte_runtime().fight;
    fight.attacker.as_mut().unwrap().entitys.truncate(1);
    let mut add = fight.defender.as_ref().unwrap().entitys[0].clone();
    add.uid = Some(-2);
    add.position = Some(2);
    add.current_hp = Some(100);
    add.attr.as_mut().unwrap().hp = Some(100);
    add.attr.as_mut().unwrap().defense = Some(0);
    fight.defender.as_mut().unwrap().entitys.push(add);
    let mut runtime = runtime(fight);
    runtime.start_round().unwrap();
    runtime.enter_qte_round().unwrap();
    for _ in 0..3 {
        runtime
            .use_qte_skill(UseQteSkillRequest {
                from_id: Some(10),
                to_id: Some(-1),
            })
            .unwrap();
    }
    assert_eq!(runtime.managers.hp.get(-2).current, 0);
    let plan = runtime
        .plan_auto_round(&AutoRoundRequest::default())
        .cloth_skill
        .unwrap();
    assert_eq!(
        plan.to_id,
        Some(-1),
        "AI values actual remaining HP damage before overkill damage"
    );
    let before = runtime.managers.hp.get(-1).current;
    runtime
        .use_qte_skill(UseQteSkillRequest {
            from_id: Some(10),
            to_id: None,
        })
        .unwrap();
    assert!(
        runtime.managers.hp.get(-1).current < before,
        "an omitted target defaults to the main high-HP opponent"
    );
}

fn qte_runtime() -> BattleRuntime {
    crate::test_support::init_config();
    let entity = |uid, model, group, passive| FightEntityInfo {
        uid: Some(uid),
        model_id: Some(model),
        team_type: Some(1),
        position: Some(uid as i32),
        level: Some(60),
        career: Some(2),
        current_hp: Some(20_000),
        qte_skill_group: Some(group),
        attr: Some(HeroAttribute {
            hp: Some(20_000),
            attack: Some(1000),
            ..Default::default()
        }),
        passive_skill: passive,
        ..Default::default()
    };
    runtime(Fight {
        version: Some(7),
        battle_id: Some(40810011),
        attacker: Some(FightTeam {
            entitys: vec![
                entity(10, 3155, 315501, vec![31551154, 31551155, 437715]),
                entity(20, 3066, 306602, vec![306621521, 306601531, 437915]),
            ],
            qte_info: Some(FightQteInfo {
                max: Some(10),
                threshold: Some(6),
                real_max: Some(15),
                status: Some(0),
                r#type: vec![2; 10],
            }),
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                model_id: Some(114400001),
                team_type: Some(2),
                position: Some(1),
                level: Some(1),
                current_hp: Some(20_000_000),
                attr: Some(HeroAttribute {
                    hp: Some(20_000_000),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    })
}

#[test]
fn combat_chain_qte_clear_field_enters_finisher_with_points_and_free_cast_remaining() {
    let mut fight = qte_runtime().fight;
    let target = &mut fight.defender.as_mut().unwrap().entitys[0];
    target.current_hp = Some(100);
    target.attr.as_mut().unwrap().hp = Some(100);
    let mut runtime = runtime(fight);
    runtime.start_round().unwrap();
    runtime.enter_qte_round().unwrap();
    grant_observation_buff(&mut runtime, 20, 306600081);
    let reply = runtime.use_qte_skill(UseQteSkillRequest {
        from_id: Some(10), to_id: Some(-1),
    }).unwrap().round.unwrap();
    assert_eq!(runtime.managers.hp.get(-1).current, 0);
    assert!(!runtime.managers.qte.info(1).unwrap().r#type.is_empty());
    assert_eq!(runtime.managers.qte.info(1).unwrap().status, Some(2),
        "clearing the field must enter the finisher even with paid or free casts left");
    assert!(reply.fight_step.iter().flat_map(|s| &s.act_effect)
        .any(|e| e.qte_info.as_ref().is_some_and(|q| q.status == Some(2))));
    let before = runtime.managers.hp.resolved_damage_dealt(10);
    runtime.use_qte_skill(UseQteSkillRequest {
        from_id: Some(10), to_id: Some(-1),
    }).unwrap();
    assert!(runtime.managers.hp.resolved_damage_dealt(10) > before,
        "the finisher must play before settling retained enemy deaths");
    assert_eq!(runtime.outcome(), BattleOutcome::Victory);
}

#[test]
fn combat_chain_37_qte_emits_visible_primary_damage_and_preserves_paradox_attribution() {
    fn effects<'a>(steps: &'a [sonettobuf::FightStep], out: &mut Vec<&'a sonettobuf::ActEffect>) {
        for step in steps {
            for effect in &step.act_effect {
                out.push(effect);
                if let Some(child) = &effect.fight_step { effects(std::slice::from_ref(child), out); }
            }
        }
    }
    let mut runtime = qte_runtime();
    runtime.start_round().unwrap();
    runtime.enter_qte_round().unwrap();
    let reply = runtime.use_qte_skill(UseQteSkillRequest {
        from_id: Some(20), to_id: Some(-1),
    }).unwrap().round.unwrap();
    eprintln!("37_qte_packet={}", serde_json::to_string(&reply).unwrap());
    let mut all = Vec::new(); effects(&reply.fight_step, &mut all);
    let direct = all.iter().filter_map(|effect| effect.hurt_info.as_ref())
        .filter(|hurt| hurt.from_uid == Some(20) && hurt.damage.unwrap_or_default() > 0)
        .collect::<Vec<_>>();
    assert!(!direct.is_empty(), "37's own QTE needs a visible damage packet: {reply:?}");
    let primary_types = [sonettobuf::effect_type_enum::EffectType::Damage as i32,
        sonettobuf::effect_type_enum::EffectType::Crit as i32];
    assert!(direct.iter().all(|hurt| hurt.hurt_effect.is_some_and(|ty| primary_types.contains(&ty))),
        "the native 37 QTE timeline consumes ordinary damage/crit for its primary hit");
    assert!(runtime.managers.buff.has_buff_id(20, 306602071));
    let reply = runtime.use_qte_skill(UseQteSkillRequest {
        from_id: Some(10), to_id: Some(-1),
    }).unwrap().round.unwrap();
    let mut all = Vec::new(); effects(&reply.fight_step, &mut all);
    assert!(all.iter().filter_map(|effect| effect.hurt_info.as_ref()).any(|hurt|
        hurt.from_uid == Some(20) && hurt.buff_act_id == Some(1177)
            && hurt.damage.unwrap_or_default() > 0),
        "37's Paradox follow-up must remain visible and credited to 37: {reply:?}");
}

#[test]
fn version4_opening_creates_qte_eye_before_any_energy_updates() {
    let mut runtime = qte_runtime();
    let opening = runtime.start_round().unwrap();
    fn collect<'a>(
        steps: &'a [sonettobuf::FightStep],
        effects: &mut Vec<&'a sonettobuf::ActEffect>,
    ) {
        for step in steps {
            for effect in &step.act_effect {
                if let Some(child) = &effect.fight_step {
                    collect(std::slice::from_ref(child), effects);
                }
                if matches!(effect.effect_type, Some(384 | 385 | 386 | 387)) {
                    effects.push(effect);
                }
            }
        }
    }
    let mut effects = Vec::new();
    collect(&opening.fight_step, &mut effects);
    let eye = effects
        .first()
        .expect("client needs an explicit QTE create effect");
    assert_eq!(eye.effect_type, Some(384));
    assert_eq!(eye.team_type, Some(1));
    let info = eye.qte_info.as_ref().unwrap();
    assert_eq!(
        (info.max, info.threshold, info.real_max),
        (Some(10), Some(6), Some(15))
    );
    assert_eq!(
        effects
            .iter()
            .filter(|e| e.effect_type == Some(384))
            .count(),
        1
    );
    assert!(runtime.managers.qte.initialization_commands().is_empty());
    let (snapshot, _) = runtime.reconnect_state();
    assert!(snapshot.attacker.unwrap().qte_info.is_some());
}

#[test]
fn version4_qte_auto_completes_phase_without_spending_card_actions() {
    let mut runtime = qte_runtime();
    runtime.start_round().unwrap();
    let before_cards = runtime.managers.card.hand().to_vec();
    let before_round = runtime.current_round();
    let plan = runtime.plan_auto_round(&AutoRoundRequest::default());
    assert_eq!(plan.cloth_skill.unwrap().r#type, Some(12));
    runtime.enter_qte_round().unwrap();
    let mut uses = 0;
    while runtime.managers.qte.info(1).unwrap().status != Some(0) {
        assert!(uses < 40, "QTE auto did not terminate");
        let before = runtime.attack_statistics();
        let plan = runtime.plan_auto_round(&AutoRoundRequest::default());
        assert_eq!(
            runtime.attack_statistics(),
            before,
            "planning mutated live battle"
        );
        let skill = plan.cloth_skill.expect("active QTE needs an action");
        assert_eq!(skill.r#type, Some(11));
        runtime
            .use_qte_skill(UseQteSkillRequest {
                from_id: skill.from_id,
                to_id: skill.to_id,
            })
            .expect("auto action must be executable");
        uses += 1;
    }
    assert!(uses >= 11);
    assert!(runtime.managers.hp.current(-1) < 20_000_000);
    assert_eq!(runtime.current_round(), before_round);
    assert_eq!(runtime.managers.card.hand(), before_cards);
    assert!(
        !runtime.managers.buff.has_buff_id(10, 437725),
        "Lilya's temporary psychube stacks must clear on exit"
    );
}

#[test]
fn version4_invalid_qte_requests_leave_resources_and_damage_untouched() {
    let mut runtime = qte_runtime();
    runtime.start_round().unwrap();
    assert!(
        runtime
            .use_qte_skill(UseQteSkillRequest {
                from_id: Some(10),
                to_id: Some(-1)
            })
            .is_none()
    );
    runtime.enter_qte_round().unwrap();
    let energy = runtime.managers.qte.info(1).cloned();
    let hp = runtime.managers.hp.current(-1);
    assert!(
        runtime
            .use_qte_skill(UseQteSkillRequest {
                from_id: Some(-1),
                to_id: Some(10)
            })
            .is_none()
    );
    assert_eq!(runtime.managers.qte.info(1), energy.as_ref());
    assert_eq!(runtime.managers.hp.current(-1), hp);
}

#[test]
fn version4_psychube_stacks_and_free_37_cast_have_real_effects() {
    use crate::engine::{
        entity::attr::AttrId,
        manager::buff::{BuffCommand, BuffGrant},
        skill::rule::{CommandOrigin, DefinitionKey, RuleDomain},
    };
    let mut runtime = qte_runtime();
    runtime.start_round().unwrap();
    assert!(runtime.managers.buff.has_buff_id(10, 437715));
    assert!(runtime.managers.buff.has_buff_id(20, 437915));
    runtime.enter_qte_round().unwrap();
    runtime
        .use_qte_skill(UseQteSkillRequest {
            from_id: Some(10),
            to_id: Some(-1),
        })
        .unwrap();
    assert!(runtime.managers.buff.has_buff_id(10, 437725));
    assert_eq!(
        crate::engine::damage::modifiers::dynamic_attribute_delta(
            &runtime.managers.buff,
            &runtime.managers.hp,
            10,
            AttrId::QteMight
        ),
        60
    );
    runtime
        .use_qte_skill(UseQteSkillRequest {
            from_id: Some(10),
            to_id: Some(-1),
        })
        .unwrap();
    assert_eq!(
        crate::engine::damage::modifiers::dynamic_attribute_delta(
            &runtime.managers.buff,
            &runtime.managers.hp,
            10,
            AttrId::QteMight
        ),
        120
    );
    runtime
        .managers
        .execute_buff(BuffCommand::Grant(BuffGrant {
            origin: CommandOrigin {
                domain: RuleDomain::BuffAct,
                key: DefinitionKey::new(1178, "QTEAllyAddBuff"),
            },
            source_uid: 20,
            target_uid: 20,
            buff_id: 306600081,
            amount: Some(1),
            occurrences: 1,
            child_uid_reservations: 0,
        }))
        .unwrap();
    let energy = runtime.managers.qte.info(1).unwrap().r#type.clone();
    let waivers = runtime.managers.buff.buff_id_amount(20, 306600081);
    let plan = runtime
        .plan_auto_round(&AutoRoundRequest::default())
        .cloth_skill
        .unwrap();
    assert_eq!(
        plan.from_id,
        Some(20),
        "free 37 cast should precede spending the last shared energy"
    );
    runtime
        .use_qte_skill(UseQteSkillRequest {
            from_id: plan.from_id,
            to_id: plan.to_id,
        })
        .unwrap();
    assert_eq!(runtime.managers.qte.info(1).unwrap().r#type, energy);
    assert_eq!(
        runtime.managers.buff.buff_id_amount(20, 306600081),
        waivers - 1
    );
    assert!(
        runtime.managers.buff.has_buff_id(20, 306602071),
        "37's QTE must grant her configured Genesis follow-up carrier"
    );
}

#[test]
fn version4_configured_new_characters_and_reveries_can_start_real_battles() {
    use crate::engine::entity::input::HeroBuildInput;
    let db = crate::test_support::game_data();
    for (hero, facet) in [
        (3155, 0),
        (3158, 0),
        (3163, 0),
        (3066, 306601),
        (3134, 313401),
        (3032, 303202),
        (3041, 304102),
    ] {
        let cfg = db.character.get(hero).unwrap();
        let rank = db
            .character_rank
            .iter()
            .filter(|r| r.hero_id == hero)
            .map(|r| r.rank)
            .max()
            .unwrap();
        let input = HeroBuildInput {
            uid: 30_000_001,
            user_id: 1,
            hero_id: hero,
            skin: cfg.skin_id,
            rank,
            level: db.character_rank_level_limit(hero, rank).unwrap(),
            ex_skill_level: 5,
            destiny_stone: facet,
            destiny_rank: if facet > 0 { 4 } else { 0 },
            ..Default::default()
        };
        let runtime = super::hero_effects::opening(input)
            .unwrap_or_else(|e| panic!("hero {hero} facet {facet}: {e}"));
        if hero == 3032 {
            assert_eq!(runtime.managers.ex_point.kind(30_000_001), 5);
            assert_eq!(runtime.managers.ex_point.get(30_000_001), 3);
            assert!(
                runtime
                    .reconnect_state()
                    .0
                    .attacker
                    .as_ref()
                    .unwrap()
                    .clue_area
                    .is_some()
            );
        }
        if hero == 3066 {
            assert_eq!(runtime.managers.qte.info(1).unwrap().r#type.len(), 2);
        }
        if hero == 3155 {
            assert_eq!(runtime.managers.qte.info(1).unwrap().r#type.len(), 6);
        }
    }
}

#[test]
fn version4_drake_channel_expands_and_restores_the_shared_heat_capacity() {
    use crate::engine::{
        entity::input::HeroBuildInput,
        manager::buff::{BuffCommand, BuffGrant, BuffRemove, BuffRemoveSelector},
        skill::{
            rule::{
                CommandOrigin, DefinitionKey, RuleDomain,
                output::{BattleCommand, RuleOp},
            },
            target::{TargetContext, TargetPool},
        },
    };
    let db = crate::test_support::game_data();
    let hero = db.character.get(3158).unwrap();
    let mut runtime = super::hero_effects::opening(HeroBuildInput {
        uid: 30_000_001,
        user_id: 1,
        hero_id: 3158,
        skin: hero.skin_id,
        rank: 4,
        level: 60,
        ex_skill_level: 5,
        ..Default::default()
    })
    .unwrap();
    let key = crate::engine::mechanic::lingering_glow::key(1);
    let initial = runtime.managers.gauge.get(key).unwrap().max.unwrap();
    let origin = CommandOrigin {
        domain: RuleDomain::Behavior,
        key: DefinitionKey::new(1, "AddBuff"),
    };
    let mut random = RoundDeterminism::with_seed(42);
    let pool = TargetPool::from_fight(&runtime.fight);
    super::super::drain::run(
        &mut runtime.managers,
        &pool,
        &runtime.catalog,
        &mut random,
        TargetContext::default(),
        [RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(
            BuffGrant {
                origin,
                source_uid: 30_000_001,
                target_uid: 30_000_001,
                buff_id: 31580140,
                amount: Some(1),
                occurrences: 1,
                child_uid_reservations: 0,
            },
        )))],
    )
    .unwrap();
    assert_eq!(
        runtime.managers.gauge.get(key).unwrap().max,
        Some(initial + 750)
    );
    super::super::drain::run(
        &mut runtime.managers,
        &pool,
        &runtime.catalog,
        &mut random,
        TargetContext::default(),
        [RuleOp::Command(BattleCommand::Buff(BuffCommand::Remove(
            BuffRemove {
                origin,
                target_uid: 30_000_001,
                selector: BuffRemoveSelector::IdOrType(31580140),
            },
        )))],
    )
    .unwrap();
    assert_eq!(runtime.managers.gauge.get(key).unwrap().max, Some(initial));
}

#[test]
fn version4_matilda_converts_settled_radiance_and_settles_only_the_new_burn() {
    use crate::engine::{
        manager::buff::{BuffCommand, BuffGrant},
        skill::rule::{CommandOrigin, DefinitionKey, RuleDomain},
    };
    let mut fight = qte_runtime().fight;
    let target = &mut fight.defender.as_mut().unwrap().entitys[0];
    target.attr.as_mut().unwrap().attack = Some(1000);
    target.buffs.push(sonettobuf::BuffInfo {
        uid: Some(999),
        buff_id: Some(304111314),
        from_uid: Some(10),
        layer: Some(1),
        ..Default::default()
    });
    let mut runtime = runtime(fight);
    runtime.start_round().unwrap();
    let origin = CommandOrigin {
        domain: RuleDomain::Behavior,
        key: DefinitionKey::new(1, "AddBuff"),
    };
    for (buff, amount) in [(31340001, 14)] {
        runtime
            .managers
            .execute_buff(BuffCommand::Grant(BuffGrant {
                origin,
                source_uid: 10,
                target_uid: -1,
                buff_id: buff,
                amount: Some(amount),
                occurrences: 1,
                child_uid_reservations: 0,
            }))
            .unwrap();
    }
    let before = runtime.managers.hp.current(-1);
    runtime
        .build_begin_round_from_schedule(&BeginRoundRequest::default())
        .unwrap();
    assert!(runtime.managers.hp.current(-1) < before);
    assert_eq!(runtime.managers.buff.buff_id_amount(-1, 31340001), 7);
    assert_eq!(runtime.managers.buff.buff_id_amount(-1, 4150001), 7);
    assert_eq!(runtime.managers.buff.buff_id_amount(-1, 304121314), 7);
    assert!(runtime.managers.buff.has_buff_id(-1, 304131314));
}
