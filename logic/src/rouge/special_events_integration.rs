//! Real manager requests over synthetic, account-free story fixtures. These
//! verify persistent choices/costs and phase boundaries, not official spawn odds.

use super::special_events::{
    AACHEN_ROSE, ANCIENT_CHALICE, CHALICE_DISCOVERY, CHALICE_ENTRUST, LITTLE_CONCH,
};
use super::*;
use crate::rouge::original_tests::{init_config, insert_hero, test_db};

#[tokio::test]
async fn tea_break_resolves_the_captured_menu_and_battle() {
    let (db, manager) = started().await;
    let initial = fixture_event(&db, 106135, 100, 20, false).await;
    assert_eq!(menu(&map_info(&initial), initial.node_id), vec![10613501, 10613502]);
    assert!(manager.choice_event(&db, 1, initial.layer_id, initial.node_id, 106135, 10613514).await.is_err());
    let map = manager.choice_event(&db, 1, initial.layer_id, initial.node_id, 106135, 10613501).await.unwrap();
    assert_eq!(event_for(&map, initial.node_id), 1061351);
    assert_eq!(menu(&map, initial.node_id), vec![10613511, 10613512, 10613513, 10613514]);
    assert_eq!(run(&db).await.power, 30);
    assert!(manager.choice_event(&db, 1, initial.layer_id, initial.node_id, 106135, 10613501).await.is_err());
    let map = manager.choice_event(&db, 1, initial.layer_id, initial.node_id, 1061351, 10613514).await.unwrap();
    assert_eq!(event_for(&map, initial.node_id), 101911);
    assert_eq!(config::configs::get().rouge_fight_episode(101911), Some(2902411));
    assert_eq!(item_count(&run(&db).await, special_events::TEA_PIPE), 0);
    let mut completed = run(&db).await;
    flow::special_battle_victory(&mut completed, 101911).unwrap();
    assert_eq!(item_count(&completed, special_events::TEA_PIPE), 1);
    flow::special_battle_victory(&mut completed, 101911).unwrap();
    assert_eq!(item_count(&completed, special_events::TEA_PIPE), 1);
}

#[tokio::test]
async fn glider_attack_enters_the_linked_battle_and_repairs_only_the_current_old_node() {
    let (db, manager) = started().await;
    let initial = fixture_event(&db, 106139, 100, 20, false).await;
    let map = manager.choice_event(&db, 1, initial.layer_id, initial.node_id, 106139, 10613901)
        .await.unwrap();
    assert_eq!(event_for(&map, initial.node_id), 101915);
    assert_eq!(config::configs::get().rouge_fight_episode(101915), Some(2902415));
    assert_eq!(battle_reward_pipeline(101915, false), Some(("12#1015".into(), 0)));
    let after = run(&db).await;
    assert_eq!(after.coin, initial.coin, "nothing is granted before victory");
    assert!(!json_ids(&after.finished).contains(&initial.node_id));
    manager.original_info(&db, 1).await.unwrap();
    assert_eq!(event_for(&map_info(&run(&db).await), initial.node_id), 101915);

    // The old placeholder already saved this selected choice as finished.
    // Reopening the same node should recover it without a cost or reward.
    let old = fixture_event(&db, 106139, 100, 20, false).await;
    sqlx::query("UPDATE user_rouge_run SET choices = ?, finished = ? WHERE user_id = 1 AND season = 1")
        .bind(serde_json::json!({old.node_id.to_string(): 10613901}).to_string())
        .bind(serde_json::json!([old.node_id]).to_string())
        .execute(&db).await.unwrap();
    manager.original_info(&db, 1).await.unwrap();
    let recovered = run(&db).await;
    assert_eq!(event_for(&map_info(&recovered), old.node_id), 101915);
    assert_eq!((recovered.coin, recovered.power), (100, 20));
    assert!(!json_ids(&recovered.finished).contains(&old.node_id));
    manager.original_info(&db, 1).await.unwrap();
    let repeated = run(&db).await;
    assert_eq!((repeated.graph, repeated.choices, repeated.finished),
        (recovered.graph, recovered.choices, recovered.finished));
}

#[tokio::test]
async fn glider_reward_has_choices_with_fresh_and_legacy_unlock_snapshots() {
    let (db, _) = started().await;
    let initial = fixture_event(&db, 106139, 100, 20, false).await;
    let tables = config::configs::get();
    for unlocks in [None, Some(vec![]), Some(vec![401])] {
        let mut current = initial.clone();
        let mut details = flow::details(&current);
        details.collection_pool_version = i32::from(unlocks.is_some());
        details.outside_genius = unlocks;
        current.details = serde_json::to_string(&details).unwrap();
        current.bag = serde_json::to_string(&bag::RunBag {
            rows: 8, cols: 8, items: vec![], uid_counter: 0,
        }).unwrap();
        for seed in 0..32 {
            current.seed = seed;
            let drop = drop_state(&current, 1015, tables)
                .expect("the captured battle must not leave the node stuck at a missing reward");
            assert_eq!((drop.offers.len(), drop.select_count), (4, 1));
        }
    }
}

#[tokio::test]
async fn tea_break_costs_and_rewards_commit_once() {
    for (choice, expected_power, expected_life) in [(10613511, 30, 500), (10613512, 10, 1000)] {
        let (db, manager) = started().await;
        let initial = fixture_event(&db, 106135, 100, 20, false).await;
        manager.choice_event(&db, 1, initial.layer_id, initial.node_id, 106135, 10613501).await.unwrap();
        manager.choice_event(&db, 1, initial.layer_id, initial.node_id, 1061351, choice).await.unwrap();
        let after = run(&db).await;
        assert_eq!(after.power, expected_power);
        assert_eq!(persisted_team(&after).unwrap().hero_life_list[0].life, Some(expected_life));
        assert_eq!(item_count(&after, special_events::TEA_PIPE), 1);
        assert!(manager.choice_event(&db, 1, initial.layer_id, initial.node_id, 1061351, choice).await.is_err());
        manager.original_info(&db, 1).await.unwrap();
        assert_eq!(item_count(&run(&db).await, special_events::TEA_PIPE), 1);
    }
}

#[tokio::test]
async fn crates_advance_through_choices_and_charge_each_cost_once() {
    let (db, manager) = started().await;
    let initial = fixture_event(&db, 106109, 100, 20, false).await;
    assert_eq!(menu(&map_info(&initial), initial.node_id), vec![10610901, 10610902]);
    let map = manager.choice_event(&db, 1, initial.layer_id, initial.node_id, 106109, 10610901).await.unwrap();
    assert_eq!(event_for(&map, initial.node_id), 1061091);
    assert_eq!(menu(&map, initial.node_id), vec![10610911, 10610912]);
    assert_eq!(persisted_team(&run(&db).await).unwrap().hero_life_list[0].life, Some(850));
    let map = manager.choice_event(&db, 1, initial.layer_id, initial.node_id, 1061091, 10610911).await.unwrap();
    assert_eq!(event_for(&map, initial.node_id), 1061092);
    assert_eq!(menu(&map, initial.node_id), vec![10610921, 10610922]);
    assert_eq!(persisted_team(&run(&db).await).unwrap().hero_life_list[0].life, Some(595));
    manager.choice_event(&db, 1, initial.layer_id, initial.node_id, 1061092, 10610921).await.unwrap();
    assert_eq!(persisted_team(&run(&db).await).unwrap().hero_life_list[0].life, Some(238));
}

#[tokio::test]
async fn legacy_tea_choice_resumes_without_granting_power_twice() {
    let (db, manager) = started().await;
    let current = fixture_event(&db, 106135, 100, 30, false).await;
    let choices = serde_json::json!({ current.node_id.to_string(): 10613501 });
    sqlx::query("UPDATE user_rouge_run SET choices = ?, finished = ?, battle_interactive = '1#10613501', interactive_index = -1 WHERE user_id = 1 AND season = 1")
        .bind(choices.to_string()).bind(serde_json::json!([current.node_id]).to_string())
        .execute(&db).await.unwrap();
    manager.original_info(&db, 1).await.unwrap();
    let resumed = run(&db).await;
    assert_eq!(resumed.power, 30);
    assert_eq!(event_for(&map_info(&resumed), current.node_id), 1061351);
    assert_eq!(menu(&map_info(&resumed), current.node_id), vec![10613511, 10613512, 10613513, 10613514]);
    manager.original_info(&db, 1).await.unwrap();
    assert_eq!(run(&db).await.power, 30);
}

#[tokio::test]
async fn stormtail_trade_preserves_item_and_returns_it_with_a_copy() {
    let (db, manager) = started().await;
    let initial = fixture_event(&db, 106144, 100, 20, false).await;
    ensure_future_discovery_slot(&db, initial.node_id).await;
    let mut bag: bag::RunBag = serde_json::from_str(&initial.bag).unwrap();
    let item = bag.add(8110021).unwrap();
    sqlx::query("UPDATE user_rouge_run SET bag = ? WHERE user_id = 1 AND season = 1")
        .bind(serde_json::to_string(&bag).unwrap()).execute(&db).await.unwrap();
    let map = manager.choice_event(&db, 1, initial.layer_id, initial.node_id, 106144, 10614401).await.unwrap();
    assert_eq!(map.cur_interactive.as_deref(), Some("9#1"));
    manager.select_lost_collection(&db, 1, &[item.uid]).await.unwrap();
    let after_loss = run(&db).await;
    assert_eq!(item_count(&after_loss, 8110021), 0);
    let placement = flow::details(&after_loss).special_events.placements.into_iter()
        .find(|placement| placement.effect_id == 10614401).unwrap();
    let graph: map::LayerMap = serde_json::from_str(&after_loss.graph).unwrap();
    let next = graph.node(placement.node_id).unwrap();
    sqlx::query("UPDATE user_rouge_run SET node_id = ?, stage = ? WHERE user_id = 1 AND season = 1")
        .bind(next.node_id).bind(next.stage).execute(&db).await.unwrap();
    manager.original_info(&db, 1).await.unwrap();
    manager.choice_event(&db, 1, after_loss.layer_id, next.node_id, 1061441, 10614411).await.unwrap();
    let after_return = run(&db).await;
    assert_eq!(item_count(&after_return, 8110021), 2);
    let returned: bag::RunBag = serde_json::from_str(&after_return.bag).unwrap();
    assert!(returned.items.iter().any(|returned| returned.uid == item.uid));
    assert!(manager.choice_event(&db, 1, after_loss.layer_id, next.node_id, 1061441, 10614411).await.is_err());
}

#[tokio::test]
async fn starry_sky_grants_power_limit_and_changes_future_dangers() {
    let (db, manager) = started().await;
    let initial = fixture_event(&db, 1061381, 100, 50, false).await;
    manager.choice_event(&db, 1, initial.layer_id, initial.node_id, 1061381, 10613812).await.unwrap();
    let after = run(&db).await;
    assert_eq!(after.power_limit, 85);
    let graph: map::LayerMap = serde_json::from_str(&after.graph).unwrap();
    let reachable = special_events::descendants(&graph, initial.node_id).unwrap();
    for node in graph.nodes.iter().filter(|node| reachable.contains(&node.node_id) && node.node_type == 2) {
        assert!((102400..103000).contains(&node.event_id));
        assert!(config::configs::get().rouge_fight_episode(node.event_id).is_some());
    }
}

#[tokio::test]
async fn bank_deposit_creates_followup_and_returns_principal() {
    let (db, manager) = started().await;
    let initial = fixture_event(&db, 106145, 200, 20, false).await;
    ensure_future_discovery_slot(&db, initial.node_id).await;
    manager.choice_event(&db, 1, initial.layer_id, initial.node_id, 106145, 10614502).await.unwrap();
    let deposited = run(&db).await;
    assert_eq!(deposited.coin, 50);
    let placement = flow::details(&deposited).special_events.placements.into_iter()
        .find(|placement| placement.effect_id == 10614502).unwrap();
    let graph: map::LayerMap = serde_json::from_str(&deposited.graph).unwrap();
    let next = graph.node(placement.node_id).unwrap();
    assert_eq!(next.event_id, 1061452);
    sqlx::query("UPDATE user_rouge_run SET node_id = ?, stage = ? WHERE user_id = 1 AND season = 1")
        .bind(next.node_id).bind(next.stage).execute(&db).await.unwrap();
    manager.choice_event(&db, 1, initial.layer_id, next.node_id, 1061452, 10614522).await.unwrap();
    assert_eq!(run(&db).await.coin, 200);
}

#[tokio::test]
async fn upstream_ending_exchange_consumes_old_key_and_grants_new_one() {
    let (db, manager) = started().await;
    let current = fixture_event(&db, 106154, 100, 20, false).await;
    let mut bag: bag::RunBag = serde_json::from_str(&current.bag).unwrap();
    bag.add(ANCIENT_CHALICE).unwrap();
    sqlx::query("UPDATE user_rouge_run SET bag = ? WHERE user_id = 1 AND season = 1")
        .bind(serde_json::to_string(&bag).unwrap()).execute(&db).await.unwrap();
    manager.choice_event(&db, 1, current.layer_id, current.node_id, 106154, 10615401).await.unwrap();
    let after = run(&db).await;
    assert_eq!(item_count(&after, ANCIENT_CHALICE), 0);
    assert_eq!(item_count(&after, 8180502), 1);
    assert!(manager.choice_event(&db, 1, current.layer_id, current.node_id, 106154, 10615401).await.is_err());
}

#[tokio::test]
async fn refuse_bin_uses_one_visible_choice_and_persists_both_outcomes() {
    for fight in [false, true] {
        let (db, manager) = started().await;
        let current = fixture_event(&db, 106115, 100, 20, false).await;
        let seed = (0..1000).find(|seed| flow::trash_fight(*seed, current.node_id, 106115, 10611501) == fight).unwrap();
        sqlx::query("UPDATE user_rouge_run SET seed = ? WHERE user_id = 1 AND season = 1")
            .bind(seed).execute(&db).await.unwrap();
        assert_eq!(menu(&map_info(&run(&db).await), current.node_id), vec![10611501, 10611502]);
        let map = manager.choice_event(&db, 1, current.layer_id, current.node_id, 106115, 10611501).await.unwrap();
        assert_eq!(event_for(&map, current.node_id), if fight { 101902 } else { 1061151 });
        let after = run(&db).await;
        assert_eq!(after.coin, if fight { 100 } else { 120 });
        manager.original_info(&db, 1).await.unwrap();
        let resumed = run(&db).await;
        assert_eq!(event_for(&map_info(&resumed), current.node_id), if fight { 101902 } else { 1061151 });
        assert_eq!(resumed.coin, after.coin);
    }
}

#[tokio::test]
async fn wax_wings_grants_the_described_relic_and_converts_future_paths() {
    let (db, manager) = started().await;
    let initial = fixture_event(&db, 106142, 100, 20, false).await;
    manager.choice_event(&db, 1, initial.layer_id, initial.node_id, 106142, 10614203).await.unwrap();
    let after = run(&db).await;
    assert_eq!(item_count(&after, 8230714), 1);
    let graph: map::LayerMap = serde_json::from_str(&after.graph).unwrap();
    let reachable = special_events::descendants(&graph, initial.node_id).unwrap();
    assert!(graph.nodes.iter().any(|node| reachable.contains(&node.node_id) && node.node_type == 6));
    for node in graph.nodes.iter().filter(|node| reachable.contains(&node.node_id)
        && !matches!(node.node_type, 3 | 4)
        && !special_events::is_scripted(config::configs::get(), node.event_id)) {
        assert_eq!(node.node_type, 6);
    }
}

#[tokio::test]
async fn unsupported_choices_finish_without_costs_or_interactions() {
    for (event, choice) in [
        (106111, 10611101), (106120, 10612001), (106121, 10612101),
        (106124, 10612401), (106124, 10612402), (106124, 10612403),
        (106143, 10614301),
    ] {
        let (db, manager) = started().await;
        let initial = fixture_event(&db, event, 100, 20, false).await;
        // The original unlocks still apply: the shop/storage choices require
        // an eligible collection, and the third Stolen Goods choice 10 heroes.
        let mut bag: bag::RunBag = serde_json::from_str(&initial.bag).unwrap();
        bag.add(8110021).unwrap();
        let mut team = persisted_team(&initial).unwrap();
        if choice == 10612403 {
            let template = team.hero_life_list[0].clone();
            for id in 3004..3013 {
                let mut hero = template.clone();
                hero.hero_id = Some(id);
                team.hero_life_list.push(hero);
            }
        }
        sqlx::query("UPDATE user_rouge_run SET bag = ?, team = ? WHERE user_id = 1 AND season = 1")
            .bind(serde_json::to_string(&bag).unwrap())
            .bind(serde_json::to_string(&team).unwrap())
            .execute(&db).await.unwrap();
        let before = run(&db).await;
        let graph: map::LayerMap = serde_json::from_str(&before.graph).unwrap();
        let next_node = graph.node(before.node_id).unwrap().next[0];

        let map = manager.choice_event(&db, 1, before.layer_id, before.node_id, event, choice)
            .await.unwrap();
        assert!(map.cur_interactive.is_none(), "choice {choice}");
        assert!(map.interactive_json.is_none(), "choice {choice}");
        assert_eq!(event_for(&map, before.node_id), event);
        let node = map.layer_info.as_ref().unwrap().node_info.iter()
            .find(|node| node.node_id == Some(before.node_id)).unwrap();
        let data: serde_json::Value = serde_json::from_str(node.event_data.as_deref().unwrap()).unwrap();
        assert_eq!(data["state"], 2);
        assert_eq!(data["choiceSelect"], choice);
        let after = run(&db).await;
        assert_eq!((&after.bag, &after.team, &after.graph), (&before.bag, &before.team, &before.graph));
        assert_eq!((after.coin, after.power, after.power_limit, after.team_exp),
            (before.coin, before.power, before.power_limit, before.team_exp));
        assert!(node_is_resolved(&after, graph.node(before.node_id).unwrap()));
        assert!(manager.choice_event(&db, 1, before.layer_id, before.node_id, event, choice)
            .await.is_err());

        // Reopening the run keeps the choice resolved and allows the next step.
        manager.original_info(&db, 1).await.unwrap();
        let resumed = run(&db).await;
        assert_eq!(resumed.choices, after.choices);
        assert_eq!((&resumed.bag, resumed.coin, resumed.power), (&after.bag, after.coin, after.power));
        manager.round_move(&db, 1, before.layer_id, next_node).await.unwrap();
        assert_eq!(run(&db).await.node_id, next_node);
    }
}

#[tokio::test]
async fn unsupported_placeholder_keeps_existing_unlock_validation() {
    let (db, manager) = started().await;
    let initial = fixture_event(&db, 106143, 100, 20, false).await;
    let mut bag: bag::RunBag = serde_json::from_str(&initial.bag).unwrap();
    bag.items.clear();
    sqlx::query("UPDATE user_rouge_run SET bag = ? WHERE user_id = 1 AND season = 1")
        .bind(serde_json::to_string(&bag).unwrap()).execute(&db).await.unwrap();
    let before = run(&db).await;
    assert!(manager.choice_event(&db, 1, before.layer_id, before.node_id, 106143, 10614301)
        .await.is_err());
    let after = run(&db).await;
    assert_eq!(after.choices, before.choices);
    assert_eq!(after.bag, before.bag);
}

/// Exercise every exported discovery menu through the real manager, with
/// plentiful resources and a fresh, connected map for each individual choice.
/// Fountain phases and the Stormtail return include their prerequisite state.
#[tokio::test]
async fn discovery_menus_accept_available_choices_and_continue() {
    let (db, manager) = started().await;
    let baseline = run(&db).await;
    let tables = config::configs::get();
    let mut events: Vec<i32> = tables.rouge_choice_event.iter().map(|row| row.id)
        .filter(|id| (106102..=106154).contains(id) || (1061020..=1061549).contains(id))
        .collect();
    events.sort_unstable();
    let mut checked = 0;
    let mut failures = Vec::new();

    for event in events {
        let configured_menu: Vec<i32> = tables.rouge_choices_for_event(event).into_iter()
            .filter(|choice| choice.version.is_empty()).map(|choice| choice.id).collect();
        if configured_menu.is_empty() {
            failures.push(format!("event {event}: empty menu"));
            continue;
        }
        for choice_id in configured_menu {
            sqlx::query("UPDATE user_rouge_run SET graph = ?, details = ?, bag = ?, team = ?, middle_state = ?, seed = ?, team_exp = 0 WHERE user_id = 1 AND season = 1")
                .bind(&baseline.graph).bind(&baseline.details).bind(&baseline.bag)
                .bind(&baseline.team).bind(&baseline.middle_state).bind(baseline.seed)
                .execute(&db).await.unwrap();
            let initial = fixture_event(&db, event, 10_000, 60, false).await;
            ensure_future_discovery_slot(&db, initial.node_id).await;
            let mut bag: bag::RunBag = serde_json::from_str(&initial.bag).unwrap();
            for item in [8110021, 8110021, 8110021, 8110021, 8110021,
                8230037, 8120208, 8330816, 8320025, 8320907] {
                bag.add(item).unwrap();
            }
            let mut detail = flow::details(&initial);
            if matches!(event, 1061131 | 1061132) {
                let source = special_events::FountainSource {
                    run_seed: initial.seed as u64, layer_id: initial.layer_id, node_id: initial.node_id,
                };
                special_events::resolve_fountain(&mut detail.special_events, source, 106113, 10611301, 10_000).unwrap();
                if event == 1061132 {
                    special_events::resolve_fountain(&mut detail.special_events, source, 1061131, 10611311, 10_000).unwrap();
                }
            }
            if event == 1061441 {
                let stored = bag.add(8110021).unwrap();
                bag.items.retain(|item| item.uid != stored.uid);
                let source = special_events::EffectSource {
                    layer_id: initial.layer_id, node_id: initial.node_id - 1, origin_id: 10614401,
                };
                detail.special_events.trade_items.insert(special_events::trade_key(source), stored);
                detail.special_events.placements.push(special_events::Placement {
                    source, effect_id: 10614401, layer_id: initial.layer_id,
                    node_id: initial.node_id, previous_event: 106103, event_id: 1061441,
                });
            }
            let mut team = persisted_team(&initial).unwrap();
            let template = team.hero_life_list[0].clone();
            for id in 3004..3013 {
                let mut hero = template.clone();
                hero.hero_id = Some(id);
                team.hero_life_list.push(hero);
            }
            if choice_id == 10610202 {
                team.hero_life_list[0].life = Some(0);
            }
            sqlx::query("UPDATE user_rouge_run SET bag = ?, team = ?, details = ? WHERE user_id = 1 AND season = 1")
                .bind(serde_json::to_string(&bag).unwrap())
                .bind(serde_json::to_string(&team).unwrap())
                .bind(serde_json::to_string(&detail).unwrap()).execute(&db).await.unwrap();
            let mut before = run(&db).await;
            if event == 106102 && matches!(choice_id, 10610204 | 10610205) {
                // The two supply options are alternatives. Exercise each in
                // a run whose stable draw actually advertises that choice.
                let seed = (0_i64..1000).find(|seed| {
                    let mut candidate = before.clone();
                    candidate.seed = *seed;
                    choices_for_node(tables, &candidate, candidate.node_id, event)
                        .iter().any(|choice| choice.id == choice_id)
                }).unwrap();
                sqlx::query("UPDATE user_rouge_run SET seed = ? WHERE user_id = 1 AND season = 1")
                    .bind(seed).execute(&db).await.unwrap();
                before.seed = seed;
            }
            let choice = tables.rouge_choice.get(choice_id).unwrap();
            let offered = menu(&map_info(&before), before.node_id);
            if offered.len() > 4 || !offered.contains(&choice_id) {
                failures.push(format!("{event}/{choice_id}: client menu cannot display choice: {offered:?}"));
                continue;
            }
            if !choice_is_unlocked(&before, choice) {
                failures.push(format!("{event}/{choice_id}: fixture does not satisfy unlock {} {}", choice.unlock_type, choice.unlock_param));
                continue;
            }
            checked += 1;
            if let Err(error) = manager.choice_event(&db, 1, before.layer_id, before.node_id, event, choice_id).await {
                failures.push(format!("{event}/{choice_id}: selection {error:?}"));
                continue;
            }

            for _ in 0..8 {
                let state = run(&db).await;
                let Some(pending) = pending_interactive(&state, tables) else { break };
                let result = match pending.kind {
                    INTERACT_LOSS | INTERACT_LOSS_NON_UNIQUE => {
                        let bag: bag::RunBag = serde_json::from_str(&state.bag).unwrap();
                        let ids: Vec<i64> = bag.items.iter()
                            .filter(|item| pending.kind == INTERACT_LOSS || !collection_shapes::is_unique(item.item_id))
                            .take(pending.config_id as usize).map(|item| item.uid).collect();
                        manager.select_lost_collection(&db, 1, &ids).await.map(|_| ())
                    }
                    INTERACT_DROP | INTERACT_ADVANCE_DROP => {
                        match drop_state(&state, pending.config_id, tables) {
                            Some(drop) => {
                                let positions: Vec<i32> = (0..drop.select_count).collect();
                                manager.select_drop(&db, 1, &positions).await.map(|_| ())
                            }
                            None => Err(AppError::InvalidRequest),
                        }
                    }
                    INTERACT_REVIVE => {
                        let team = persisted_team(&state).unwrap();
                        let ids: Vec<i32> = team.hero_life_list.iter().filter(|life| life.life.unwrap_or_default() <= 0)
                            .filter_map(|life| life.hero_id).take(1).collect();
                        manager.select_revive(&db, 1, &ids).await.map(|_| ())
                    }
                    INTERACT_HEAL => {
                        let team = persisted_team(&state).unwrap();
                        let ids: Vec<i32> = team.hero_life_list.iter().filter(|life| life.life.unwrap_or_default() > 0)
                            .filter_map(|life| life.hero_id).take(1).collect();
                        manager.select_heal(&db, 1, &ids).await.map(|_| ())
                    }
                    INTERACT_RECRUIT => manager.recruit_heroes(&db, 1, &[]).await.map(|_| ()),
                    _ => { failures.push(format!("{event}/{choice_id}: untested interaction {}", pending.kind)); break; }
                };
                if let Err(error) = result {
                    failures.push(format!("{event}/{choice_id}: interaction {}#{}: {error:?}", pending.kind, pending.config_id));
                    break;
                }
            }
            let after = run(&db).await;
            let graph: map::LayerMap = serde_json::from_str(&after.graph).unwrap();
            let node = graph.node(after.node_id).unwrap();
            if pending_interactive(&after, tables).is_some() {
                failures.push(format!("{event}/{choice_id}: interaction remains pending"));
            } else if node.event_id == event {
                if !node_is_resolved(&after, node) {
                    failures.push(format!("{event}/{choice_id}: event did not finish or advance"));
                } else if let Some(next) = node.next.first()
                    && let Err(error) = manager.round_move(&db, 1, after.layer_id, *next).await {
                    failures.push(format!("{event}/{choice_id}: next-node movement {error:?}"));
                }
            }
        }
    }
    eprintln!("checked {checked} discovery choices");
    assert!(failures.is_empty(), "discovery choice failures:\n{}", failures.join("\n"));
}

async fn started() -> (SqlitePool, RougeManager) {
    init_config();
    let db = test_db().await;
    insert_hero(&db, 1, 1, 3003).await;
    let manager = RougeManager::new(1);
    manager
        .select_difficulty(&db, 1, 1, &[], false)
        .await
        .unwrap();
    manager.select_style(&db, 1, 1).await.unwrap();
    manager.select_heroes(&db, 1, &[3003], 0).await.unwrap();
    (db, manager)
}

async fn run(db: &SqlitePool) -> RougeRun {
    rouge::get_run(db, 1, 1).await.unwrap().unwrap()
}

async fn ensure_future_discovery_slot(db: &SqlitePool, node_id: i32) {
    let current = run(db).await;
    let mut graph: map::LayerMap = serde_json::from_str(&current.graph).unwrap();
    let child_id = graph.node(node_id).unwrap().next[0];
    let child = graph.nodes.iter_mut().find(|node| node.node_id == child_id).unwrap();
    child.event_id = 106103;
    child.node_type = 6;
    if child.next.is_empty() {
        let stage = child.stage + 1;
        child.next.push(999_999);
        graph.nodes.push(map::MapNode {
            stage, node_id: 999_999, last: vec![child_id], next: vec![],
            event_id: 103401, node_type: 3,
        });
    }
    sqlx::query("UPDATE user_rouge_run SET graph = ? WHERE user_id = 1 AND season = 1")
        .bind(serde_json::to_string(&graph).unwrap()).execute(db).await.unwrap();
}

fn item_count(run: &RougeRun, id: i32) -> i32 {
    let bag: bag::RunBag = serde_json::from_str(&run.bag).unwrap();
    flow::collection_counts(&bag).get(&id).copied().unwrap_or(0)
}

fn menu(map: &RougeMapInfo, node_id: i32) -> Vec<i32> {
    let node = map
        .layer_info
        .as_ref()
        .unwrap()
        .node_info
        .iter()
        .find(|node| node.node_id == Some(node_id))
        .unwrap();
    let event: serde_json::Value =
        serde_json::from_str(node.event_data.as_deref().unwrap()).unwrap();
    event["canChoiceSet"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| id.as_i64().unwrap() as i32)
        .collect()
}

fn event_for(map: &RougeMapInfo, node_id: i32) -> i32 {
    map.layer_info
        .as_ref()
        .unwrap()
        .node_info
        .iter()
        .find(|node| node.node_id == Some(node_id))
        .unwrap()
        .event_id
        .unwrap()
}

/// Position the run at a real nonterminal slot; only its script/resources are
/// replaced so later requests still use the actual manager validation path.
async fn fixture_event(
    db: &SqlitePool,
    event: i32,
    coin: i32,
    power: i32,
    conch: bool,
) -> RougeRun {
    let mut current = run(db).await;
    let mut graph: map::LayerMap = serde_json::from_str(&current.graph).unwrap();
    let node = graph
        .nodes
        .iter_mut()
        .find(|node| node.stage > 0 && !node.next.is_empty())
        .unwrap();
    node.event_id = event;
    node.node_type = 6;
    current.node_id = node.node_id;
    current.stage = node.stage;
    let mut detail = flow::details(&current);
    detail.passed_endings = Some(vec![101]);
    let mut bag: bag::RunBag = serde_json::from_str(&current.bag).unwrap();
    if conch {
        bag.add(LITTLE_CONCH).unwrap();
    }
    sqlx::query("UPDATE user_rouge_run SET graph = ?, node_id = ?, stage = ?, details = ?, bag = ?, coin = ?, power = ?, power_limit = 80, choices = '{}', finished = '[]', interactive_index = -1, battle_interactive = '' WHERE user_id = 1 AND season = 1")
        .bind(serde_json::to_string(&graph).unwrap()).bind(current.node_id).bind(current.stage)
        .bind(serde_json::to_string(&detail).unwrap()).bind(serde_json::to_string(&bag).unwrap())
        .bind(coin).bind(power).execute(db).await.unwrap();
    run(db).await
}

#[tokio::test]
async fn noble_requires_both_phases_spends_power_and_grants_one_conch() {
    let (db, manager) = started().await;
    let current = fixture_event(&db, 106151, 0, 60, false).await;
    assert_eq!(
        menu(&map_info(&current), current.node_id),
        vec![10615101, 10615102]
    );
    assert!(
        manager
            .choice_event(&db, 1, current.layer_id, current.node_id, 106151, 10615111)
            .await
            .is_err()
    );
    assert_eq!(run(&db).await.power, 60);
    assert_eq!(item_count(&run(&db).await, LITTLE_CONCH), 0);

    let map = manager
        .choice_event(&db, 1, current.layer_id, current.node_id, 106151, 10615101)
        .await
        .unwrap();
    assert_eq!(event_for(&map, current.node_id), 1061511);
    assert_eq!(menu(&map, current.node_id), vec![10615111, 10615112]);
    assert_eq!(
        run(&db).await.power,
        60,
        "opening phase two is not the paid decision"
    );
    assert!(
        manager
            .choice_event(&db, 1, current.layer_id, current.node_id, 106151, 10615101)
            .await
            .is_err()
    );

    manager
        .choice_event(&db, 1, current.layer_id, current.node_id, 1061511, 10615111)
        .await
        .unwrap();
    let after = run(&db).await;
    assert_eq!(after.power, 10);
    assert_eq!(flow::details(&after).consume_power, 50);
    assert_eq!(item_count(&after, LITTLE_CONCH), 1);
    assert!(
        manager
            .choice_event(&db, 1, current.layer_id, current.node_id, 1061511, 10615111)
            .await
            .is_err()
    );
    manager.original_info(&db, 1).await.unwrap();
    let reconnect = run(&db).await;
    assert_eq!(reconnect.power, 10);
    assert_eq!(item_count(&reconnect, LITTLE_CONCH), 1);
}

#[tokio::test]
async fn noble_can_spend_all_remaining_power_and_coin_branch_grants_no_key() {
    let (db, manager) = started().await;
    let current = fixture_event(&db, 106151, 0, 20, false).await;
    manager
        .choice_event(&db, 1, current.layer_id, current.node_id, 106151, 10615101)
        .await
        .unwrap();
    manager
        .choice_event(&db, 1, current.layer_id, current.node_id, 1061511, 10615111)
        .await
        .unwrap();
    let after = run(&db).await;
    assert_eq!(after.power, 0);
    assert_eq!(flow::details(&after).consume_power, 20);
    assert_eq!(item_count(&after, LITTLE_CONCH), 1);

    let (db, manager) = started().await;
    let current = fixture_event(&db, 106151, 0, 20, false).await;
    manager
        .choice_event(&db, 1, current.layer_id, current.node_id, 106151, 10615102)
        .await
        .unwrap();
    let after = run(&db).await;
    assert_eq!(after.coin, 100);
    assert_eq!(after.power, 20);
    assert_eq!(item_count(&after, LITTLE_CONCH), 0);
    assert!(
        manager
            .choice_event(&db, 1, current.layer_id, current.node_id, 106151, 10615102)
            .await
            .is_err()
    );
    assert_eq!(run(&db).await.coin, 100);
}

#[tokio::test]
async fn army_requires_both_phases_charges_current_life_and_grants_one_chalice() {
    let (db, manager) = started().await;
    let current = fixture_event(&db, 106152, 0, 40, true).await;
    let mut team: RougeTeamInfo = serde_json::from_str(&current.team).unwrap();
    team.hero_life_list[0].life = Some(500);
    sqlx::query("UPDATE user_rouge_run SET team = ? WHERE user_id = 1 AND season = 1")
        .bind(serde_json::to_string(&team).unwrap())
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(
        menu(&map_info(&run(&db).await), current.node_id),
        vec![10615201, 10615202]
    );
    assert!(
        manager
            .choice_event(&db, 1, current.layer_id, current.node_id, 106152, 10615211)
            .await
            .is_err()
    );
    let map = manager
        .choice_event(&db, 1, current.layer_id, current.node_id, 106152, 10615201)
        .await
        .unwrap();
    assert_eq!(event_for(&map, current.node_id), 1061521);
    assert_eq!(menu(&map, current.node_id), vec![10615211, 10615212]);
    manager
        .choice_event(&db, 1, current.layer_id, current.node_id, 1061521, 10615211)
        .await
        .unwrap();
    let after = run(&db).await;
    let team: RougeTeamInfo = serde_json::from_str(&after.team).unwrap();
    assert_eq!(team.hero_life_list[0].life, Some(125));
    assert_eq!(item_count(&after, ANCIENT_CHALICE), 1);
    assert_eq!(
        item_count(&after, LITTLE_CONCH),
        1,
        "the displayed cost does not consume the conch"
    );
    assert!(
        manager
            .choice_event(&db, 1, current.layer_id, current.node_id, 1061521, 10615211)
            .await
            .is_err()
    );
    let after = run(&db).await;
    let team: RougeTeamInfo = serde_json::from_str(&after.team).unwrap();
    assert_eq!(team.hero_life_list[0].life, Some(125));
    assert_eq!(item_count(&after, ANCIENT_CHALICE), 1);
}

#[tokio::test]
async fn empty_studio_requires_three_hundred_coins_and_records_the_actual_spend_once() {
    let (db, manager) = started().await;
    let current = fixture_event(&db, 106153, 299, 40, true).await;
    assert!(
        manager
            .choice_event(&db, 1, current.layer_id, current.node_id, 106153, 10615301)
            .await
            .is_err()
    );
    let rejected = run(&db).await;
    assert_eq!(rejected.coin, 299);
    assert_eq!(item_count(&rejected, AACHEN_ROSE), 0);
    sqlx::query("UPDATE user_rouge_run SET coin = 300 WHERE user_id = 1 AND season = 1")
        .execute(&db)
        .await
        .unwrap();
    manager
        .choice_event(&db, 1, current.layer_id, current.node_id, 106153, 10615301)
        .await
        .unwrap();
    let after = run(&db).await;
    assert_eq!(after.coin, 0);
    assert_eq!(after.spent_coin, current.spent_coin + 300);
    assert_eq!(item_count(&after, AACHEN_ROSE), 1);
    assert!(
        manager
            .choice_event(&db, 1, current.layer_id, current.node_id, 106153, 10615301)
            .await
            .is_err()
    );
    let after = run(&db).await;
    assert_eq!(after.coin, 0);
    assert_eq!(item_count(&after, AACHEN_ROSE), 1);
}

#[tokio::test]
async fn rumor_in_layer132_safe_zone_injects_the_chalice_discovery_in_the_next_area() {
    let (db, manager) = started().await;
    let current = run(&db).await;
    let graph = generate_layer(132, current.seed as u64, &[], &[], &[]);
    let leaf = graph
        .nodes
        .iter()
        .find(|node| node.next.is_empty())
        .unwrap();
    let middle = MiddleState {
        pieces: vec![RougePieceInfo {
            index: Some(1),
            id: Some(CHALICE_ENTRUST),
            talk_id: Some(CHALICE_ENTRUST),
            finish: Some(false),
            select_id: Some(0),
            ..Default::default()
        }],
        entrust_id: 0,
        entrust_progress: 0,
        completed_entrusts: vec![],
        middle_layer_id: 131,
    };
    sqlx::query("UPDATE user_rouge_run SET layer_index = 2, layer_id = 132, graph = ?, stage = ?, node_id = ?, map_type = 2, middle_layer_id = 131, position_index = 1, middle_state = ?, choices = '{}', finished = ?, interactive_index = -1, battle_interactive = '' WHERE user_id = 1 AND season = 1")
        .bind(serde_json::to_string(&graph).unwrap()).bind(leaf.stage).bind(leaf.node_id)
        .bind(serde_json::to_string(&middle).unwrap()).bind(serde_json::to_string(&vec![leaf.node_id]).unwrap())
        .execute(&db).await.unwrap();
    manager
        .piece_talk_select(&db, 1, 132, 131, 1, CHALICE_ENTRUST)
        .await
        .unwrap();
    let accepted = run(&db).await;
    let state: MiddleState = serde_json::from_str(&accepted.middle_state).unwrap();
    assert_eq!(state.entrust_id, CHALICE_ENTRUST);
    assert_eq!(flow::details(&accepted).special_events.pending.len(), 1);
    assert!(
        manager
            .piece_talk_select(&db, 1, 132, 131, 1, CHALICE_ENTRUST)
            .await
            .is_err()
    );
    manager.piece_move(&db, 1, 132, 131, -1).await.unwrap();
    let map = manager
        .leave_middle_layer(&db, 1, 132, 131, 141)
        .await
        .unwrap();
    let advanced = run(&db).await;
    let graph: map::LayerMap = serde_json::from_str(&advanced.graph).unwrap();
    let targets: Vec<_> = graph
        .nodes
        .iter()
        .filter(|node| node.event_id == CHALICE_DISCOVERY)
        .collect();
    assert_eq!(targets.len(), 1);
    let target = targets[0];
    assert!(
        !target.next.is_empty(),
        "the region's mandatory leaf is preserved"
    );
    assert_eq!(event_for(&map, target.node_id), CHALICE_DISCOVERY);
    assert!(flow::details(&advanced).special_events.pending.is_empty());
    let state: MiddleState = serde_json::from_str(&advanced.middle_state).unwrap();
    assert_eq!(state.entrust_id, CHALICE_ENTRUST);
    manager.original_info(&db, 1).await.unwrap();
    assert_eq!(
        serde_json::from_str::<map::LayerMap>(&run(&db).await.graph)
            .unwrap()
            .nodes
            .iter()
            .filter(|node| node.event_id == CHALICE_DISCOVERY)
            .count(),
        1
    );

    // Position at the injected discovery to exercise its real choice request.
    sqlx::query(
        "UPDATE user_rouge_run SET node_id = ?, stage = ? WHERE user_id = 1 AND season = 1",
    )
    .bind(target.node_id)
    .bind(target.stage)
    .execute(&db)
    .await
    .unwrap();
    let map = manager
        .choice_event(&db, 1, 141, target.node_id, CHALICE_DISCOVERY, 10614101)
        .await
        .unwrap();
    assert_eq!(
        event_for(&map, target.node_id),
        special_events::CHALICE_BATTLE
    );
    assert_eq!(
        config::configs::get().rouge_fight_episode(special_events::CHALICE_BATTLE),
        Some(2902507)
    );
    assert!(
        manager
            .choice_event(&db, 1, 141, target.node_id, CHALICE_DISCOVERY, 10614101)
            .await
            .is_err()
    );
}
