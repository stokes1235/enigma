use super::*;
use crate::{
    dungeon::{BattleFighter, BattleRoster, FightOptions, HeroBuildInput},
    engine::{
        entity::attr::AttrId,
        event::payload::BattleEvent,
        manager::{
            buff::{BuffCommand, BuffGrant},
            emitter,
            eureka::{EUREKA_RESOURCE_ID, EurekaChange, EurekaCommand},
            gauge::{GaugeCommand, GaugeKey, GaugeOperation},
        },
        mechanic::impromptu::{inspiration_key, team_energy_key},
        runtime::{drain, executor::RuleOutcome, schedule},
        skill::{
            action::{
                SkillExecutionMode, SkillInvocation, SkillLifecycle, SkillPhase, SkillRequest,
                SkillTarget,
            },
            rule::{CommandOrigin, DefinitionKey, RuleDomain},
            target::{TargetContext, TargetPool},
        },
    },
};

const BARCAROLA: i64 = 10;
const VOYAGER: i64 = 20;
const ALEPH: i64 = 30;

#[test]
fn combat_chain_voyager_ensemble_grant_is_not_a_hit_and_each_enemy_attack_counters_once() {
    for facet in [0, 4] {
        for rank in 0..3 {
            let mut rt = owned_team(4, 0, facet);
            let suite = hero(&rt, VOYAGER).skill_group2[rank];
            let grant_result = cast(&mut rt, VOYAGER, suite, VOYAGER);
            assert!(!grant_result.outcomes.iter().any(|outcome| matches!(outcome,
                RuleOutcome::Hp(applied) if applied.changes.origin.key.opcode == 303)),
                "applying Ensemble must not deal or retrigger its own counter damage");
            grant(&mut rt, -901, -901, 500601);
            let attack = hero(&rt, 40).skill_group1[0];
            let result = cast(&mut rt, -901, attack, VOYAGER);
            let counters = result.outcomes.iter().filter_map(|outcome| match outcome {
                RuleOutcome::Hp(applied) if applied.changes.origin.key.opcode == 303 =>
                    Some((applied.changes.source_uid, applied.changes.target_uid)),
                _ => None,
            }).collect::<Vec<_>>();
            assert_eq!(counters, vec![(VOYAGER, -901)],
                "facet={facet}, rank={rank}: neither side may counter a reflected hit");
            for index in 1..=rank + 2 {
                let result = cast(&mut rt, -901, attack, VOYAGER);
                let counters = result.outcomes.iter().filter(|outcome| matches!(outcome,
                    RuleOutcome::Hp(applied) if applied.changes.origin.key.opcode == 303)).count();
                assert_eq!(counters, usize::from(index <= rank),
                    "facet={facet}, rank={rank}, attack={index}: depleted Ensemble must stop countering");
            }
        }
    }
}

fn origin() -> CommandOrigin {
    CommandOrigin {
        domain: RuleDomain::Behavior,
        key: DefinitionKey::new(1, "AuditSetup"),
    }
}

fn owned_team(rank: i32, portrait: i32, facet: i32) -> BattleRuntime {
    let catalog = BattleCatalog::new(crate::test_support::game_data());
    let game = catalog.game_data();
    let fighters = [
        (BARCAROLA, 3108),
        (VOYAGER, 3048),
        (ALEPH, 3113),
        (40, 3003),
    ]
    .into_iter()
    .map(|(uid, hero_id)| BattleFighter {
        hero: HeroBuildInput {
            uid,
            user_id: 1,
            hero_id,
            skin: game.character.get(hero_id).unwrap().skin_id,
            rank,
            level: game.character_rank_level_limit(hero_id, rank).unwrap(),
            ex_skill_level: portrait,
            destiny_stone: if hero_id == 3048 && facet > 0 {
                304801
            } else {
                0
            },
            destiny_rank: if hero_id == 3048 { facet } else { 0 },
            ..Default::default()
        },
        equips: vec![],
    })
    .collect();
    let built = crate::dungeon::build_fight(
        catalog,
        &BattleRoster {
            user_id: 1,
            fighters,
            ..Default::default()
        },
        90001003,
        9000103,
        &sonettobuf::FightGroup {
            hero_list: vec![10, 20, 30, 40],
            ..Default::default()
        },
        FightOptions::default(),
        None,
    )
    .unwrap();
    let mut fight = built.fight;
    let sample = fight.defender.as_ref().unwrap().entitys[0].clone();
    fight.defender.as_mut().unwrap().entitys = (1..=3)
        .map(|index| {
            let mut enemy = sample.clone();
            enemy.uid = Some(-900 - index);
            enemy.position = Some(index as i32);
            enemy.current_hp = Some(2_000_000);
            enemy.buffs.clear();
            enemy.passive_skill.clear();
            if let Some(attr) = &mut enemy.attr {
                attr.hp = Some(2_000_000);
                attr.attack = Some(1);
            }
            enemy
        })
        .collect();
    let mut runtime = BattleRuntime::new_with_attributes(
        catalog,
        fight,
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

fn hero(rt: &BattleRuntime, uid: i64) -> &FightEntityInfo {
    rt.fight
        .attacker
        .as_ref()
        .unwrap()
        .entitys
        .iter()
        .find(|e| e.uid == Some(uid))
        .unwrap()
}

fn energy(rt: &BattleRuntime, key: GaugeKey) -> i32 {
    rt.managers.gauge.get(key).unwrap().current
}

fn set_energy(rt: &mut BattleRuntime, key: GaugeKey, value: i32) {
    let delta = value - energy(rt, key);
    if delta == 0 {
        return;
    }
    rt.managers
        .execute_gauge(GaugeCommand::new(
            origin(),
            key,
            GaugeOperation::ChangeValue { delta },
        ))
        .unwrap();
}

fn set_eureka(rt: &mut BattleRuntime, uid: i64, value: i32) {
    let delta = value - rt.managers.eureka.get(uid, EUREKA_RESOURCE_ID).current;
    if delta == 0 {
        return;
    }
    rt.managers
        .execute_eureka(EurekaCommand::Change(EurekaChange {
            origin: origin(),
            source_uid: uid,
            target_uid: uid,
            power_id: EUREKA_RESOURCE_ID,
            delta,
            effect_type: sonettobuf::effect_type_enum::EffectType::Powerchange as i32,
        }))
        .unwrap();
}

fn grant(rt: &mut BattleRuntime, source: i64, target: i64, buff: i32) {
    rt.managers
        .execute_buff(BuffCommand::Grant(BuffGrant {
            origin: origin(),
            source_uid: source,
            target_uid: target,
            buff_id: buff,
            amount: None,
            occurrences: 1,
            child_uid_reservations: 0,
        }))
        .unwrap();
}

fn cast(rt: &mut BattleRuntime, uid: i64, skill: i32, target: i64) -> drain::DrainResult {
    if rt.catalog.is_big_skill(skill) {
        let max = rt.managers.ex_point.maximum(uid).unwrap_or(5);
        rt.managers.ex_point.set(uid, uid, max, 0);
    }
    let mut action = SkillInvocation::from(SkillRequest {
        source_uid: uid,
        skill_id: skill,
    });
    action.mode = SkillExecutionMode::Active;
    action.card_index = 1;
    action.target = SkillTarget::Explicit(target);
    let pool = TargetPool::from_fight_with_catalog(rt.catalog_data.unwrap(), &rt.fight)
        .runtime_view(&rt.managers);
    drain::run_action(
        &mut rt.managers,
        &pool,
        &rt.catalog,
        &mut rt.determinism,
        TargetContext {
            current_round: rt.round_state.cur_round,
            runtime_target_uid: target,
            ..Default::default()
        },
        [],
        action,
    )
    .unwrap()
}

fn resolve_impromptu(rt: &mut BattleRuntime, inspiration: i32) -> drain::DrainResult {
    set_energy(rt, inspiration_key(emitter::UID), inspiration);
    let pool = TargetPool::from_fight_with_catalog(rt.catalog_data.unwrap(), &rt.fight)
        .runtime_view(&rt.managers);
    schedule::run_impromptu(
        &mut rt.managers,
        &pool,
        &rt.catalog,
        &mut rt.determinism,
        TargetContext {
            current_round: rt.round_state.cur_round,
            ..Default::default()
        },
        1,
        emitter::UID,
    )
    .unwrap()
    .drain
}

fn run_cards(rt: &mut BattleRuntime, cards: &[(i64, i32)]) -> drain::DrainResult {
    rt.managers.card.resync_hand(
        cards
            .iter()
            .map(|(uid, skill)| CardInfo {
                uid: Some(*uid),
                skill_id: Some(*skill),
                ..Default::default()
            })
            .collect(),
    );
    let pool = TargetPool::from_fight_with_catalog(rt.catalog_data.unwrap(), &rt.fight)
        .runtime_view(&rt.managers);
    schedule::run_player_action_queue(
        &mut rt.managers,
        &pool,
        &rt.catalog,
        &mut rt.determinism,
        TargetContext {
            current_round: rt.round_state.cur_round,
            ..Default::default()
        },
        cards
            .iter()
            .map(|_| crate::engine::manager::card::CardPlay {
                origin: crate::engine::manager::card::CARD_PLAY_ORIGIN,
                hand_index: 0,
                target_uid: Some(-903),
                chosen_skill_id: None,
                choice: None,
                recorded_skill: None,
            }),
        1,
        emitter::UID,
    )
    .unwrap()
}

fn end_and_start_next_round(rt: &mut BattleRuntime) {
    let pool = TargetPool::from_fight_with_catalog(rt.catalog_data.unwrap(), &rt.fight)
        .runtime_view(&rt.managers);
    schedule::run_attacker_round_end(
        &mut rt.managers,
        &pool,
        &rt.catalog,
        &mut rt.determinism,
        TargetContext {
            current_round: rt.round_state.cur_round,
            ..Default::default()
        },
    )
    .unwrap();
    rt.managers.begin_round();
    rt.round_state.cur_round += 1;
    schedule::run_round_start_split(
        &mut rt.managers,
        &pool,
        &rt.catalog,
        &mut rt.determinism,
        TargetContext {
            current_round: rt.round_state.cur_round,
            ..Default::default()
        },
        1,
    )
    .unwrap();
}

#[test]
fn star_revelation_loadouts_and_eureka_respect_every_insight_portrait_and_voyager_facet() {
    for rank in 1..=4 {
        for portrait in 0..=5 {
            for facet in 0..=4 {
                let rt = owned_team(rank, portrait, facet);
                let label = format!("rank={rank} portrait={portrait} facet={facet}");
                let barca = hero(&rt, BARCAROLA);
                assert_eq!(
                    barca.skill_group1[0],
                    match portrait {
                        0 => 31080111,
                        1 | 2 => 31080114,
                        3 | 4 => 31080117,
                        _ => 310801191,
                    },
                    "{label}"
                );
                assert_eq!(
                    barca.skill_group2[0],
                    match portrait {
                        0..=3 => 31080121,
                        4 => 31080124,
                        _ => 31080127,
                    },
                    "{label}"
                );
                assert_eq!(
                    barca.ex_skill,
                    Some(if portrait == 5 { 31080132 } else { 31080131 }),
                    "{label}"
                );
                assert_eq!(
                    rt.managers.eureka.get(BARCAROLA, 1).max,
                    if rank >= 2 { 6 } else { 5 },
                    "{label}"
                );
                let enhanced = if portrait >= 2 { 31080144 } else { 31080143 };
                assert_eq!(
                    barca.passive_skill.contains(&enhanced),
                    rank >= 4,
                    "{label}"
                );
                assert_eq!(
                    rt.managers.eureka.get(ALEPH, 1).max,
                    if rank >= 2 { 7 } else { 5 },
                    "{label}"
                );
                let aleph = hero(&rt, ALEPH);
                assert_eq!(
                    aleph.skill_group1[0],
                    if portrait >= 1 { 31130114 } else { 31130111 },
                    "{label}"
                );
                assert_eq!(
                    aleph.skill_group2[0],
                    if portrait >= 4 { 31130124 } else { 31130121 },
                    "{label}"
                );
                let passive = match portrait {
                    0 | 1 => 31130141,
                    2 | 3 => 31130144,
                    4 => 31130145,
                    _ => 31130146,
                };
                assert_eq!(aleph.passive_skill.contains(&passive), rank >= 2, "{label}");
                let voyager = hero(&rt, VOYAGER);
                let first = if portrait >= 2 { 14 } else { 11 };
                assert_eq!(
                    voyager.skill_group1[0],
                    (if facet >= 2 { 30480200 } else { 30480100 }) + first,
                    "{label}"
                );
                let ult = [31, 32, 32, 33, 34, 35][portrait as usize];
                assert_eq!(
                    voyager.ex_skill,
                    Some(
                        (if facet >= 4 {
                            30480300
                        } else if facet >= 3 {
                            30480200
                        } else {
                            30480100
                        }) + ult
                    ),
                    "{label}"
                );
                assert_eq!(
                    rt.managers.eureka.get(VOYAGER, 1).max,
                    if facet > 0 { 5 } else { 0 },
                    "{label}"
                );
                assert_eq!(
                    voyager.passive_skill.contains(&30480241),
                    facet >= 1,
                    "{label}"
                );
                assert_eq!(
                    voyager.passive_skill.contains(&30480242),
                    facet >= 3,
                    "{label}"
                );
            }
        }
    }
}

#[test]
fn star_revelation_barcarola_quartet_and_portrait_attack_counts_reach_live_emitter() {
    for portrait in 0..=5 {
        let mut rt = owned_team(4, portrait, 4);
        for uid in [10, 20, 30] {
            set_eureka(&mut rt, uid, 0);
        }
        let ultimate = hero(&rt, 10).ex_skill.unwrap();
        cast(&mut rt, 10, ultimate, 20);
        for uid in [10, 20] {
            assert!(
                rt.managers.buff.has_buff_id_or_type(uid, 31080131),
                "p{portrait} quartet {uid}"
            );
            assert_eq!(
                rt.managers.eureka.get(uid, 1).current,
                3,
                "p{portrait} eureka {uid}"
            );
        }
        assert_eq!(
            energy(&rt, inspiration_key(emitter::UID)),
            8,
            "p{portrait} ultimate inspiration"
        );
        cast(&mut rt, 10, ultimate, 30);
        for uid in [10, 20, 30] {
            assert!(rt.managers.buff.has_buff_id_or_type(uid, 31080131));
            set_eureka(&mut rt, uid, 0);
        }
        set_eureka(&mut rt, 10, 6);
        let skill = hero(&rt, 10).skill_group1[0];
        let before = energy(&rt, team_energy_key(1));
        cast(&mut rt, 10, skill, -901);
        assert_eq!(
            rt.managers.buff.buff_id_amount(emitter::UID, 31080111),
            match portrait {
                0 => 2,
                1 | 2 => 3,
                _ => 4,
            },
            "p{portrait} attack count"
        );
        assert_eq!(
            rt.managers.eureka.get(10, 1).current,
            4,
            "p{portrait} eureka spend and recovery"
        );
        assert_eq!(
            energy(&rt, team_energy_key(1)) - before,
            if portrait == 5 { 5 } else { 4 },
            "p{portrait} inspiration gain"
        );
    }
}

#[test]
fn star_revelation_repeated_voyager_and_aleph_skills_add_each_paid_emitter_bonus() {
    let mut rt = owned_team(2, 0, 2);
    let voyager_skill = hero(&rt, VOYAGER).skill_group1[0];
    let aleph_skill = hero(&rt, ALEPH).skill_group1[0];
    for _ in 0..2 {
        set_eureka(&mut rt, VOYAGER, 5);
        set_eureka(&mut rt, ALEPH, 7);
        cast(&mut rt, VOYAGER, voyager_skill, -901);
        cast(&mut rt, ALEPH, aleph_skill, -901);
    }
    for buff in [30480211, 30480212, 31130112] {
        assert_eq!(
            rt.managers.buff.buff_id_amount(emitter::UID, buff),
            2,
            "buff {buff}"
        );
    }
    let result = resolve_impromptu(&mut rt, 1);
    let attacks = result
        .outcomes
        .iter()
        .filter(|outcome| {
            matches!(
                outcome,
                RuleOutcome::SkillLifecycle(SkillLifecycle::EmitterAttackStarted(_))
            )
        })
        .count();
    assert_eq!(attacks, 5);
}

#[test]
fn star_revelation_barcarola_damage_bonus_preserves_base_bonus_and_repeated_casts() {
    for portrait in 0..=5 {
        for holders in [2, 3] {
            let mut rt = owned_team(4, portrait, 4);
            let ultimate = hero(&rt, BARCAROLA).ex_skill.unwrap();
            cast(&mut rt, BARCAROLA, ultimate, VOYAGER);
            if holders == 3 {
                cast(&mut rt, BARCAROLA, ultimate, ALEPH);
            }
            let skill = hero(&rt, BARCAROLA).skill_group2[0];
            let before = rt
                .managers
                .buff
                .attribute_delta(emitter::UID, AttrId::DmgBonus);
            let per_cast =
                if portrait >= 4 { 350 } else { 200 } + if holders == 3 { 200 } else { 0 };
            for count in 1..=2 {
                set_eureka(&mut rt, BARCAROLA, 6);
                cast(&mut rt, BARCAROLA, skill, -901);
                assert_eq!(
                    rt.managers
                        .buff
                        .attribute_delta(emitter::UID, AttrId::DmgBonus)
                        - before,
                    per_cast * count,
                    "p{portrait} holders={holders} casts={count}"
                );
            }
        }
    }
}

#[test]
fn star_revelation_impromptu_thresholds_and_barcarola_critical_stacks_execute_once_per_attack() {
    for portrait in [0, 2, 5] {
        for facet in [0, 2] {
            for (inspiration, attacks) in [
                (0, 0),
                (1, 1),
                (2, 1),
                (3, 2),
                (5, 2),
                (6, 3),
                (11, 3),
                (12, 4),
                (19, 4),
                (20, 6),
            ] {
                let mut rt = owned_team(4, portrait, facet);
                let before_rate = rt
                    .managers
                    .origin_attribute(emitter::UID, AttrId::CriticalRate);
                let before_damage = rt
                    .managers
                    .origin_attribute(emitter::UID, AttrId::CriticalDmg);
                let result = resolve_impromptu(&mut rt, inspiration);
                let actions = result
                    .outcomes
                    .iter()
                    .filter(|outcome| {
                        matches!(
                            outcome,
                            RuleOutcome::SkillLifecycle(SkillLifecycle::EmitterAttackStarted(_))
                        )
                    })
                    .count();
                assert_eq!(
                    actions, attacks,
                    "p{portrait} facet={facet} inspiration={inspiration}"
                );
                let buff = if portrait >= 2 { 31080149 } else { 31080145 };
                assert_eq!(
                    rt.managers.buff.buff_id_amount(emitter::UID, buff),
                    attacks as i32
                );
                let delta = attacks as i32 * if portrait >= 2 { 150 } else { 75 };
                assert_eq!(
                    rt.managers
                        .origin_attribute(emitter::UID, AttrId::CriticalRate)
                        - before_rate,
                    delta
                );
                assert_eq!(
                    rt.managers
                        .origin_attribute(emitter::UID, AttrId::CriticalDmg)
                        - before_damage,
                    delta
                );
                assert_eq!(energy(&rt, inspiration_key(emitter::UID)), 0);
            }
        }
    }
}

#[test]
fn star_revelation_aleph_clarification_uses_eureka_and_portrait_might_for_all_allies() {
    for portrait in 0..=5 {
        for available in [0, 1, 2, 7] {
            let mut rt = owned_team(2, portrait, 0);
            set_eureka(&mut rt, 30, available);
            let skill = hero(&rt, 30).skill_group2[0];
            cast(&mut rt, 30, skill, 10);
            let buff = if portrait >= 4 { 31130129 } else { 31130121 };
            let layers = if available >= 2 { 2 } else { 1 };
            for uid in [10, 20, 30, 40] {
                assert_eq!(
                    rt.managers.buff.buff_id_amount(uid, buff),
                    layers,
                    "p{portrait} available {available} ally {uid}"
                );
            }
            assert_eq!(
                rt.managers.eureka.get(30, 1).current,
                available - if available >= 2 { 2 } else { 0 },
                "p{portrait} available {available}"
            );
        }
    }
}

#[test]
fn star_revelation_voyager_ultimate_condition_priority_genesis_damage_and_round_cap() {
    for portrait in 0..=5 {
        for (facet, confused, marks) in [(3, false, false), (3, true, true), (4, false, true)] {
            let mut rt = owned_team(4, portrait, facet);
            if confused {
                grant(&mut rt, VOYAGER, -903, 7111);
            }
            let ultimate = hero(&rt, VOYAGER).ex_skill.unwrap();
            cast(&mut rt, VOYAGER, ultimate, -903);
            let mark =
                [30480231, 30480232, 30480232, 30480233, 30480234, 30480235][portrait as usize];
            assert_eq!(
                rt.managers.buff.has_buff_id(-903, mark),
                marks,
                "p{portrait} facet {facet} confusion={confused}"
            );
            if !marks {
                continue;
            }
            let rate = [1000, 1375, 1375, 1750, 2125, 2500][portrait as usize];
            let expected = rt.managers.origin_attribute(VOYAGER, AttrId::Attack) * rate / 1000;
            for round in 0..2 {
                if round > 0 {
                    rt.managers.begin_round();
                }
                let result = resolve_impromptu(&mut rt, 20);
                let hits = result
                    .outcomes
                    .iter()
                    .filter_map(|outcome| match outcome {
                        RuleOutcome::Hp(applied) if applied.changes.origin.key.opcode == 889 => {
                            Some((
                                applied.changes.source_uid,
                                applied.changes.target_uid,
                                applied.changes.applied_damage(),
                            ))
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                assert_eq!(
                    hits,
                    vec![(VOYAGER, -903, expected); 5],
                    "p{portrait} facet {facet} round {round}"
                );
                let targets = result
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        BattleEvent::SkillAction(action)
                            if action.source_uid == emitter::UID
                                && action.phase == SkillPhase::AfterDamage =>
                        {
                            Some(action.target_uid)
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                assert_eq!(targets, vec![-903; 6]);
            }
        }
    }
}

#[test]
fn star_revelation_aleph_cannot_choose_another_card_while_channeling() {
    for portrait in 0..=5 {
        let mut rt = owned_team(4, portrait, 0);
        let ultimate = hero(&rt, ALEPH).ex_skill.unwrap();
        cast(&mut rt, ALEPH, ultimate, ALEPH);
        assert!(
            schedule::card_skill_is_blocked(
                &rt.managers,
                &rt.catalog,
                ALEPH,
                hero(&rt, ALEPH).skill_group1[0]
            ),
            "p{portrait}"
        );
    }
}

#[test]
fn star_revelation_aleph_remembers_original_casters_replays_once_without_moxie_and_rends() {
    for portrait in 0..=5 {
        let mut rt = owned_team(4, portrait, 2);
        rt.managers.ex_point.set(ALEPH, ALEPH, 5, 0);
        let basics = [
            (BARCAROLA, hero(&rt, BARCAROLA).skill_group1[0]),
            (VOYAGER, hero(&rt, VOYAGER).skill_group2[0]),
            (40, hero(&rt, 40).skill_group1[0]),
        ];
        let mut selected = basics.to_vec();
        selected.push((ALEPH, hero(&rt, ALEPH).ex_skill.unwrap()));
        run_cards(&mut rt, &selected);
        let count = if portrait >= 2 { 3 } else { 2 };
        let channel = rt
            .managers
            .buff
            .active_for(ALEPH)
            .find(|buff| {
                buff.buff_id
                    .is_some_and(|id| [31130131, 31130135, 31130136, 31130137].contains(&id))
            })
            .cloned()
            .expect("Hyperthymesia must be active");
        let Some(crate::engine::manager::card::CastChannelState::Pending(cards)) =
            rt.managers.card.cast_channel(channel.uid.unwrap())
        else {
            panic!("recorded channel");
        };
        assert_eq!(
            cards
                .iter()
                .map(|card| (card.uid.unwrap(), card.skill_id.unwrap()))
                .collect::<Vec<_>>(),
            basics[..count].to_vec(),
            "p{portrait} remembered cards"
        );
        resolve_impromptu(&mut rt, 1);
        end_and_start_next_round(&mut rt);
        for uid in [BARCAROLA, VOYAGER, 40] {
            rt.managers.ex_point.set(uid, uid, 0, 0);
        }
        let normal = (40, hero(&rt, 40).skill_group1[1]);
        let replay = run_cards(&mut rt, &[normal]);
        let active = replay
            .events
            .iter()
            .filter_map(|event| match event {
                BattleEvent::AllyAction(action) if action.mode == SkillExecutionMode::Active => {
                    Some((action.source_uid, action.skill_id))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let release = if portrait >= 5 {
            31130154
        } else if portrait >= 3 {
            31130153
        } else if portrait >= 2 {
            31130152
        } else {
            31130151
        };
        let mut expected = vec![(ALEPH, release), normal];
        expected.extend_from_slice(&basics[..count]);
        assert_eq!(active, expected, "p{portrait} replay order/casters");
        assert_eq!(
            rt.managers.ex_point.get(BARCAROLA),
            0,
            "p{portrait} replay moxie"
        );
        assert_eq!(
            rt.managers.ex_point.get(VOYAGER),
            0,
            "p{portrait} replay moxie"
        );
        assert_eq!(
            rt.managers.ex_point.get(40),
            1,
            "p{portrait} ordinary vs replay moxie"
        );
        assert!(
            rt.managers
                .card
                .cast_channel(channel.uid.unwrap())
                .is_none(),
            "p{portrait} completed channel state must be removed"
        );
        assert!(!rt.managers.buff.has_buff_id_or_type(ALEPH, 31130131));
        assert!(
            !schedule::card_skill_is_blocked(
                &rt.managers,
                &rt.catalog,
                ALEPH,
                hero(&rt, ALEPH).skill_group1[0]
            ),
            "p{portrait} channel has ended"
        );
        let rend_buff = if portrait >= 5 {
            31130139
        } else if portrait >= 3 {
            31130138
        } else {
            31130132
        };
        assert!(rt.managers.buff.has_buff_id(emitter::UID, rend_buff));
        let result = resolve_impromptu(&mut rt, 1);
        assert!(
            result
                .events
                .iter()
                .any(|event| matches!(event,BattleEvent::BuffAdded(change)
            if change.target_uid<0 && [31130122,31130161,31130162].contains(&change.buff_id)))
        );
        assert!(!rt.managers.buff.has_buff_id(emitter::UID, rend_buff));
        for target in [-901, -902, -903] {
            assert!(
                !rt.managers.buff.has_buff_id_or_type(target, 31130122),
                "p{portrait} rend cleanup {target}"
            );
        }
        rt.managers.begin_round();
        let again = run_cards(&mut rt, &[normal]);
        assert!(!again.events.iter().any(|event|matches!(event,BattleEvent::SkillAction(action)
            if action.phase==SkillPhase::AfterDamage && basics[..count].contains(&(action.source_uid,action.skill_id)))));
    }
}

#[test]
fn star_revelation_aleph_insight_three_refund_respects_portrait_probability_boundaries() {
    use crate::engine::{
        runtime::determinism::ConditionRandomChoice,
        skill::rule::output::{BattleCommand, RuleOp},
    };
    for rank in 1..=4 {
        for portrait in 0..=5 {
            for roll in [249, 250, 499, 500] {
                let mut rt = owned_team(rank, portrait, 0);
                let available = rt.managers.eureka.get(ALEPH, 1).max;
                set_eureka(&mut rt, ALEPH, available);
                let passive = if portrait >= 1 { 31130147 } else { 31130143 };
                rt.determinism
                    .enqueue_condition_random_choices(vec![ConditionRandomChoice {
                        skill_id: passive,
                        opcode: 552017,
                        roll,
                    }]);
                let before = energy(&rt, team_energy_key(1));
                let pool = TargetPool::from_fight_with_catalog(rt.catalog_data.unwrap(), &rt.fight)
                    .runtime_view(&rt.managers);
                drain::run_command_group(
                    &mut rt.managers,
                    &pool,
                    &rt.catalog,
                    &mut rt.determinism,
                    TargetContext {
                        current_round: rt.round_state.cur_round,
                        ..Default::default()
                    },
                    [RuleOp::Command(BattleCommand::Eureka(
                        EurekaCommand::Change(EurekaChange {
                            origin: origin(),
                            source_uid: ALEPH,
                            target_uid: ALEPH,
                            power_id: 1,
                            delta: -2,
                            effect_type: sonettobuf::effect_type_enum::EffectType::Powerchange
                                as i32,
                        }),
                    ))],
                )
                .unwrap();
                let refund = i32::from(rank == 4 && roll < if portrait >= 1 { 500 } else { 250 });
                assert_eq!(
                    rt.managers.eureka.get(ALEPH, 1).current,
                    available - 2 + refund,
                    "rank={rank} p{portrait} roll={roll}"
                );
                assert_eq!(
                    energy(&rt, team_energy_key(1)) - before,
                    2,
                    "refund must not remove already spent Inspiration"
                );
            }
        }
    }
}

#[test]
fn star_revelation_aleph_first_skill_grants_continuous_action_with_portrait_duration() {
    for portrait in 0..=5 {
        for available in [0, 2] {
            let mut rt = owned_team(4, portrait, 0);
            set_eureka(&mut rt, ALEPH, available);
            let skill = hero(&rt, ALEPH).skill_group1[0];
            let before = crate::engine::round::modifier::active_buff_action_bonus(&rt.managers, 1);
            cast(&mut rt, ALEPH, skill, -903);
            let buff = if portrait >= 1 { 31130113 } else { 31130111 };
            let duration = if portrait >= 1 { 2 } else { 1 };
            assert_eq!(
                rt.managers
                    .buff
                    .active_for(ALEPH)
                    .find(|b| b.buff_id == Some(buff))
                    .and_then(|b| b.duration),
                Some(duration),
                "p{portrait}"
            );
            assert_eq!(
                crate::engine::round::modifier::active_buff_action_bonus(&rt.managers, 1) - before,
                1
            );
            assert_eq!(
                rt.managers.buff.buff_id_amount(emitter::UID, 31130112),
                i32::from(available >= 2),
                "p{portrait} available={available}"
            );
        }
    }
}

#[test]
fn star_revelation_aleph_rend_counts_and_clears_portrait_upgraded_interpretation_families() {
    use crate::engine::skill::{buff_act::emitter_rend_target, rule::output::RuleOp};
    for portrait in 0..=5 {
        let mut rt = owned_team(4, portrait, 0);
        let release = if portrait >= 5 {
            31130154
        } else if portrait >= 3 {
            31130153
        } else if portrait >= 2 {
            31130152
        } else {
            31130151
        };
        cast(&mut rt, ALEPH, release, ALEPH);
        let mark = if portrait >= 5 {
            31130162
        } else if portrait >= 2 {
            31130161
        } else {
            31130122
        };
        for (target, layers) in [(-901, 3), (-902, 2)] {
            for _ in 0..layers {
                grant(&mut rt, ALEPH, target, mark);
            }
        }
        let pool = TargetPool::from_fight_with_catalog(rt.catalog_data.unwrap(), &rt.fight)
            .runtime_view(&rt.managers);
        let plan = emitter_rend_target::resolve(&rt.managers, &pool, emitter::UID, 5, 5)
            .unwrap_or_else(|| panic!("p{portrait} final attack must find upgraded marks"));
        let rate = if portrait >= 5 {
            2400
        } else if portrait >= 3 {
            1600
        } else {
            800
        };
        assert_eq!(plan.targets(), vec![-901, -902]);
        assert_eq!(
            plan.rate_term(-901).unwrap().rate,
            3 * rate,
            "p{portrait} final attack multiplier"
        );
        assert_eq!(plan.rate_term(-902).unwrap().rate, 2 * rate);
        let ops = plan
            .before_damage_rule_ops()
            .into_iter()
            .chain(plan.after_damage_rule_ops())
            .collect::<Vec<RuleOp>>();
        drain::run_command_group(
            &mut rt.managers,
            &pool,
            &rt.catalog,
            &mut rt.determinism,
            TargetContext::default(),
            ops,
        )
        .unwrap();
        for target in [-901, -902] {
            assert_eq!(
                rt.managers.buff.buff_id_or_type_amount(target, 31130122),
                0,
                "p{portrait} upgraded marks must be cleared"
            );
        }
        assert_eq!(
            rt.managers
                .buff
                .buff_id_or_type_amount(emitter::UID, 31130134),
            0,
            "p{portrait} upgraded application carrier must be cleared"
        );
    }
}
