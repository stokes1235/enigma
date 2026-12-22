use super::*;
use crate::dungeon::{
    BattleFighter, BattleRoster, EquipmentBuildInput, FightOptions, HeroBuildInput,
};
use sonettobuf::UseQteSkillRequest;

// Keep the actual visible card order fixed. Hidden video attributes, crit rolls,
// and draw RNG are unavailable, so this measures the supplied player's build
// with the reference rotation; it must not assert an invented official damage.
#[test]
fn mane_reference_video_first_burst_rotation() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/mane_video_rotation.json")).unwrap();
    let report = reference_video_first_burst(fixture);
    if let Some(path) = std::env::var_os("ENIGMA_VIDEO_COMPARISON_REPORT") {
        std::fs::write(path, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    }
}

#[test]
fn mane_reference_video_pinned_resonance_builds() {
    let base: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/mane_video_rotation.json")).unwrap();
    let builds: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/mane_video_reference_builds.json")).unwrap();
    let mut reports = Vec::new();
    for build in builds["builds"].as_array().unwrap() {
        let mut fixture = base.clone();
        fixture["useCapturedAttributes"] = false.into();
        fixture["provenance"] = builds["provenance"].clone();
        for hero in fixture["heroes"].as_array_mut().unwrap() {
            let id = hero["modelId"].as_i64().unwrap().to_string();
            hero["talent"] = build["talentLevel"].clone();
            hero["talentStyle"] = build["heroes"][&id]["style"].clone();
            hero["talentPlacements"] = build["heroes"][&id]["cubes"].clone();
            hero["equips"][0]["equipId"] = build["equipment"][&id].clone();
        }
        let mut report = reference_video_first_burst(fixture);
        report["build"] = build.clone();
        reports.push(report);
    }
    if let Some(path) = std::env::var_os("ENIGMA_VIDEO_PINNED_REPORT") {
        std::fs::write(path, serde_json::to_vec_pretty(&reports).unwrap()).unwrap();
    }
}

#[test]
fn mane_reference_video_observed_qte_cast_order() {
    let base: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/mane_video_rotation.json")).unwrap();
    let builds: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/mane_video_reference_builds.json")).unwrap();
    let trace: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/mane_video_qte_trace.json")).unwrap();
    let mut reports = Vec::new();
    for build in builds["builds"].as_array().unwrap() {
        let mut fixture = base.clone();
        fixture["useCapturedAttributes"] = false.into();
        fixture["provenance"] = trace["source"].clone();
        fixture["qteRotation"] = trace["casts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|cast| cast["source"].clone())
            .collect();
        // These outcomes reconstruct the free-cost indicators actually visible
        // in the video. They are stochastic outcomes, not damage multipliers.
        fixture["waiverSuccessesForLilya"] = trace["waiverSuccessesForLilya"].clone();
        for hero in fixture["heroes"].as_array_mut().unwrap() {
            let id = hero["modelId"].as_i64().unwrap().to_string();
            hero["talent"] = build["talentLevel"].clone();
            hero["talentStyle"] = build["heroes"][&id]["style"].clone();
            hero["talentPlacements"] = build["heroes"][&id]["cubes"].clone();
            hero["equips"][0]["equipId"] = build["equipment"][&id].clone();
        }
        let mut report = reference_video_first_burst(fixture);
        report["observedTrace"] = trace.clone();
        report["build"] = build.clone();
        reports.push(report);
    }
    if let Some(path) = std::env::var_os("ENIGMA_VIDEO_EXACT_QTE_REPORT") {
        std::fs::write(
            path,
            serde_json::to_vec_pretty(reports.last().unwrap()).unwrap(),
        )
        .unwrap();
    }
    if let Some(path) = std::env::var_os("ENIGMA_VIDEO_EXACT_MATRIX_REPORT") {
        std::fs::write(path, serde_json::to_vec_pretty(&reports).unwrap()).unwrap();
    }
}

fn reference_video_first_burst(fixture: serde_json::Value) -> serde_json::Value {
    let catalog = BattleCatalog::new(crate::test_support::game_data());
    let heroes = fixture["heroes"].as_array().unwrap();
    let roster = BattleRoster {
        user_id: 1,
        player_level: 80,
        fighters: heroes
            .iter()
            .map(|hero| BattleFighter {
                hero: HeroBuildInput {
                    uid: hero["uid"].as_i64().unwrap(),
                    user_id: 1,
                    hero_id: hero["modelId"].as_i64().unwrap() as i32,
                    skin: hero["skinId"].as_i64().unwrap() as i32,
                    level: hero["level"].as_i64().unwrap() as i32,
                    rank: 4,
                    ex_skill_level: hero["portraitLevel"].as_i64().unwrap() as i32,
                    destiny_stone: hero["destinyStone"].as_i64().unwrap() as i32,
                    destiny_rank: hero["destinyRank"].as_i64().unwrap() as i32,
                    talent: hero["talent"].as_i64().unwrap_or(0) as i32,
                    talent_style: hero["talentStyle"].as_i64().unwrap_or(0) as i32,
                    talent_placements: hero["talentPlacements"]
                        .as_array()
                        .map(|cubes| {
                            cubes
                                .iter()
                                .map(|cube| cube.as_i64().unwrap() as i32)
                                .collect()
                        })
                        .unwrap_or_default(),
                    ..Default::default()
                },
                equips: hero["equips"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|equip| EquipmentBuildInput {
                        uid: equip["equipUid"].as_i64().unwrap(),
                        equip_id: equip["equipId"].as_i64().unwrap() as i32,
                        level: equip["equipLv"].as_i64().unwrap() as i32,
                        break_level: 5,
                        refine_level: equip["refineLv"].as_i64().unwrap() as i32,
                    })
                    .collect(),
            })
            .collect(),
        ..Default::default()
    };
    let mut built = crate::dungeon::build_fight(
        catalog,
        &roster,
        13500428,
        109400001,
        &sonettobuf::FightGroup {
            hero_list: roster
                .fighters
                .iter()
                .map(|fighter| fighter.hero.uid)
                .collect(),
            cloth_id: Some(6),
            ..Default::default()
        },
        FightOptions::default(),
        None,
    )
    .unwrap();
    // The log has these pre-buff base attributes. Never tune them to the video.
    for (entity, hero) in built
        .fight
        .attacker
        .as_mut()
        .unwrap()
        .entitys
        .iter_mut()
        .zip(heroes)
    {
        if fixture["useCapturedAttributes"].as_bool().unwrap_or(true) {
            entity.attr = Some(serde_json::from_value(hero["attributes"].clone()).unwrap());
            entity.current_hp = Some(hero["hp"].as_i64().unwrap() as i32);
        }
    }
    let attributes = serde_json::json!({"base": built.fight.attacker.as_ref().unwrap().entitys
        .iter().map(|entity| (entity.uid, entity.attr.clone())).collect::<Vec<_>>(),
        "ex": built.ex_attributes, "sp": built.sp_attributes});
    let mut runtime = BattleRuntime::new_with_attributes(
        catalog,
        built.fight,
        built.ex_attributes,
        built.sp_attributes,
    )
    .unwrap();
    runtime.extend_battle_rule_skills(built.battle_rule_skills);
    runtime
        .start_round_with_determinism(RoundDeterminism::with_seed(
            fixture["seed"].as_u64().unwrap(),
        ))
        .unwrap();
    let owner = |id| {
        heroes.iter().find(|hero| hero["modelId"] == id).unwrap()["uid"]
            .as_i64()
            .unwrap()
    };
    let mut rounds = Vec::new();
    for (index, cards) in fixture["rounds"].as_array().unwrap().iter().enumerate() {
        if index == 1 {
            runtime
                .use_cloth_skill(UseClothSkillRequest {
                    r#type: Some(9),
                    skill_id: Some(0),
                    from_id: Some(owner(3146)),
                    to_id: Some(0),
                })
                .expect("reference activates Rhiannon's extra round before the first QTE");
        }
        let cards: Vec<_> = cards
            .as_array()
            .unwrap()
            .iter()
            .map(|card| CardInfo {
                uid: Some(owner(card[0].as_i64().unwrap())),
                hero_id: Some(card[0].as_i64().unwrap() as i32),
                skill_id: Some(card[1].as_i64().unwrap() as i32),
                ..Default::default()
            })
            .collect();
        let expected: Vec<_> = cards.iter().map(|card| card.skill_id.unwrap()).collect();
        runtime.managers.card.resync_hand(cards.clone());
        let reply = runtime
            .advance_round(BeginRoundRequest {
                opers: cards
                    .iter()
                    .map(|_| BeginRoundOper {
                        oper_type: Some(2),
                        param1: Some(1),
                        to_id: Some(-3),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .unwrap();
        let played: Vec<_> = reply
            .fight_step
            .iter()
            .filter(|step| step.act_type == Some(1) && step.from_id.unwrap_or_default() > 0)
            .map(|step| step.act_id.unwrap_or_default())
            .collect();
        assert_eq!(&played[..expected.len()], expected);
        rounds.push(
            serde_json::json!({"round": runtime.current_round(), "skills": played,
            "score": runtime.activity_score(), "qte": runtime.managers.qte.info(1),
            "timeline": reply, "teamsAfter": runtime.reconnect_state().0}),
        );
    }
    assert_eq!(
        runtime.current_round(),
        2,
        "Rhiannon's extra round keeps the turn number"
    );
    assert_eq!(
        runtime
            .managers
            .entity
            .alive_combatants(2, &runtime.managers.hp)
            .len(),
        3,
        "reference frame 67: extra-round enemy settlement restores both dogs before QTE"
    );
    let before_score = runtime.activity_score();
    let boss_hp = runtime.managers.hp.current(-3);
    let before: i64 = runtime
        .fight
        .defender
        .as_ref()
        .unwrap()
        .entitys
        .iter()
        .map(|entity| {
            runtime
                .managers
                .hp
                .resolved_damage_taken(entity.uid.unwrap())
        })
        .sum();
    let enter = runtime.enter_qte_round().unwrap();
    assert_eq!(
        runtime.managers.qte.info(1).unwrap().r#type.len(),
        10,
        "reference frame 70 carries ten points into the active QTE phase"
    );
    let mut casts = Vec::new();
    let mut before_finisher = 0;
    let mut lilya_index = 0;
    while runtime.managers.qte.info(1).unwrap().status != Some(0) {
        if runtime.managers.qte.info(1).unwrap().status == Some(2) {
            before_finisher = runtime.managers.qte.damage(1);
        }
        // Both visible portraits alternate to consume 37's free casts promptly.
        let source = if let Some(rotation) = fixture["qteRotation"].as_array() {
            owner(rotation[casts.len()].as_i64().unwrap())
        } else if crate::engine::skill::buff_act::qte::cost(&runtime.managers, owner(3066), 1).0
            == 0
        {
            owner(3066)
        } else {
            owner(3155)
        };
        let phase_before = runtime.managers.qte.info(1).unwrap().status;
        let energy_before = runtime.managers.qte.info(1).unwrap().r#type.len();
        let uses_before = runtime.managers.qte.use_count(source);
        if phase_before == Some(1) && source == owner(3155) {
            if let Some(rolls) = fixture["waiverSuccessesForLilya"].as_array() {
                runtime.determinism.enqueue_permille_rolls([
                    if rolls[lilya_index].as_bool().unwrap() {
                        0
                    } else {
                        999
                    },
                ]);
            }
            lilya_index += 1;
        }
        if phase_before == Some(1) && source == owner(3066) && fixture["qteRotation"].is_array() {
            assert_eq!(
                crate::engine::skill::buff_act::qte::cost(&runtime.managers, source, 1).0,
                0,
                "native37 cast{} must use the observed free waiver",
                casts.len() + 1
            );
        }
        let reply = runtime
            .use_qte_skill(UseQteSkillRequest {
                from_id: Some(source),
                to_id: Some(-3),
            })
            .unwrap();
        if fixture["qteRotation"].is_array() {
            assert_eq!(
                runtime.managers.qte.use_count(source),
                uses_before + 1,
                "requested native source must actually cast, not silently run someone else's finisher"
            );
        }
        casts.push(serde_json::json!({"source":source,"round":reply.round,
            "phaseBefore":phase_before,"energyBefore":energy_before,
            "phaseAfter":runtime.managers.qte.info(1).unwrap().status,
            "score": runtime.activity_score(), "bossHp": runtime.managers.hp.current(-3),
            "bossPower": [runtime.managers.eureka.get(-3, 9).current,runtime.managers.eureka.get(-3, 10).current]}));
        assert!(casts.len() < 40);
        if runtime.managers.qte.info(1).unwrap().status != Some(0) {
            assert_eq!(
                runtime
                    .managers
                    .entity
                    .alive_combatants(2, &runtime.managers.hp)
                    .len(),
                3
            );
        }
    }
    if let Some(rotation) = fixture["qteRotation"].as_array() {
        assert_eq!(casts.len(), rotation.len());
        assert_eq!(runtime.managers.qte.use_count(owner(3155)), 11);
        assert_eq!(runtime.managers.qte.use_count(owner(3066)), 6);
    }
    let displayed: i64 = runtime
        .fight
        .defender
        .as_ref()
        .unwrap()
        .entitys
        .iter()
        .map(|entity| {
            runtime
                .managers
                .hp
                .resolved_damage_taken(entity.uid.unwrap())
        })
        .sum::<i64>()
        - before;
    let report = serde_json::json!({"provenance":fixture["provenance"], "attributes": attributes,
        "reference":fixture["reference"], "normalRounds":rounds, "enter":enter,
        "casts":casts, "displayedTotal":displayed,
        "beforeFinisher":before_finisher,
        "bossHpLost":boss_hp-runtime.managers.hp.current(-3),
        "beforeScore":before_score,"afterScore":runtime.activity_score(),
        "statistics":runtime.attack_statistics()});
    eprintln!(
        "video first burst: casts={}, displayed={}, before_score={}, after_score={}, boss_hp_lost={}",
        casts.len(),
        displayed,
        before_score,
        runtime.activity_score(),
        boss_hp - runtime.managers.hp.current(-3)
    );
    assert!(
        displayed > i64::from(boss_hp - runtime.managers.hp.current(-3)),
        "both dogs retain resolved overkill damage throughout the complete burst"
    );
    report
}
