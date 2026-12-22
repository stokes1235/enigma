use super::*;

const FOCUS_TASK_TYPE: u32 = 76; // TaskEnum.TaskType.Abyss in the client.
const ACTIVITY: i32 = 14010;

async fn database() -> SqlitePool {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);
    let db = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    database::run_migrations(&db).await.unwrap();
    sqlx::query("INSERT INTO users (id, username, created_at, updated_at) VALUES (1, 'focus-rewards', 0, 0)")
        .execute(&db).await.unwrap();
    db
}

async fn save_stars(db: &SqlitePool, activity: i32, stars: [i32; 3]) {
    for (stage, star) in stars.into_iter().enumerate() {
        sqlx::query("INSERT INTO user_activity229_stages (user_id, activity_id, stage_id, star, max_star) VALUES (1, ?, ?, ?, ?) ON CONFLICT(user_id, activity_id, stage_id) DO UPDATE SET star=excluded.star, max_star=MAX(max_star,excluded.max_star)")
            .bind(activity).bind(stage as i32 + 1).bind(star).bind(star)
            .execute(db).await.unwrap();
    }
}

fn task(info: &GetTaskInfoReply, id: i32) -> &Task {
    info.task_info
        .iter()
        .find(|task| task.id == id)
        .unwrap_or_else(|| panic!("missing focused flashback task {id}"))
}

#[tokio::test]
async fn focus_rewards_backfill_the_uploaded_twelve_star_panel_and_isolate_seasons() {
    let db = database().await;
    save_stars(&db, ACTIVITY, [4, 4, 4]).await;
    let info = TaskManager::new(1)
        .get_info(&db, vec![FOCUS_TASK_TYPE])
        .await
        .unwrap();
    for id in 760049..=760058 {
        let row = task(&info, id);
        assert_eq!(row.r#type, Some(FOCUS_TASK_TYPE as i32));
        assert!(row.has_finished, "task {id}");
        assert_eq!(row.finish_count, Some(0));
    }
    assert_eq!(task(&info, 760049).progress, 12);
    for id in 760029..=760038 {
        assert_eq!(task(&info, id).progress, 0, "old season {id}");
        assert!(!task(&info, id).has_finished);
    }
}

#[tokio::test]
async fn focus_rewards_enforce_each_threshold_and_all_stage_combinations() {
    for (stars, total, blue, white) in [
        ([0, 0, 0], 0, false, false),
        ([1, 0, 0], 1, false, false),
        ([2, 0, 0], 2, false, false),
        ([4, 2, 4], 10, false, false),
        ([4, 3, 3], 10, false, true),
        ([4, 4, 3], 11, true, true),
        ([4, 4, 4], 12, true, true),
    ] {
        let db = database().await;
        save_stars(&db, ACTIVITY, stars).await;
        // Neither an unrelated season nor an unconfigured stage counts.
        save_stars(&db, 138521, [4, 4, 4]).await;
        sqlx::query("INSERT INTO user_activity229_stages (user_id,activity_id,stage_id,star,max_star) VALUES (1,14010,99,4,4)")
            .execute(&db).await.unwrap();
        let info = TaskManager::new(1)
            .get_info(&db, vec![FOCUS_TASK_TYPE])
            .await
            .unwrap();
        assert_eq!(task(&info, 760049).progress, total, "stars {stars:?}");
        assert_eq!(task(&info, 760049).has_finished, total >= 12);
        assert_eq!(task(&info, 760050).has_finished, blue);
        assert_eq!(task(&info, 760051).has_finished, white);
        for (id, threshold) in [(760052, 2), (760053, 4), (760054, 6), (760055, 9)] {
            assert_eq!(task(&info, id).has_finished, total >= threshold);
        }
        for (index, id) in (760056..=760058).enumerate() {
            assert_eq!(task(&info, id).has_finished, stars[index] >= 1);
        }
    }
}

#[tokio::test]
async fn focus_rewards_claim_backfills_without_a_task_refresh_and_grants_items_once() {
    let db = database().await;
    save_stars(&db, ACTIVITY, [4, 4, 4]).await;
    let mut manager = TaskManager::new(1);
    let gold = manager.finish(&db, 760049).await.unwrap();
    assert_eq!(gold.material_changes, [(1, 180007, 1)]);
    assert_eq!(gold.reply.finish_count, Some(1));
    manager.sync_login(&db, false).await.unwrap();
    let info = manager.get_info(&db, vec![FOCUS_TASK_TYPE]).await.unwrap();
    assert!(!task(&info, 760049).has_finished);
    assert_eq!(task(&info, 760049).finish_count, Some(1));
    assert!(manager.finish(&db, 760049).await.is_err());
    let rest = manager
        .finish_all(&db, FOCUS_TASK_TYPE as i32, None, vec![], Some(ACTIVITY))
        .await
        .unwrap();
    assert_eq!(rest.task_info.len(), 9);
    for expected in [
        (1, 180006, 1),
        (1, 180005, 1),
        (1, 140120, 3),
        (1, 510010, 5),
        (2, 28, 9600),
    ] {
        assert!(
            rest.material_changes.contains(&expected),
            "missing reward {expected:?}"
        );
    }
    let empty = manager
        .finish_all(&db, FOCUS_TASK_TYPE as i32, None, vec![], Some(ACTIVITY))
        .await
        .unwrap();
    assert!(empty.task_info.is_empty());
    assert!(empty.material_changes.is_empty());
    let item = database::db::game::items::get_item(&db, 1, 180007)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(item.quantity, 1);
}

#[tokio::test]
async fn focus_rewards_bulk_claim_also_backfills_without_a_task_refresh() {
    let db = database().await;
    save_stars(&db, ACTIVITY, [4, 4, 4]).await;
    let claim = TaskManager::new(1)
        .finish_all(&db, FOCUS_TASK_TYPE as i32, None, vec![], Some(ACTIVITY))
        .await
        .unwrap();
    assert_eq!(claim.task_info.len(), 10);
    assert!(claim.material_changes.contains(&(1, 180007, 1)));
}

#[tokio::test]
async fn focus_rewards_settlement_is_immediate_and_reset_cannot_combine_reused_teams() {
    let db = database().await;
    let mut manager = TaskManager::new(1);
    for stage in 1..=3 {
        crate::activity::ActivityManager::new(1)
            .finish_act229_battle(&db, ACTIVITY, stage, 10, 4, &[])
            .await
            .unwrap();
        // Replaying the same stage must not add another four stars.
        crate::activity::ActivityManager::new(1)
            .finish_act229_battle(&db, ACTIVITY, stage, 9, 4, &[])
            .await
            .unwrap();
        let progress: Option<i32> = sqlx::query_scalar(
            "SELECT progress FROM user_tasks WHERE user_id=1 AND task_id=760049",
        )
        .fetch_optional(&db)
        .await
        .unwrap();
        assert_eq!(progress, Some(4));
        crate::activity::ActivityManager::new(1)
            .reset_act229_stage(&db, ACTIVITY, stage)
            .await
            .unwrap();
    }
    let info = manager.get_info(&db, vec![FOCUS_TASK_TYPE]).await.unwrap();
    assert!(!task(&info, 760049).has_finished);
    assert!(!task(&info, 760050).has_finished);
    assert!(!task(&info, 760051).has_finished);
    assert!(task(&info, 760053).has_finished);
    save_stars(&db, ACTIVITY, [4, 4, 4]).await;
    manager.get_info(&db, vec![FOCUS_TASK_TYPE]).await.unwrap();
    crate::activity::ActivityManager::new(1)
        .reset_act229_stage(&db, ACTIVITY, 1)
        .await
        .unwrap();
    let gold = manager.finish(&db, 760049).await.unwrap();
    assert_eq!(gold.material_changes, [(1, 180007, 1)]);
}

#[tokio::test]
async fn focus_rewards_star_and_task_writes_roll_back_together() {
    let db = database().await;
    sqlx::query("CREATE TRIGGER fail_focus_tasks BEFORE INSERT ON user_tasks WHEN NEW.type_id=76 BEGIN SELECT RAISE(ABORT, 'focus task failure'); END")
        .execute(&db).await.unwrap();
    assert!(
        crate::activity::ActivityManager::new(1)
            .finish_act229_battle(&db, ACTIVITY, 1, 10, 4, &[])
            .await
            .is_err()
    );
    let count: i32 =
        sqlx::query_scalar("SELECT COUNT(*) FROM user_activity229_stages WHERE user_id=1")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn focus_rewards_cannot_be_completed_by_the_read_task_command() {
    let db = database().await;
    let mut manager = TaskManager::new(1);
    manager.get_info(&db, vec![FOCUS_TASK_TYPE]).await.unwrap();
    assert!(manager.finish_read(&db, Some(760049)).await.is_err());
    assert!(manager.finish_read(&db, Some(760050)).await.is_err());
    assert!(manager.finish(&db, 760049).await.is_err());
    assert!(manager.finish(&db, 760050).await.is_err());
}

#[tokio::test]
async fn focus_rewards_login_backfills_saved_stars_for_existing_accounts() {
    let db = database().await;
    save_stars(&db, ACTIVITY, [4, 4, 4]).await;
    let updated = TaskManager::new(1).sync_login(&db, false).await.unwrap();
    let focus = updated
        .iter()
        .filter(|task| task.type_id == FOCUS_TASK_TYPE as i32)
        .collect::<Vec<_>>();
    assert_eq!(focus.len(), 10);
    assert!(focus.iter().all(|task| task.has_finished));
}

#[tokio::test]
async fn focus_rewards_failed_item_grant_rolls_back_the_claim_and_allows_retry() {
    let db = database().await;
    save_stars(&db, ACTIVITY, [4, 4, 4]).await;
    let mut manager = TaskManager::new(1);
    sqlx::query("CREATE TRIGGER fail_focus_reward BEFORE INSERT ON items WHEN NEW.item_id=180007 BEGIN SELECT RAISE(ABORT,'focus reward failure'); END")
        .execute(&db).await.unwrap();
    assert!(manager.finish(&db, 760049).await.is_err());
    let saved = task_db::get_by_id(&db, 1, 760049).await.unwrap().unwrap();
    assert_eq!(saved.finish_count, 0);
    assert!(saved.has_finished);
    assert!(
        database::db::game::items::get_item(&db, 1, 180007)
            .await
            .unwrap()
            .is_none()
    );
    sqlx::query("DROP TRIGGER fail_focus_reward")
        .execute(&db)
        .await
        .unwrap();
    manager.finish(&db, 760049).await.unwrap();
    assert_eq!(
        database::db::game::items::get_item(&db, 1, 180007)
            .await
            .unwrap()
            .unwrap()
            .quantity,
        1
    );
}
