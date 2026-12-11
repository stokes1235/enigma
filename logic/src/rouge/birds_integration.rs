//! Event tests use synthetic runs; no player database is modified.
use super::original_tests::{init_config, insert_hero, test_db};
use super::*;

async fn fixture(event: i32) -> (SqlitePool, RougeManager, i32, i32, Vec<i64>) {
    init_config();
    let db = test_db().await;
    insert_hero(&db, 1, 1, 3005).await;
    let manager = RougeManager::new(1);
    manager
        .select_difficulty(&db, 1, 1, &[], false)
        .await
        .unwrap();
    manager.select_style(&db, 1, 1).await.unwrap();
    manager.select_heroes(&db, 1, &[3005], 0).await.unwrap();
    let run = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    let mut graph: map::LayerMap = serde_json::from_str(&run.graph).unwrap();
    let node = graph
        .nodes
        .iter_mut()
        .find(|n| n.node_id == run.node_id)
        .unwrap();
    node.event_id = event;
    node.node_type = 6;
    let mut bag: bag::RunBag = serde_json::from_str(&run.bag).unwrap();
    let ids = (0..3).map(|_| bag.add(8110021).unwrap().uid).collect();
    sqlx::query("UPDATE user_rouge_run SET graph = ?, bag = ?, choices = '{}', finished = '[]', battle_interactive = '', interactive_index = -1 WHERE user_id = 1 AND season = 1")
        .bind(serde_json::to_string(&graph).unwrap())
        .bind(serde_json::to_string(&bag).unwrap())
        .execute(&db).await.unwrap();
    (db, manager, run.layer_id, run.node_id, ids)
}

async fn saved(db: &SqlitePool) -> RougeRun {
    rouge::get_run(db, 1, 1).await.unwrap().unwrap()
}

#[test]
fn birds_growth_limits_each_new_map_to_the_unlocked_starting_variant() {
    init_config();
    let tables = config::configs::get();
    for (genius, expected) in [
        (vec![], None),
        (vec![804, 807], None),
        (vec![801], Some(1061187)),
        (vec![801, 804], Some(1061184)),
        (vec![801, 804, 807], Some(106118)),
    ] {
        assert_eq!(special_events::birds_spawn_variant(&genius), expected);
        let mut seen = false;
        for seed in 0..1200 {
            let graph = generate_layer(111, seed, &[], &[], &genius);
            for node in graph
                .nodes
                .iter()
                .filter(|n| special_events::is_birds_event(n.event_id))
            {
                assert_eq!(Some(node.event_id), expected);
                seen = true;
            }
        }
        assert_eq!(seen, expected.is_some());
    }
    for (event, expected) in [
        (106118, vec![10611801, 10611802]),
        (1061181, vec![10611811, 10611812]),
        (1061182, vec![10611821, 10611822]),
        (1061183, vec![10611831]),
        (1061184, vec![10611841, 10611842]),
        (1061185, vec![10611851, 10611852]),
        (1061186, vec![10611861]),
        (1061187, vec![10611871, 10611872]),
        (1061188, vec![10611881]),
    ] {
        assert_eq!(
            tables
                .rouge_choices_for_event(event)
                .iter()
                .map(|c| c.id)
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[tokio::test]
async fn birds_donations_resume_phase_by_phase_and_award_configured_quality() {
    for (first, choices, last, reward_choice, reward_drop) in [
        (
            1061187,
            vec![(1061187, 10611871, 1061188)],
            1061188,
            10611881,
            10611812,
        ),
        (
            1061184,
            vec![(1061184, 10611841, 1061185), (1061185, 10611851, 1061186)],
            1061186,
            10611861,
            10611822,
        ),
        (
            106118,
            vec![
                (106118, 10611801, 1061181),
                (1061181, 10611811, 1061182),
                (1061182, 10611821, 1061183),
            ],
            1061183,
            10611831,
            10611831,
        ),
    ] {
        let (db, manager, layer, node, ids) = fixture(first).await;
        for (index, (event, choice, next)) in choices.into_iter().enumerate() {
            let map = manager
                .choice_event(&db, 1, layer, node, event, choice)
                .await
                .unwrap();
            assert_eq!(map.cur_interactive.as_deref(), Some("2#1"));
            let interactive: serde_json::Value =
                serde_json::from_str(map.interactive_json.as_deref().unwrap()).unwrap();
            assert_eq!(interactive["type"], 2);
            assert_eq!(interactive["lostNum"], 1);
            assert!(
                manager
                    .select_lost_collection(&db, 1, &[999999])
                    .await
                    .is_err()
            );
            assert!(
                manager
                    .choice_event(&db, 1, layer, node, event, choice)
                    .await
                    .is_err()
            );
            manager
                .select_lost_collection(&db, 1, &[ids[index]])
                .await
                .unwrap();
            let run = saved(&db).await;
            assert_eq!(current_node_event(&run), Some(next));
            assert_eq!(run.interactive_index, -1);
            assert!(
                !serde_json::from_str::<HashMap<String, i32>>(&run.choices)
                    .unwrap()
                    .contains_key(&node.to_string())
            );
            let bag: bag::RunBag = serde_json::from_str(&run.bag).unwrap();
            assert!(!bag.items.iter().any(|item| item.uid == ids[index]));
            assert!(
                manager
                    .select_lost_collection(&db, 1, &[ids[index]])
                    .await
                    .is_err()
            );
            manager.original_info(&db, 1).await.unwrap();
            assert_eq!(current_node_event(&saved(&db).await), Some(next));
        }
        let before = saved(&db).await;
        let row = config::configs::get()
            .rouge_choice
            .get(reward_choice)
            .unwrap();
        assert_eq!(row.interactive, format!("1#{reward_drop}"));
        let offer = drop_state(&before, reward_drop, config::configs::get()).unwrap();
        manager
            .choice_event(&db, 1, layer, node, last, reward_choice)
            .await
            .unwrap();
        let after = saved(&db).await;
        let old: bag::RunBag = serde_json::from_str(&before.bag).unwrap();
        let new: bag::RunBag = serde_json::from_str(&after.bag).unwrap();
        assert!(new.items.len() > old.items.len());
        assert!(
            new.items.iter().any(|item| {
                !old.items.iter().any(|old| old.uid == item.uid)
                    && offer.offers.contains(&item.item_id)
            }),
            "the configured reward must be present; artefact acquisition effects may grant extra items"
        );
        assert!(
            manager
                .choice_event(&db, 1, layer, node, last, reward_choice)
                .await
                .is_err()
        );
        assert_eq!(saved(&db).await.bag, after.bag);
    }
}

#[tokio::test]
async fn birds_old_map_can_leave_or_resume_a_previously_skipped_donation() {
    // Existing generated nodes remain playable even when growth 801 was not unlocked.
    let (db, manager, layer, node, _) = fixture(1061187).await;
    manager
        .choice_event(&db, 1, layer, node, 1061187, 10611872)
        .await
        .unwrap();
    assert!(
        manager
            .choice_event(&db, 1, layer, node, 1061187, 10611872)
            .await
            .is_err()
    );

    let (db, manager, layer, node, ids) = fixture(1061187).await;
    let choices = serde_json::json!({node.to_string(): 10611871}).to_string();
    sqlx::query("UPDATE user_rouge_run SET choices = ?, battle_interactive = '2#1', interactive_index = -1 WHERE user_id = 1 AND season = 1")
        .bind(choices).execute(&db).await.unwrap();
    let info = manager.original_info(&db, 1).await.unwrap();
    let map = info.rouge_info.unwrap().map_info.unwrap();
    assert_eq!(map.cur_interactive.as_deref(), Some("2#1"));
    manager
        .select_lost_collection(&db, 1, &[ids[0]])
        .await
        .unwrap();
    assert_eq!(current_node_event(&saved(&db).await), Some(1061188));
    manager
        .choice_event(&db, 1, layer, node, 1061188, 10611881)
        .await
        .unwrap();
}

#[tokio::test]
async fn aborted_birds_run_can_resume_settlement_and_start_a_new_run() {
    let (db, manager, layer, node, _) = fixture(1061187).await;
    manager
        .choice_event(&db, 1, layer, node, 1061187, 10611871)
        .await
        .unwrap();
    // A prior interrupted write can leave a failed run with the active setup
    // state. Never reset or delete it before the normal failed settlement.
    sqlx::query("UPDATE user_rouge_run SET terminal_state = 2 WHERE user_id = 1 AND season = 1")
        .execute(&db)
        .await
        .unwrap();
    let before = saved(&db).await;
    let aborted = manager.abort_setup(&db, 1).await.unwrap();
    assert_eq!(aborted.state, Some(5));
    assert_eq!(saved(&db).await.bag, before.bag);
    assert_eq!(saved(&db).await.choices, before.choices);
    assert_eq!(manager.abort_setup(&db, 1).await.unwrap().state, Some(5));
    let (_, result) = manager.end(&db, 1).await.unwrap();
    assert_eq!(result.end2_score.as_deref(), Some("0#0"));
    let pending = manager
        .original_info(&db, 1)
        .await
        .unwrap()
        .rouge_info
        .unwrap();
    assert_eq!(pending.state, Some(2));
    let reward = pending.last_reward[0].id.unwrap();
    manager.select_reward(&db, 1, &[reward]).await.unwrap();
    assert_eq!(
        manager
            .select_difficulty(&db, 1, 1, &[], false)
            .await
            .unwrap()
            .state,
        Some(1)
    );
}

#[tokio::test]
async fn birds_old_maps_replace_only_unvisited_locked_nodes() {
    let (db, manager, _, node, _) = fixture(1061187).await;
    let mut current = saved(&db).await;
    let mut graph: map::LayerMap = serde_json::from_str(&current.graph).unwrap();
    let future = graph
        .nodes
        .iter_mut()
        .find(|n| n.stage > current.stage)
        .unwrap();
    let future_id = future.node_id;
    future.event_id = 1061182;
    future.node_type = 6;
    current.graph = serde_json::to_string(&graph).unwrap();
    sqlx::query("UPDATE user_rouge_run SET graph = ? WHERE user_id = 1 AND season = 1")
        .bind(&current.graph)
        .execute(&db)
        .await
        .unwrap();
    manager.original_info(&db, 1).await.unwrap();
    let after = saved(&db).await;
    let graph: map::LayerMap = serde_json::from_str(&after.graph).unwrap();
    assert_eq!(graph.node(node).unwrap().event_id, 1061187);
    assert_eq!(graph.node(future_id).unwrap().event_id, 106103);
}
