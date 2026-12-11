use super::original_tests::{init_config, insert_hero, test_db};
use super::*;

fn current_event_json(map: &RougeMapInfo) -> serde_json::Value {
    let layer = map.layer_info.as_ref().unwrap();
    let node = layer.node_info.iter().find(|node| node.node_id == layer.cur_node).unwrap();
    serde_json::from_str(node.event_data.as_deref().unwrap()).unwrap()
}

#[tokio::test]
async fn new_fight_nodes_start_in_init_and_active_fights_resume() {
    init_config();
    let db = test_db().await;
    insert_hero(&db, 1, 1, 3003).await;
    let player = RougeManager::new(1);
    player.select_difficulty(&db, 1, 1, &[], false).await.unwrap();
    player.select_style(&db, 1, 1).await.unwrap();
    player.select_heroes(&db, 1, &[3003], 0).await.unwrap();
    let initial = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    let mut graph: map::LayerMap = serde_json::from_str(&initial.graph).unwrap();
    let node_id = graph.node(initial.node_id).unwrap().next[0];
    let node = graph.nodes.iter_mut().find(|node| node.node_id == node_id).unwrap();
    node.event_id = 101101;
    node.node_type = 1;
    sqlx::query("UPDATE user_rouge_run SET graph = ? WHERE user_id = 1 AND season = 1")
        .bind(serde_json::to_string(&graph).unwrap()).execute(&db).await.unwrap();
    let moved = player.round_move(&db, 1, initial.layer_id, node_id).await.unwrap();
    assert_eq!(current_event_json(&moved)["state"], 0);

    let run = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    for event in [101101, 102101, 103201, 101911, 110109] {
        let mut case = run.clone();
        let mut graph: map::LayerMap = serde_json::from_str(&case.graph).unwrap();
        let node = graph.nodes.iter_mut().find(|node| node.node_id == node_id).unwrap();
        node.event_id = event;
        node.node_type = config::configs::get().rouge_event(event).unwrap().r#type;
        case.graph = serde_json::to_string(&graph).unwrap();
        let episode = config::configs::get().rouge_fight_episode(event).unwrap();
        assert_eq!(current_event_json(&map_info(&case))["state"], 0, "event {event}");
        assert_eq!(current_event_json(&map_info_with_active_battle(&case, Some(episode)))["state"], 1, "event {event}");
        assert_eq!(current_event_json(&map_info_with_active_battle(&case, Some(episode + 100_000)))["state"], 0, "event {event}");
        case.retry_num = 1;
        let retry = current_event_json(&map_info(&case));
        assert_eq!(retry["state"], 0);
        assert_eq!(retry["fightFail"], true);
        case.finished = serde_json::to_string(&vec![node_id]).unwrap();
        assert_eq!(current_event_json(&map_info_with_active_battle(&case, Some(episode)))["state"], 2);
        case.battle_interactive = "12#1001".into();
        case.interactive_index = 0;
        assert_eq!(current_event_json(&map_info(&case))["state"], 1, "pending battle reward");
    }

    let episode = config::configs::get().rouge_fight_episode(101101).unwrap();
    sqlx::query("INSERT INTO fight_instances (user_id, episode_id, battle_id, checkpoint, active, created_at) VALUES (1, ?, 1, '{}', 1, 0)")
        .bind(episode + 1).execute(&db).await.unwrap();
    let info = player.original_info(&db, 1).await.unwrap().rouge_info.unwrap();
    assert_eq!(current_event_json(info.map_info.as_ref().unwrap())["state"], 0, "an unrelated active fight must not affect this node");
    sqlx::query("UPDATE fight_instances SET episode_id = ? WHERE user_id = 1 AND active = 1")
        .bind(episode).execute(&db).await.unwrap();
    let info = player.original_info(&db, 1).await.unwrap().rouge_info.unwrap();
    assert_eq!(current_event_json(info.map_info.as_ref().unwrap())["state"], 1);
    sqlx::query("UPDATE fight_instances SET active = 0 WHERE user_id = 1")
        .execute(&db).await.unwrap();
    let info = player.original_info(&db, 1).await.unwrap().rouge_info.unwrap();
    assert_eq!(current_event_json(info.map_info.as_ref().unwrap())["state"], 0);
}

async fn with_pending_reward() -> (SqlitePool, RougeManager) {
    init_config();
    let db = test_db().await;
    insert_hero(&db, 1, 1, 3003).await;
    let player = RougeManager::new(1);
    player
        .select_difficulty(&db, 1, 1, &[], false)
        .await
        .unwrap();
    player.select_style(&db, 1, 1).await.unwrap();
    player.select_heroes(&db, 1, &[3003], 0).await.unwrap();
    player.abort_setup(&db, 1).await.unwrap();
    player.end(&db, 1).await.unwrap();
    (db, player)
}

#[tokio::test]
async fn abort_and_settlement_close_rouge_only_fight_checkpoints() {
    use database::db::game::battle::{self, NewFightInstance};

    init_config();
    let db = test_db().await;
    insert_hero(&db, 1, 1, 3003).await;
    let player = RougeManager::new(1);
    player.select_difficulty(&db, 1, 1, &[], false).await.unwrap();
    player.select_style(&db, 1, 1).await.unwrap();
    player.select_heroes(&db, 1, &[3003], 0).await.unwrap();
    let episode = config::configs::get().rouge_fight_episode(101101).unwrap();
    let checkpoint = NewFightInstance {
        user_id: 1, episode_id: episode, battle_id: 1, multiplication: 1,
        entry_cost: "{}", checkpoint: r#"{"chapter_id":2901}"#, created_at: 1,
    };
    battle::create_fight_instance(&db, checkpoint).await.unwrap();
    player.abort_setup(&db, 1).await.unwrap();
    assert!(battle::load_active_fight(&db, 1).await.unwrap().is_none());

    // Simulate an older save that reached the failed state before retiring its checkpoint.
    battle::create_fight_instance(&db, NewFightInstance {
        user_id: 1, episode_id: episode, battle_id: 1, multiplication: 1,
        entry_cost: "{}", checkpoint: r#"{"chapter_id":2901}"#, created_at: 2,
    }).await.unwrap();
    player.end(&db, 1).await.unwrap();
    assert!(battle::load_active_fight(&db, 1).await.unwrap().is_none());

    let other_fight = battle::create_fight_instance(&db, NewFightInstance {
        user_id: 1, episode_id: 10115, battle_id: 1, multiplication: 1,
        entry_cost: "{}", checkpoint: r#"{"chapter_id":101}"#, created_at: 3,
    }).await.unwrap();
    player.end(&db, 1).await.unwrap();
    assert_eq!(battle::load_active_fight(&db, 1).await.unwrap().unwrap().id, other_fight);
}

#[tokio::test]
async fn pending_reward_follows_captured_difficulty_then_reward_then_style_order() {
    let (db, player) = with_pending_reward().await;
    assert_eq!(player.abort_setup(&db, 1).await.unwrap().state, Some(2));
    let difficulty = player
        .select_difficulty(&db, 1, 1, &[], false)
        .await
        .unwrap();
    assert_eq!(difficulty.state, Some(1));
    assert_eq!(difficulty.select_reward_num, Some(1));
    let offered: Vec<i32> = difficulty
        .last_reward
        .iter()
        .filter_map(|reward| reward.id)
        .collect();
    assert_eq!(offered, vec![21, 22, 23, 24, 25]);
    assert!(player.select_style(&db, 1, 1).await.is_err());
    assert!(player.select_reward(&db, 1, &[999_999]).await.is_err());
    let reloaded = player
        .original_info(&db, 1)
        .await
        .unwrap()
        .rouge_info
        .unwrap();
    assert_eq!(reloaded.state, Some(1));
    assert_eq!(reloaded.last_reward, difficulty.last_reward);
    let selected = player.select_reward(&db, 1, &[21]).await.unwrap();
    assert_eq!(selected.state, Some(2));
    assert_eq!(selected.difficulty, Some(1));
    assert_eq!(selected.last_reward, difficulty.last_reward);
    assert!(player.select_reward(&db, 1, &[21]).await.is_err());
    let reloaded = player
        .original_info(&db, 1)
        .await
        .unwrap()
        .rouge_info
        .unwrap();
    assert_eq!(reloaded.state, Some(2));
    assert_eq!(reloaded.last_reward, difficulty.last_reward);
    assert_eq!(player.select_style(&db, 1, 1).await.unwrap().state, Some(3));
    let run = player.select_heroes(&db, 1, &[3003], 0).await.unwrap();
    assert_eq!(run.state, Some(4));
    assert!(run.map_info.is_some());
    assert_eq!(run.coin, Some(100), "chosen 50-coin bonus must apply once");
    assert_eq!(load_original(&db, 1, 1).await.unwrap().rewards, "[]");
}

#[tokio::test]
async fn aborting_during_setup_keeps_pending_and_selected_rewards() {
    let (db, player) = with_pending_reward().await;
    player
        .select_difficulty(&db, 1, 1, &[], false)
        .await
        .unwrap();
    assert_eq!(player.abort_setup(&db, 1).await.unwrap().state, Some(0));
    let retry = player
        .select_difficulty(&db, 1, 1, &[], false)
        .await
        .unwrap();
    assert_eq!(retry.last_reward.len(), 5);
    assert_eq!(
        player.select_reward(&db, 1, &[21]).await.unwrap().state,
        Some(2)
    );
    assert_eq!(player.abort_setup(&db, 1).await.unwrap().state, Some(0));
    let retry = player
        .select_difficulty(&db, 1, 1, &[], false)
        .await
        .unwrap();
    assert_eq!(retry.select_reward_num, Some(0));
    assert_eq!(player.select_style(&db, 1, 1).await.unwrap().state, Some(3));
    assert_eq!(
        player.select_heroes(&db, 1, &[3003], 0).await.unwrap().coin,
        Some(100)
    );
}

#[tokio::test]
async fn pending_reward_cannot_overwrite_an_active_run() {
    init_config();
    let db = test_db().await;
    insert_hero(&db, 1, 1, 3003).await;
    let player = RougeManager::new(1);
    player
        .select_difficulty(&db, 1, 1, &[], false)
        .await
        .unwrap();
    player.select_style(&db, 1, 1).await.unwrap();
    player.select_heroes(&db, 1, &[3003], 0).await.unwrap();
    sqlx::query("UPDATE user_rouge_start SET state=2, difficulty=0, rewards='[21,22,23,24,25]' WHERE user_id=1 AND season=1")
        .execute(&db).await.unwrap();
    let seed = rouge::get_run(&db, 1, 1).await.unwrap().unwrap().seed;
    assert!(
        player
            .select_difficulty(&db, 1, 1, &[], false)
            .await
            .is_err()
    );
    assert_eq!(rouge::get_run(&db, 1, 1).await.unwrap().unwrap().seed, seed);
    assert_eq!(
        load_original(&db, 1, 1).await.unwrap().rewards,
        "[21,22,23,24,25]"
    );
}
