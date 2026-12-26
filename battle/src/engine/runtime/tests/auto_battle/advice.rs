use super::*;
use crate::Battle;

#[test]
fn advice_is_read_only_and_includes_the_paid_prefix_and_free_play() {
    let battle = Battle::from_runtime(auto_runtime());
    let hand = battle.card_info_push();
    let state = battle.reconnect_state();
    let plans = battle.advise_round();
    assert_eq!(battle.card_info_push(), hand);
    assert_eq!(battle.reconnect_state(), state);
    assert_eq!(plans, battle.advise_round());
    assert!((2..=3).contains(&plans.len()), "{plans:?}");
    assert!(
        plans.iter().all(|plan| plan.steps.len() == 2
            && plan.steps.iter().map(|step| step.cost).sum::<i32>() == 1)
    );
    for target in [-1, -2] {
        assert!(
            plans
                .iter()
                .any(|p| p.steps.iter().any(|s| s.target == target))
        );
    }
}

#[test]
fn advice_skips_cancelled_boards_and_stops_after_a_stale_preview() {
    let battle = Battle::from_runtime(auto_runtime());
    let state = battle.reconnect_state();
    let cancelled = std::cell::Cell::new(true);
    let stale = battle.advise_round_stream(
        || cancelled.get(),
        |_| panic!("a stale board must not publish a preview"),
    );
    assert!(stale.is_empty());

    cancelled.set(false);
    let mut preview = None;
    let stale = battle.advise_round_stream(
        || cancelled.get(),
        |p| {
            preview = Some(p.clone());
            cancelled.set(true);
        },
    );
    assert!(stale.is_empty());
    let preview = preview.expect("the first complete plan should be sent immediately");
    assert!(preview.won || preview.survivors > 0);
    assert_eq!(preview.steps.len(), 2);
    assert_eq!(battle.reconnect_state(), state);
}

#[test]
fn advice_stream_continues_after_publishing_a_verified_plan() {
    let battle = Battle::from_runtime(auto_runtime());
    let mut preview = None;
    let plans = battle.advise_round_stream(|| false, |p| preview = Some(p.clone()));
    let preview = preview.unwrap();
    assert_eq!(preview.next_damage, None);
    assert!(plans.iter().any(|p| {
        let mut published = p.clone();
        published.next_damage = None;
        published.next_sequence.clear();
        published.cycle.clear();
        published == preview
    }));
    assert!(plans.len() >= 2);
    assert_eq!(plans, battle.advise_round());
}

#[test]
fn advice_tracks_dynamic_indices_after_merges() {
    let mut hero = team_hero(10, 3023, 1_000, [30230111, 30230121]);
    hero.skill_group2.push(30230122);
    let mut runtime = team_runtime(
        vec![hero],
        vec![
            hand_card(10, 30230111, false),
            hand_card(10, 30230121, false),
            hand_card(10, 30230111, false),
            hand_card(10, 30230121, false),
        ],
    );
    runtime.round_state.act_point = 3;
    let battle = Battle::from_runtime(runtime);
    let plans = battle.advise_round();
    assert!(
        plans
            .iter()
            .any(|plan| plan.steps.iter().map(|s| s.index).eq([1, 2, 1])
                && plan.steps[2].skill_id == 30230122),
        "{plans:?}"
    );
}

#[test]
fn advice_skips_finished_or_unplayable_hands() {
    let mut runtime = auto_runtime();
    runtime.round_state.is_finish = true;
    assert!(Battle::from_runtime(runtime).advise_round().is_empty());
    let mut runtime = team_runtime(
        vec![team_hero(10, 3023, 1_000, [30230111, 30230121])],
        vec![hand_card(10, 30230111, false)],
    );
    runtime.round_state.act_point = 0;
    assert!(Battle::from_runtime(runtime).advise_round().is_empty());
}

#[test]
fn advice_reports_the_visible_card_and_the_selected_choice_separately() {
    let runtime = team_runtime(
        vec![team_hero(10, 3120, 1_000, [31200111, 312001215])],
        vec![hand_card(10, 312001215, false)],
    );
    let plans = Battle::from_runtime(runtime).advise_round();
    let step = &plans[0].steps[0];
    assert_eq!(step.skill_id, 312001215);
    assert!(matches!(step.choice, Some(31200164 | 31200231)));
}

#[test]
fn advice_replays_the_drake_lorentz_capture_without_changing_authoritative_results() {
    crate::test_support::init_config();
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/drake_lorentz_capture_627.json")).unwrap();
    let mut fight: Fight = serde_json::from_value(fixture["fight"].clone()).unwrap();
    let team = fight.attacker.as_mut().unwrap();
    team.power = Some(99);
    team.skill_infos = crate::engine::fight::team::Team::get_player_skills(team.cloth_id);
    let mut state = runtime(fight);
    state
        .start_round_with_determinism(determinism::RoundDeterminism::with_seed(
            fixture["seed"].as_u64().unwrap(),
        ))
        .unwrap();
    let mut battle = Battle::from_runtime(state);
    let mut count = 0;
    assert!(
        battle
            .advice_profiles()
            .iter()
            .any(|&(tag, n, _)| tag == 114 && n == 4)
    );
    for command in fixture["commands"].as_array().unwrap() {
        if command["event"] == "clothSkill" {
            battle
                .use_cloth_skill(serde_json::from_value(command["request"].clone()).unwrap())
                .unwrap();
            continue;
        }
        battle
            .runtime_mut()
            .managers
            .card
            .resync_hand(serde_json::from_value(command["handBefore"]["cards"].clone()).unwrap());
        let mut control = battle.clone();
        let hand = battle.card_info_push();
        let start = std::time::Instant::now();
        let mut first_elapsed = None;
        let mut alternatives = None;
        let plans = battle.advise_cycle_stream(
            true,
            || false,
            |p| {
                first_elapsed = Some(start.elapsed());
                assert!(p.won || p.survivors > 0);
                assert!(!p.steps.is_empty());
            },
            |plans| {
                alternatives = Some(start.elapsed());
                assert!(!plans.is_empty());
            },
        );
        eprintln!(
            "alternatives={:?} depths={:?}",
            alternatives,
            plans.iter().map(|p| p.cycle.len() + 1).collect::<Vec<_>>()
        );
        eprintln!(
            "capture R{} first={:?} total={:?} plans={}",
            battle.current_round(),
            first_elapsed.expect("the live team has at least one viable sequence"),
            start.elapsed(),
            plans.len()
        );
        assert!(!plans.is_empty() && plans.len() <= 3);
        assert_eq!(battle.card_info_push(), hand);
        for plan in &plans {
            assert!(plan.steps.iter().map(|s| s.cost).sum::<i32>() <= hand.act_point.unwrap());
            assert!(
                plan.steps
                    .iter()
                    .all(|s| s.skill_id != 31390134 || s.choice.is_some())
            );
            assert!(plan.cycle.len() <= 3);
            assert_eq!(plan.cycle.first().map(|r| r.damage), plan.next_damage);
            assert!(
                plan.cycle
                    .iter()
                    .all(|r| r.cycle.is_empty() && !r.steps.is_empty())
            );
            assert_eq!(!plan.next_sequence.is_empty(), plan.next_damage.is_some());
            if plan.next_damage.is_some()
                && plan.steps.iter().any(|s| {
                    s.choice_uid.is_some() && matches!(s.choice, Some(31390117..=31390119))
                })
            {
                let spells = &plan.next_sequence;
                let first = spells
                    .iter()
                    .position(|(_, id)| matches!(id, 31390117..=31390119))
                    .expect("printed Butterfly volley should be played");
                assert!(first > 0);
                assert!(
                    spells[..first]
                        .iter()
                        .any(|(_, id)| battle.runtime().catalog.is_attack(*id))
                );
                assert!(
                    spells[first..]
                        .iter()
                        .all(|(_, id)| matches!(id, 31390117..=31390119))
                );
                assert!(spells.len() - first >= 5);
            }
            let mut record = false;
            for step in plan.steps.iter().filter(|s| s.move_to.is_none()) {
                if step.skill_id == 31390134 {
                    assert!(step.choice_uid.is_some());
                    assert!(plan.next_precasts >= 5);
                }
                if matches!(step.skill_id, 31390117..=31390119) {
                    record = true;
                } else if battle.runtime().catalog.is_attack(step.skill_id) {
                    assert!(!record, "damage source after butterfly record: {plan:?}");
                }
            }
            eprintln!(
                "  damage={} next={:?} ults={} precasts={} moves={} print={:?}",
                plan.damage,
                plan.next_damage,
                plan.next_ultimates.len(),
                plan.next_precasts,
                plan.steps.iter().filter(|s| s.move_to.is_some()).count(),
                plan.steps.iter().find_map(|s| s.choice_uid.and(s.choice))
            );
            assert!(plan.damage > 0 || !plan.next_ultimates.is_empty() || plan.next_precasts > 0);
        }
        let request: BeginRoundRequest =
            serde_json::from_value(command["request"].clone()).unwrap();
        let actual = crate::dungeon::begin_round_candidate(&mut battle, request.clone()).unwrap();
        let expected = crate::dungeon::begin_round_candidate(&mut control, request).unwrap();
        assert_eq!(actual, expected);
        count += 1;
    }
    assert_eq!(count, 4);
}

#[test]
fn advice_one_ap_move_and_merge_deals_the_next_ultimate() {
    let mut hero = team_hero(10, 3023, 1_000, [30230111, 30230121]);
    hero.ex_point = Some(3);
    hero.ex_point_max = Some(5);
    hero.ex_skill = Some(30230131);
    hero.skill_group1.push(30230112);
    // Version 7 grants a lone hero four slots. Merging the two A cards
    // creates exactly one vacancy, filled by the ultimate before a normal draw.
    let runtime = team_runtime_against(
        vec![hero],
        vec![enemy(-1, 1_000_000)],
        [30230111, 30230121, 30230111, 30230121]
            .into_iter()
            .map(|id| hand_card(10, id, false))
            .collect(),
    );
    assert_eq!(runtime.round_state.act_point, 1);
    let battle = Battle::from_runtime(runtime);
    let plans = battle.advise_round();
    let plan = plans
        .iter()
        .find(|p| p.steps.len() == 1 && p.steps[0].move_to.is_some())
        .unwrap_or_else(|| panic!("missing move-only alternative: {plans:?}"));
    let step = &plan.steps[0];
    assert_eq!(step.cost, 1);
    assert_eq!(plan.next_moxie, vec![(10, 3, 5)]);
    assert_eq!(plan.next_ultimates, vec![10]);

    // Replay the exact recommended move, with no card casts and no auto mode.
    let mut next = battle.clone();
    crate::dungeon::begin_round_candidate(
        &mut next,
        BeginRoundRequest {
            opers: vec![BeginRoundOper {
                oper_type: Some(CardOpType::MoveCard.id()),
                param1: Some(step.index as i32),
                param2: Some(step.move_to.unwrap() as i32),
                ..Default::default()
            }],
            auto_oper: Some(false),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(battle.runtime().managers.ex_point.get(10), 3);
    assert_eq!(next.runtime().managers.ex_point.get(10), 5);
    let cards = next.card_info_push().card_group;
    for skill in [30230112, 30230131] {
        assert_eq!(
            cards
                .iter()
                .filter(|c| c.uid == Some(10) && c.skill_id == Some(skill))
                .count(),
            1,
            "expected one copy of {skill} after the move"
        );
    }
}

#[test]
fn advice_two_moves_recompute_slots_and_reach_five() {
    let mut hero = team_hero(10, 3023, 1_000, [30230111, 30230121]);
    hero.ex_point = Some(2);
    hero.ex_point_max = Some(5);
    hero.ex_skill = Some(30230131);
    hero.skill_group1.push(30230112);
    let mut state = team_runtime_against(
        vec![hero],
        vec![enemy(-1, 1_000_000)],
        [30230111, 30230121, 30230111, 30230121]
            .into_iter()
            .map(|id| hand_card(10, id, false))
            .collect(),
    );
    state.round_state.act_point = 2;
    let battle = Battle::from_runtime(state);
    let plans = battle.advise_round();
    let line = plans
        .iter()
        .find(|p| p.steps.len() == 2 && p.steps.iter().all(|s| s.move_to.is_some()))
        .unwrap_or_else(|| panic!("no double move: {plans:?}"));
    let mut next = battle.clone();
    let ops = line
        .steps
        .iter()
        .map(|s| BeginRoundOper {
            oper_type: Some(CardOpType::MoveCard.id()),
            param1: Some(s.index as i32),
            param2: Some(s.move_to.unwrap() as i32),
            ..Default::default()
        })
        .collect();
    crate::dungeon::begin_round_candidate(
        &mut next,
        BeginRoundRequest {
            opers: ops,
            auto_oper: Some(false),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(battle.runtime().managers.ex_point.get(10), 2);
    assert_eq!(next.runtime().managers.ex_point.get(10), 5);
    assert!(
        next.card_info_push()
            .card_group
            .iter()
            .any(|c| c.skill_id == Some(30230131))
    );
    assert_eq!(line.next_ultimates, vec![10]);
    assert_eq!(line.next_moxie, vec![(10, 2, 5)]);
}

fn tuning_board(power: i32, cloth: i32) -> BattleRuntime {
    let mut hero = team_hero(10, 3023, 1_000, [30230111, 30230121]);
    hero.skill_group1.push(30230112);
    hero.skill_group2.push(30230122);
    let mut b = team_runtime_against(
        vec![hero],
        vec![enemy(-1, 1_000_000)],
        vec![
            hand_card(10, 30230121, false),
            hand_card(10, 30230111, false),
        ],
    );
    let team = b.fight.attacker.as_mut().unwrap();
    team.cloth_id = Some(cloth);
    team.skill_infos = crate::engine::fight::team::Team::get_player_skills(Some(cloth));
    b.managers.catalog().extend_skill_roots(
        &mut b.catalog,
        team.skill_infos.iter().filter_map(|s| s.skill_id),
        [],
    );
    team.power = Some(power);
    b.round_state.power = power;
    b
}

#[test]
fn advice_tuning_refund_before_selecting_uses_new_slots_and_real_power() {
    let battle = Battle::from_runtime(tuning_board(34, 6));
    let hand = battle.card_info_push();
    let plans = battle.advise_round();
    let line = plans
        .iter()
        .find(|p| p.tuning.len() == 2)
        .unwrap_or_else(|| panic!("missing tuning pair {plans:?}"));
    assert_eq!(line.tuning[0].removed, Some((10, 30230121)));
    let mut replay = battle.clone();
    for (a, (id, to, from, power)) in line
        .tuning
        .iter()
        .zip([(30010502, 0, 34, 44), (30010501, 10, 44, 4)])
    {
        assert_eq!(
            (a.skill_id, a.target, a.before, a.after),
            (id, to, from, power)
        );
        replay
            .use_cloth_skill(sonettobuf::UseClothSkillRequest {
                skill_id: Some(id),
                from_id: Some(0),
                to_id: Some(to),
                r#type: Some(0),
            })
            .unwrap();
        assert_eq!(replay.runtime().round_state.power, power);
    }
    let cards = replay.card_info_push().card_group;
    assert_eq!(cards.len(), line.hand_size);
    assert_eq!(
        cards[line.steps[0].index - 1].skill_id,
        Some(line.steps[0].skill_id)
    );
    assert_eq!(battle.card_info_push(), hand);
    assert_eq!(battle.runtime().round_state.power, 34);
    assert!(
        battle
            .advise_cycle_stream(false, || false, |_| {}, |_| {})
            .iter()
            .all(|p| p.tuning.is_empty() && p.cycle.iter().all(|r| r.tuning.is_empty()))
    );
}

#[test]
fn advice_respects_tuning_cost_and_cooldowns() {
    let mut runtime = tuning_board(29, 6);
    let select = |p: &crate::RoundAdvice| p.tuning.iter().any(|a| a.skill_id == 30010501);
    assert!(
        !Battle::from_runtime(runtime.clone())
            .advise_round()
            .iter()
            .any(select)
    );
    runtime.round_state.power = 99;
    for info in &mut runtime.fight.attacker.as_mut().unwrap().skill_infos {
        info.cd = Some(1)
    }
    assert!(
        Battle::from_runtime(runtime)
            .advise_round()
            .iter()
            .all(|p| p.tuning.is_empty())
    );
}

#[test]
fn advice_universal_card_is_a_free_upgrade_and_survives_live_refresh() {
    let battle = Battle::from_runtime(tuning_board(99, 1));
    let plans = battle.advise_round();
    let line = plans
        .iter()
        .find(|p| p.tuning.iter().any(|s| s.skill_id == 30010201))
        .unwrap_or_else(|| panic!("missing universal: {plans:?}"));
    assert_eq!(line.steps[0].skill_id, 30000001);
    assert_eq!(line.steps[0].cost, 0);
    assert!(line.steps[0].move_to.is_some());
    let mut refreshed = battle.clone();
    refreshed
        .use_cloth_skill(sonettobuf::UseClothSkillRequest {
            skill_id: Some(30010201),
            from_id: Some(0),
            to_id: Some(0),
            r#type: Some(0),
        })
        .unwrap();
    assert!(
        refreshed
            .advise_round()
            .iter()
            .any(|p| p.tuning.is_empty() && p.steps[0].skill_id == 30000001)
    );
}

#[test]
fn advice_can_cancel_immediately_after_alternatives() {
    let battle = Battle::from_runtime(auto_runtime());
    let stop = std::cell::Cell::new(false);
    let plans = battle.advise_cycle_stream(
        true,
        || stop.get(),
        |_| {},
        |p| {
            assert!(!p.is_empty());
            stop.set(true);
        },
    );
    assert!(stop.get() && plans.is_empty());
}

#[test]
fn advice_presets_follow_living_members_and_activated_facets() {
    let make = |model, stone, rank| {
        let mut hero = team_hero(11, model, 1000, [model * 10000 + 111, model * 10000 + 121]);
        hero.destiny_stone = Some(stone);
        hero.destiny_rank = Some(rank);
        Battle::from_runtime(team_runtime(
            vec![team_hero(10, 3134, 1000, [31340111, 31340121]), hero],
            vec![],
        ))
    };
    assert!(make(3081, 308101, 0).advice_profiles().is_empty());
    assert!(
        make(3081, 308101, 1)
            .advice_profiles()
            .iter()
            .any(|v| v.0 == 114 && v.1 == 2)
    );
    let hybrid = Battle::from_runtime(team_runtime(
        vec![
            team_hero(10, 3134, 1000, [31340111, 31340121]),
            team_hero(11, 3127, 1000, [31270111, 31270121]),
            team_hero(12, 3114, 1000, [31140111, 31140121]),
            team_hero(13, 3121, 1000, [31210111, 31210121]),
        ],
        vec![],
    ));
    let profiles = hybrid.advice_profiles();
    assert!(
        profiles.iter().any(|v| v.0 == 108) && profiles.iter().any(|v| v.0 == 114),
        "{profiles:?}"
    );
}

#[test]
fn advice_electric_candidates_supply_charge_first() {
    let b = team_runtime(
        vec![
            team_hero(10, 3086, 1000, [30860111, 30860121]),
            team_hero(11, 3143, 1000, [31430111, 31430121]),
        ],
        vec![
            hand_card(10, 30860111, false),
            hand_card(11, 31430111, false),
        ],
    );
    let battle = Battle::from_runtime(b);
    assert_eq!(battle.advice_profiles(), vec![(112, 2, 0)]);
    let selected = battle.runtime().plan_with_mode(
        &AutoRoundRequest::default(),
        crate::engine::auto_battle::PlanMode::Preset(112),
    );
    assert_eq!(selected.opers.first().and_then(|a| a.param1), Some(2));
}

#[test]
fn advice_qte_uses_the_dedicated_entry_and_skill_planner_without_consuming_points() {
    crate::test_support::init_config();
    let f: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/mane_qte_622.json")).unwrap();
    let mut battle =
        Battle::from_runtime(runtime(serde_json::from_value(f["fight"].clone()).unwrap()));
    let profiles = battle.advice_profiles();
    assert!(
        profiles.iter().any(|v| v.0 == 132 && v.1 == 2 && v.2 == 14),
        "{profiles:?}"
    );
    assert_eq!(battle.advice_qte().unwrap().r#type, Some(12));
    battle.enter_qte_round().unwrap();
    let before = battle.reconnect_state();
    let step = battle.advice_qte().unwrap();
    assert_eq!(step.r#type, Some(11));
    assert!(step.from_id.is_some() && step.to_id.is_some());
    assert_eq!(before, battle.reconnect_state());
}

mod teams;
