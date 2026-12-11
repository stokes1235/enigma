//! Quest dialogues on real saved runs and manager requests; no user data.
use super::*;
use crate::rouge::original_tests::{init_config, insert_hero, test_db};

async fn started() -> (SqlitePool, RougeManager, RougeRun) {
    init_config();
    let db = test_db().await;
    insert_hero(&db, 1, 1, 3003).await;
    let manager = RougeManager::new(1);
    manager.select_difficulty(&db, 1, 1, &[], false).await.unwrap();
    manager.select_style(&db, 1, 1).await.unwrap();
    manager.select_heroes(&db, 1, &[3003], 0).await.unwrap();
    let run = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    (db, manager, run)
}

fn saved_state(layer: i32, quest: i32, progress: i32) -> MiddleState {
    MiddleState { pieces: vec![], entrust_id: quest, entrust_progress: progress,
        completed_entrusts: vec![], middle_layer_id: layer }
}

#[tokio::test]
async fn story_followups_need_the_matching_completed_quest_in_each_area() {
    let (_, _, original) = started().await;
    let tables = config::configs::get();
    for layer in [111, 121, 131, 141] {
        let mut run = original.clone();
        run.map_type = MAP_TYPE_MIDDLE;
        run.middle_layer_id = layer;
        run.middle_state = "{}".into();
        let state = middle_state(&run);
        assert!(state.pieces.iter().all(|piece| piece.id
            .and_then(|id| tables.rouge_piece.get(id))
            .is_none_or(|row| row.entrust_type != 4)));
        if layer != 141 {
            assert!(state.pieces.iter().any(|piece| piece.id
                .and_then(|id| tables.rouge_piece.get(id))
                .is_some_and(|row| matches!(row.entrust_type, 2 | 3))),
                "ordinary quest offers must remain available");
        }
    }
    for &(quest, followup) in &special_events::STORY_FOLLOWUPS {
        let mut run = original.clone();
        run.map_type = MAP_TYPE_MIDDLE;
        run.middle_layer_id = followup / 10000;
        run.middle_state = serde_json::to_string(&saved_state(quest / 10000, quest, 0)).unwrap();
        let incomplete = middle_state(&run);
        assert_eq!(incomplete.entrust_id, quest);
        assert!(!incomplete.pieces.iter().any(|piece| piece.id == Some(followup)));
        run.middle_state = serde_json::to_string(&saved_state(quest / 10000, quest, 1)).unwrap();
        let complete = middle_state(&run);
        assert_eq!(complete.entrust_id, 0);
        assert!(complete.completed_entrusts.contains(&quest));
        assert_eq!(complete.pieces.iter().filter(|piece| piece.id == Some(followup)).count(), 1);
        run.middle_state = serde_json::to_string(&complete).unwrap();
        let reconnected = middle_state(&run);
        assert_eq!(reconnected.pieces.iter().filter(|piece| piece.id == Some(followup)).count(), 1);
    }
}

#[tokio::test]
async fn story_followups_remove_unearned_old_piece_without_touching_other_save_fields() {
    let (db, manager, _) = started().await;
    let old = serde_json::json!({"pieces": [
        {"index": 1, "id": 1310101, "talk_id": 1310101, "select_id": 0, "finish": false},
        {"index": 2, "id": 1310432, "talk_id": 1310432, "select_id": 0, "finish": false}
    ], "entrust_id": 0, "entrust_progress": 0, "completed_entrusts": [],
       "middle_layer_id": 131, "future_field": {"keep": 7}});
    sqlx::query("UPDATE user_rouge_run SET map_type=2, layer_id=131, middle_layer_id=131, position_index=2, middle_state=? WHERE user_id=1 AND season=1")
        .bind(old.to_string()).execute(&db).await.unwrap();
    let map = manager.original_info(&db, 1).await.unwrap().rouge_info.unwrap().map_info.unwrap();
    let middle = map.middle_layer_info.unwrap();
    assert_eq!(middle.position_index, Some(0));
    assert!(middle.piece_info.iter().any(|piece| piece.id == Some(1310101)));
    assert!(!middle.piece_info.iter().any(|piece| piece.id == Some(1310432)));
    assert!(manager.piece_move(&db, 1, 131, 131, 2).await.is_err());
    let saved = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    let raw: serde_json::Value = serde_json::from_str(&saved.middle_state).unwrap();
    assert_eq!(raw["future_field"]["keep"], 7);
    assert_eq!(saved.position_index, 0);
    manager.original_info(&db, 1).await.unwrap();
    let again = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    assert_eq!(saved.middle_state, again.middle_state);
}

#[tokio::test]
async fn story_followups_potion_selection_persists_and_is_only_claimed_once() {
    let (db, manager, _) = started().await;
    let previous = saved_state(131, 1310231, 1);
    sqlx::query("UPDATE user_rouge_run SET map_type=2, layer_id=141, middle_layer_id=141, position_index=0, middle_state=? WHERE user_id=1 AND season=1")
        .bind(serde_json::to_string(&previous).unwrap()).execute(&db).await.unwrap();
    let info = manager.original_info(&db, 1).await.unwrap().rouge_info.unwrap();
    let middle = info.map_info.unwrap().middle_layer_info.unwrap();
    let index = middle.piece_info.iter().find(|piece| piece.id == Some(1410431)).unwrap().index.unwrap();
    manager.piece_move(&db, 1, 141, 141, index).await.unwrap();
    let map = manager.piece_talk_select(&db, 1, 141, 141, index, 1410431).await.unwrap();
    assert_eq!(map.cur_interactive.as_deref(), Some("1#11110069"));
    let offer: serde_json::Value = serde_json::from_str(map.interactive_json.as_deref().unwrap()).unwrap();
    assert_eq!(offer["dropSelectNum"], 1);
    let offered = offer["dropCollectList"].as_array().unwrap();
    assert_eq!(offered.len(), 6);
    assert!(offered.iter().all(|id| matches!(id.as_i64(), Some(8250007 | 8250009 | 8250011 | 8250013 | 8250015 | 8250017))));
    let resumed = manager.original_info(&db, 1).await.unwrap().rouge_info.unwrap().map_info.unwrap();
    assert_eq!(resumed.interactive_json, map.interactive_json);
    let (_, items, _, _) = manager.select_drop(&db, 1, &[0]).await.unwrap();
    assert_eq!(items.len(), 1);
    assert!(manager.select_drop(&db, 1, &[0]).await.is_err());
    let saved = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    let bag: bag::RunBag = serde_json::from_str(&saved.bag).unwrap();
    assert_eq!(bag.items.iter().filter(|item| item.item_id == items[0]).count(), 1);
}

#[tokio::test]
async fn story_followups_random_precise_reward_is_not_silently_lost() {
    let (db, manager, _) = started().await;
    let previous = saved_state(111, 1110231, 1);
    sqlx::query("UPDATE user_rouge_run SET map_type=2, layer_id=121, middle_layer_id=121, position_index=0, middle_state=? WHERE user_id=1 AND season=1")
        .bind(serde_json::to_string(&previous).unwrap()).execute(&db).await.unwrap();
    let map = manager.original_info(&db, 1).await.unwrap().rouge_info.unwrap().map_info.unwrap();
    let index = map.middle_layer_info.unwrap().piece_info.iter()
        .find(|piece| piece.id == Some(1210431)).unwrap().index.unwrap();
    manager.piece_move(&db, 1, 121, 121, index).await.unwrap();
    let before = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    manager.piece_talk_select(&db, 1, 121, 121, index, 1210431).await.unwrap();
    let after = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    let a: bag::RunBag = serde_json::from_str(&before.bag).unwrap();
    let b: bag::RunBag = serde_json::from_str(&after.bag).unwrap();
    assert_eq!(b.items.len(), a.items.len() + 1);
    assert_eq!(artifact_rules::collection_rarity(b.items.last().unwrap().item_id), Some(2));
    assert!(manager.piece_talk_select(&db, 1, 121, 121, index, 1210431).await.is_err());
}

#[tokio::test]
async fn all_configured_fixed_quest_rewards_are_granted_once() {
    for (quest, followup, reward) in [
        (1110232, 1210432, 8220052),
        (1210231, 1310431, 8220051),
        (1210232, 1310432, 8330418),
        (1210233, 1310433, 8220516),
        (1310232, 1410432, 8220820),
        (1310233, 1410433, 8320207),
    ] {
        let (db, manager, _) = started().await;
        let layer = followup / 10000;
        let previous = saved_state(quest / 10000, quest, 1);
        sqlx::query("UPDATE user_rouge_run SET map_type=2, layer_id=?, middle_layer_id=?, position_index=0, middle_state=? WHERE user_id=1 AND season=1")
            .bind(layer).bind(layer).bind(serde_json::to_string(&previous).unwrap())
            .execute(&db).await.unwrap();
        let map = manager.original_info(&db, 1).await.unwrap().rouge_info.unwrap().map_info.unwrap();
        let index = map.middle_layer_info.unwrap().piece_info.iter()
            .find(|piece| piece.id == Some(followup)).unwrap().index.unwrap();
        manager.piece_move(&db, 1, layer, layer, index).await.unwrap();
        let before = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
        manager.piece_talk_select(&db, 1, layer, layer, index, followup).await.unwrap();
        let after = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
        let before_bag: bag::RunBag = serde_json::from_str(&before.bag).unwrap();
        let after_bag: bag::RunBag = serde_json::from_str(&after.bag).unwrap();
        assert_eq!(after_bag.items.len(), before_bag.items.len() + 1, "dialogue {followup}");
        assert_eq!(after_bag.items.last().unwrap().item_id, reward, "dialogue {followup}");
        assert!(after.team_exp > before.team_exp, "dialogue {followup} also grants experience");
        assert!(manager.piece_talk_select(&db, 1, layer, layer, index, followup).await.is_err());
    }
}

#[tokio::test]
async fn catalyst_disk_pools_follow_the_selected_style_and_restore_legacy_runs() {
    let (db, manager, original) = started().await;
    let tables = config::configs::get();
    for (style, tag, ordinary, advanced) in [
        (5, 4, 8140401, 8240402), (6, 5, 8140501, 8240502)
    ] {
        for version in [0, 1] {
            let mut run = original.clone();
            let mut details = flow::details(&run);
            details.catalyst_style = Some(style);
            details.collection_pool_version = version;
            details.outside_genius = Some(vec![]);
            run.details = serde_json::to_string(&details).unwrap();
            let pool = flow::eligible_collections(&run).unwrap();
            assert!(pool.contains(&ordinary) && pool.contains(&advanced));
            assert!(pool.contains(&8150006), "ordinary non-disk rewards stay available");
            if version > 0 {
                assert!(!pool.contains(&8320408), "style must not unlock unrelated Genius 401 items");
            }
            if version == 0 {
                for id in tables.rouge_drop_group.iter().map(|row| row.collection_id)
                    .chain(tables.rouge_goods.iter().map(|row| row.creator))
                    .chain(tables.rouge_repair_shop.iter().map(|row| row.collection_id))
                    .chain(tables.rouge_collection_unlock.iter().map(|row| row.id))
                    .filter(|id| !collection_shapes::is_enchant_item(*id))
                {
                    assert!(pool.contains(&id), "legacy non-disk item {id} was filtered");
                }
            }
            for seed in 0..64 {
                run.seed = seed;
                for drop_id in [11110026, 11110054, 1015] {
                    let offer = drop_state(&run, drop_id, tables).unwrap();
                    for id in offer.offers {
                        assert!(!collection_shapes::is_enchant_item(id)
                            || artifact_rules::collection_tags(id).contains(&tag));
                    }
                }
            }
        }
    }
    sqlx::query("UPDATE user_rouge_start SET style=5 WHERE user_id=1 AND season=1")
        .execute(&db).await.unwrap();
    let mut old = flow::details(&original);
    old.catalyst_style = None;
    old.outside_genius = Some(vec![]);
    sqlx::query("UPDATE user_rouge_run SET details=? WHERE user_id=1 AND season=1")
        .bind(serde_json::to_string(&old).unwrap()).execute(&db).await.unwrap();
    manager.original_info(&db, 1).await.unwrap();
    let restored = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    assert_eq!(flow::details(&restored).catalyst_style, Some(5));
    assert!(flow::eligible_collections(&restored).unwrap().contains(&8140401));
    assert!(!rouge::list_genius(&db, 1, 1).await.unwrap().contains(&401));
}
