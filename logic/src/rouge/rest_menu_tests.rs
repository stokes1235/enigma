use super::original_tests::{init_config, insert_hero, test_db};
use super::*;

async fn started(event: i32) -> (SqlitePool, RougeManager, RougeRun) {
    init_config();
    let db = test_db().await;
    insert_hero(&db, 1, 1, 3003).await;
    let manager = RougeManager::new(1);
    manager.select_difficulty(&db, 1, 1, &[], false).await.unwrap();
    manager.select_style(&db, 1, 1).await.unwrap();
    manager.select_heroes(&db, 1, &[3003], 0).await.unwrap();
    let initial = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    let mut graph: map::LayerMap = serde_json::from_str(&initial.graph).unwrap();
    let node_id = graph.node(initial.node_id).unwrap().next[0];
    let node = graph.nodes.iter_mut().find(|node| node.node_id == node_id).unwrap();
    node.event_id = event;
    node.node_type = config::configs::get().rouge_event(event).unwrap().r#type;
    sqlx::query("UPDATE user_rouge_run SET graph = ? WHERE user_id = 1 AND season = 1")
        .bind(serde_json::to_string(&graph).unwrap()).execute(&db).await.unwrap();
    manager.round_move(&db, 1, initial.layer_id, node_id).await.unwrap();
    let run = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    (db, manager, run)
}

fn menu(run: &RougeRun) -> Vec<i32> {
    let map = map_info(run);
    let layer = map.layer_info.unwrap();
    let node = layer.node_info.iter().find(|node| node.node_id == layer.cur_node).unwrap();
    let value: serde_json::Value = serde_json::from_str(node.event_data.as_deref().unwrap()).unwrap();
    value["canChoiceSet"].as_array().unwrap().iter().map(|id| id.as_i64().unwrap() as i32).collect()
}

#[tokio::test]
async fn treasure_choices_grant_the_promised_category_and_complete_the_node() {
    for (choice, category) in [(10510101, 103), (10510102, 104),
        (10510103, 102), (10510104, 101)] {
        let (db, manager, run) = started(105030).await;
        let before: bag::RunBag = serde_json::from_str(&run.bag).unwrap();
        manager.choice_event(&db, 1, run.layer_id, run.node_id, 105030, choice).await.unwrap();
        let after = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
        let bag: bag::RunBag = serde_json::from_str(&after.bag).unwrap();
        let granted = bag.items.iter().find(|item| !before.items.iter().any(|old| old.uid == item.uid))
            .expect("one item must actually be granted");
        assert_eq!(artifact_rules::collection_category(granted.item_id), Some(category), "choice {choice}");
        let graph: map::LayerMap = serde_json::from_str(&after.graph).unwrap();
        assert!(node_is_resolved(&after, graph.node(run.node_id).unwrap()));
    }
}

#[tokio::test]
async fn category_pools_are_stable_per_node_vary_between_nodes_and_respect_unlocks() {
    let (_, _, mut run) = started(105030).await;
    let tables = config::configs::get();
    for (choice, category) in [(10510101, 103), (10510102, 104),
        (10510103, 102), (10510104, 101), (10611703, 102),
        (10612512, 102), (10612522, 102)] {
        let mut results = HashSet::new();
        let eligible = flow::eligible_collections(&run).unwrap();
        for node in 1..=80 {
            run.node_id = node;
            let first = drop_state(&run, choice, tables).expect("unlocked category pool");
            assert_eq!(first, drop_state(&run, choice, tables).unwrap());
            for id in &first.offers {
                assert_eq!(artifact_rules::collection_category(*id), Some(category));
                assert!(eligible.contains(id));
                results.insert(*id);
            }
        }
        assert!(results.len() > 1, "choice {choice} never varies across nodes");
    }
}

#[tokio::test]
async fn battle_offers_are_stable_on_retry_but_vary_between_nodes() {
    let (_, _, mut run) = started(105030).await;
    let tables = config::configs::get();
    let eligible = flow::eligible_collections(&run).unwrap();
    for (drop_id, offer_count) in [(1003, 3), (1008, 4)] {
        let mut results = HashSet::new();
        for node in 1..=40 {
            run.node_id = node;
            let drop = drop_state(&run, drop_id, tables).expect("battle reward pool");
            assert_eq!(drop, drop_state(&run, drop_id, tables).unwrap());
            assert_eq!(drop.offers.len(), offer_count);
            assert_eq!(drop.select_count, 1);
            assert!(drop.offers.iter().all(|id| eligible.contains(id)));
            results.insert(drop.offers);
        }
        assert!(results.len() > 1, "encounters should not repeat one fixed offer");
    }
}

#[tokio::test]
async fn treasure_keeps_an_item_in_the_warehouse_when_the_layout_is_full() {
    let (db, manager, run) = started(105030).await;
    let mut bag = bag::RunBag { rows: 1, cols: 1, items: vec![], uid_counter: 0 };
    let uid = bag.add(8140101).unwrap().uid;
    bag.place(uid, 0, 0, 0).unwrap();
    sqlx::query("UPDATE user_rouge_run SET bag = ? WHERE user_id = 1 AND season = 1")
        .bind(serde_json::to_string(&bag).unwrap()).execute(&db).await.unwrap();
    manager.choice_event(&db, 1, run.layer_id, run.node_id, 105030, 10510101).await.unwrap();
    let saved = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    let saved: bag::RunBag = serde_json::from_str(&saved.bag).unwrap();
    let reward = saved.items.iter().find(|item| item.uid != uid).unwrap();
    assert_eq!(artifact_rules::collection_category(reward.item_id), Some(103));
    assert!(!bag::RunBag::is_placed(reward));
}

#[tokio::test]
async fn previous_run_medication_reward_never_uses_the_mixed_pool() {
    let (_, _, run) = started(105030).await;
    let eligible = flow::eligible_collections(&run).unwrap();
    for seed in 0..32 {
        let mut bag = bag::RunBag { rows: 8, cols: 8, items: vec![], uid_counter: 0 };
        let (mut coin, mut power_limit) = (0, 40);
        apply_last_reward(config::configs::get(), 24, seed, &mut coin, &mut power_limit,
            &mut bag, Some(&eligible)).unwrap();
        assert_eq!(bag.items.len(), 1);
        assert_eq!(artifact_rules::collection_category(bag.items[0].item_id), Some(104));
    }
}

#[tokio::test]
async fn automatic_rest_disks_vary_by_node_but_not_on_retry() {
    let (_, _, mut run) = started(108001).await;
    let tables = config::configs::get();
    let mut outcomes = HashSet::new();
    for node in 1..=40 {
        run.node_id = node;
        let drop = drop_state(&run, 10610204, tables).unwrap();
        assert_eq!(drop, drop_state(&run, 10610204, tables).unwrap());
        assert_eq!(drop.offers.len(), 2);
        assert!(drop.offers.iter().all(|id| collection_shapes::is_enchant_item(*id)));
        outcomes.insert(drop.offers);
    }
    assert!(outcomes.len() > 1);
}

#[tokio::test]
async fn every_rest_family_fits_the_client_and_keeps_legacy_selections() {
    let (_, _, initial) = started(108001).await;
    let tables = config::configs::get();
    let mut alternatives = HashSet::new();
    for event in std::iter::once(106102).chain(108001..=108120) {
        for seed in 0..32 {
            let mut run = initial.clone();
            run.seed = seed;
            let mut graph: map::LayerMap = serde_json::from_str(&run.graph).unwrap();
            graph.nodes.iter_mut().find(|node| node.node_id == run.node_id).unwrap().event_id = event;
            run.graph = serde_json::to_string(&graph).unwrap();
            let choices = menu(&run);
            let expected_len = if event == 106102 { 3 } else { 4 };
            assert_eq!(choices.len(), expected_len, "event {event}, seed {seed}: {choices:?}");
            assert_eq!(choices.iter().copied().collect::<HashSet<_>>().len(), choices.len());
            assert!(choices.iter().all(|id| tables.rouge_choice.get(*id).is_some()));
            let (sleep, revive, essence, disk, item) = match event {
                106102 => (10610201, 10610202, 10610203, 10610204, 10610205),
                108001..=108040 => (10810101, 10810102, 10810103, 10810104, 10810105),
                108041..=108080 => (10804101, 10804102, 10804103, 10804104, 10804105),
                _ => (10804106, 10804107, 10804108, 10804109, 10804110),
            };
            assert!(choices.contains(&sleep) && choices.contains(&essence));
            assert_eq!(choices.contains(&revive), event != 106102);
            assert_ne!(choices.contains(&disk), choices.contains(&item));
            alternatives.insert((event / 40, choices.contains(&disk)));

            // A pre-existing run can have selected the other supply option;
            // keep its dialogue ID without producing five UI choices.
            let previous = if choices.contains(&disk) { item } else { disk };
            run.choices = serde_json::json!({run.node_id.to_string(): previous}).to_string();
            let resumed = menu(&run);
            assert!(resumed.contains(&previous));
            assert!(resumed.len() <= 4, "legacy event {event}: {resumed:?}");
        }
    }
    assert!(alternatives.iter().any(|(_, disk)| *disk));
    assert!(alternatives.iter().any(|(_, disk)| !disk));
}

#[tokio::test]
async fn base_and_discovery_rest_heal_and_allow_moving_on() {
    for (event, choice) in [(108001, 10810101), (106102, 10610201)] {
        let (db, manager, run) = started(event).await;
        let mut team = persisted_team(&run).unwrap();
        team.hero_life_list[0].life = Some(300);
        sqlx::query("UPDATE user_rouge_run SET team = ?, power = 10 WHERE user_id = 1 AND season = 1")
            .bind(serde_json::to_string(&team).unwrap()).execute(&db).await.unwrap();
        manager.choice_event(&db, 1, run.layer_id, run.node_id, event, choice).await.unwrap();
        let after = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
        assert_eq!(persisted_team(&after).unwrap().hero_life_list[0].life, Some(800));
        // The exported drop row currently says 25, while the client text
        // says 20; keep the existing row-based behavior pending a capture.
        assert_eq!(after.power, 10 + config::configs::get().rouge_drop.get(10610201).unwrap().power);
        let graph: map::LayerMap = serde_json::from_str(&after.graph).unwrap();
        assert!(node_is_resolved(&after, graph.node(run.node_id).unwrap()));
        manager.round_move(&db, 1, run.layer_id, graph.node(run.node_id).unwrap().next[0]).await.unwrap();
    }
}

#[tokio::test]
async fn captured_base_rest_essence_grants_twenty_and_queues_recruitment() {
    let (db, manager, run) = started(108011).await;
    let tables = config::configs::get();
    let prior_exp: i32 = tables.rouge_level.iter()
        .filter(|row| row.season == 1 && (2..=5).contains(&row.level))
        .map(|row| row.exp).sum::<i32>() + 67;
    let mut detail = flow::details(&run);
    detail.outside_genius = Some(vec![101]);
    sqlx::query("UPDATE user_rouge_run SET details = ?, team_exp = ? WHERE user_id = 1 AND season = 1")
        .bind(serde_json::to_string(&detail).unwrap()).bind(prior_exp)
        .execute(&db).await.unwrap();
    let map = manager.choice_event(&db, 1, run.layer_id, run.node_id, 108011, 10810103)
        .await.unwrap();
    let after = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    assert_eq!(after.team_exp, prior_exp + 20);
    assert_eq!(team_progress(1, after.team_exp), (6, 2));
    assert_eq!(map.cur_interactive.as_deref(), Some("5"));
    assert_eq!(map.cur_interactive_index, Some(1));
}

#[tokio::test]
async fn rest_disks_fill_available_layout_cells_then_use_the_warehouse() {
    for (size, placed) in [(8, 2), (1, 1)] {
        let (db, manager, mut run) = started(108004).await;
        let mut bag: bag::RunBag = serde_json::from_str(&run.bag).unwrap();
        bag.rows = size;
        bag.cols = size;
        bag.items.clear();
        let seed = (0_i64..1000).find(|seed| {
            let mut candidate = run.clone();
            candidate.seed = *seed;
            menu(&candidate).contains(&10810104)
        }).unwrap();
        sqlx::query("UPDATE user_rouge_run SET bag = ?, seed = ? WHERE user_id = 1 AND season = 1")
            .bind(serde_json::to_string(&bag).unwrap()).bind(seed)
            .execute(&db).await.unwrap();
        run.seed = seed;
        let map = manager.choice_event(&db, 1, run.layer_id, run.node_id, 108004, 10810104)
            .await.unwrap();
        assert!(map.cur_interactive.is_none());
        let after = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
        let obtained: bag::RunBag = serde_json::from_str(&after.bag).unwrap();
        assert_eq!(obtained.items.len(), 2);
        assert!(obtained.items.iter().all(|item| collection_shapes::is_enchant_item(item.item_id)));
        assert_eq!(obtained.items.iter().filter(|item| bag::RunBag::is_placed(item)).count(), placed);
        assert!(manager.choice_event(&db, 1, run.layer_id, run.node_id, 108004, 10810104)
            .await.is_err());
    }
}

#[tokio::test]
async fn base_rest_supply_pool_can_return_the_captured_disk_or_a_common_item() {
    let (_, _, mut run) = started(108014).await;
    let tables = config::configs::get();
    let mut saw_captured_disk = false;
    let mut saw_common = false;
    for seed in 0..3000 {
        run.seed = seed;
        let drop = drop_state(&run, 10610205, tables).unwrap();
        assert_eq!(drop.offers.len(), 1);
        let id = drop.offers[0];
        saw_captured_disk |= id == 8140801;
        saw_common |= tables.rouge_drop_group.by_group(3).any(|row| row.collection_id == id);
    }
    assert!(saw_captured_disk && saw_common);
}

#[tokio::test]
async fn discovery_rest_offers_revival_only_when_a_companion_is_lost() {
    let (db, manager, run) = started(106102).await;
    assert!(!menu(&run).contains(&10610202));
    assert!(manager.choice_event(&db, 1, run.layer_id, run.node_id, 106102, 10610202).await.is_err());
    let mut team = persisted_team(&run).unwrap();
    team.hero_life_list[0].life = Some(0);
    sqlx::query("UPDATE user_rouge_run SET team = ? WHERE user_id = 1 AND season = 1")
        .bind(serde_json::to_string(&team).unwrap()).execute(&db).await.unwrap();
    let dead = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    assert_eq!(menu(&dead).len(), 4);
    assert!(menu(&dead).contains(&10610202));
    let map = manager.choice_event(&db, 1, run.layer_id, run.node_id, 106102, 10610202).await.unwrap();
    assert_eq!(map.cur_interactive.as_deref(), Some("4#403"));
    manager.select_revive(&db, 1, &[3003]).await.unwrap();
    let revived = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    assert_eq!(persisted_team(&revived).unwrap().hero_life_list[0].life, Some(1000));
    assert!(menu(&revived).contains(&10610202));
    assert!(menu(&revived).len() <= 4);
}

#[tokio::test]
async fn rest_choices_resolve_their_interactions_and_allow_moving_on() {
    init_config();
    let tables = config::configs::get();
    for (event, choices) in [
        (108001, [10810101, 10810102, 10810103, 10810104, 10810105]),
        (108041, [10804101, 10804102, 10804103, 10804104, 10804105]),
        (108081, [10804106, 10804107, 10804108, 10804109, 10804110]),
    ] {
        for choice in choices {
            let (db, manager, mut run) = started(event).await;
            let revive = matches!(choice, 10810102 | 10804102 | 10804107);
            if revive {
                let mut team = persisted_team(&run).unwrap();
                team.hero_life_list[0].life = Some(0);
                sqlx::query("UPDATE user_rouge_run SET team = ? WHERE user_id = 1 AND season = 1")
                    .bind(serde_json::to_string(&team).unwrap()).execute(&db).await.unwrap();
                run.team = serde_json::to_string(&team).unwrap();
            }
            let seed = (0_i64..1000).find(|seed| {
                let mut candidate = run.clone();
                candidate.seed = *seed;
                menu(&candidate).contains(&choice)
            }).expect("configured rest choice is not offered");
            sqlx::query("UPDATE user_rouge_run SET seed = ? WHERE user_id = 1 AND season = 1")
                .bind(seed).execute(&db).await.unwrap();
            manager.choice_event(&db, 1, run.layer_id, run.node_id, event, choice)
                .await.unwrap_or_else(|error| panic!("{event}/{choice}: {error:?}"));
            for _ in 0..8 {
                let state = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
                let Some(pending) = pending_interactive(&state, tables) else { break };
                match pending.kind {
                    INTERACT_DROP | INTERACT_ADVANCE_DROP => {
                        let drop = drop_state(&state, pending.config_id, tables).unwrap();
                        let positions: Vec<i32> = (0..drop.select_count).collect();
                        manager.select_drop(&db, 1, &positions).await.unwrap();
                    }
                    INTERACT_REVIVE => {
                        manager.select_revive(&db, 1, &[3003]).await.unwrap();
                    }
                    INTERACT_RECRUIT => {
                        manager.recruit_heroes(&db, 1, &[]).await.unwrap();
                    }
                    kind => panic!("{event}/{choice}: unexpected interaction {kind}"),
                }
            }
            let after = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
            assert!(pending_interactive(&after, tables).is_none(), "{event}/{choice}");
            let graph: map::LayerMap = serde_json::from_str(&after.graph).unwrap();
            let node = graph.node(after.node_id).unwrap();
            assert!(node_is_resolved(&after, node), "{event}/{choice}");
            manager.round_move(&db, 1, after.layer_id, node.next[0]).await
                .unwrap_or_else(|error| panic!("{event}/{choice}: {error:?}"));
        }
    }
}
