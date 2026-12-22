use crate::collection::CollectionManager;
use database::db::game::achievements;
use sqlx::{SqlitePool, sqlite::SqlitePoolOptions};

async fn db() -> SqlitePool {
    let _ = config::init(&format!(
        "{}/../data/excel2json",
        env!("CARGO_MANIFEST_DIR")
    ));
    let db = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    database::run_migrations(&db).await.unwrap();
    sqlx::query("INSERT INTO users (id,username,level,created_at,updated_at) VALUES (1,'achievement-progress',80,0,0),(2,'achievement-isolation',1,0,0)")
        .execute(&db).await.unwrap();
    db
}

async fn progress(db: &SqlitePool, id: i32) -> sonettobuf::AchievementTaskInfo {
    CollectionManager::new(1)
        .achievement_info(db)
        .await
        .unwrap()
        .infos
        .into_iter()
        .find(|a| a.id == Some(id))
        .unwrap_or_else(|| panic!("missing achievement {id}"))
}

#[tokio::test]
async fn achievements_backfill_hero_growth_equipment_and_player_level_without_profile_row() {
    let db = db().await;
    sqlx::query("INSERT INTO heroes (uid,user_id,hero_id,create_time,level,exp,rank,breakthrough,skin,faith,active_skill_level,ex_skill_level,talent) VALUES (1,1,3003,0,121,0,4,0,300301,100000,1,1,10),(2,1,3005,0,120,0,3,0,300501,0,1,1,9),(3,2,3007,0,160,0,4,0,300701,100000,1,1,15)")
        .execute(&db).await.unwrap();
    sqlx::query("INSERT INTO equipment(uid,user_id,equip_id,level,count,created_at,updated_at) VALUES (1,1,3101,60,1,0,0),(2,1,3102,59,1,0,0)")
        .execute(&db).await.unwrap();
    for id in [10000101, 10000501, 10000701, 10001001, 10000901] {
        let a = progress(&db, id).await;
        assert_eq!(a.has_finish, Some(true), "achievement {id}");
        assert!(a.finish_time.unwrap_or_default() > 0);
    }
    for id in [10000502, 10000702, 10001002, 10000902] {
        let a = progress(&db, id).await;
        assert_eq!(a.progress, Some(1), "achievement {id}");
        assert_eq!(a.has_finish, Some(false));
    }
}

#[tokio::test]
async fn achievements_count_distinct_completed_episodes_not_replays_or_other_players() {
    let db = db().await;
    let task = config::get().achievement_task.get(20000601).unwrap();
    let ids: Vec<i32> = task
        .listener_param
        .split('#')
        .map(|s| s.parse().unwrap())
        .collect();
    for id in ids.iter().take(3) {
        let episode = config::get().episode.get(*id).unwrap();
        sqlx::query("INSERT INTO user_dungeons(user_id,chapter_id,episode_id,star,created_at,updated_at) VALUES (1,?,?,1,0,0)")
            .bind(episode.chapter_id).bind(id).execute(&db).await.unwrap();
    }
    let a = progress(&db, task.id).await;
    assert_eq!(a.progress, Some(3));
    assert_eq!(a.has_finish, Some(false));
    let id = *ids.last().unwrap();
    let chapter = config::get().episode.get(id).unwrap().chapter_id;
    sqlx::query("INSERT INTO user_dungeons(user_id,chapter_id,episode_id,star,created_at,updated_at) VALUES (2,?,?,2,0,0)")
        .bind(chapter).bind(id).execute(&db).await.unwrap();
    assert_eq!(progress(&db, task.id).await.progress, Some(3));
    sqlx::query("INSERT INTO user_dungeons(user_id,chapter_id,episode_id,star,created_at,updated_at) VALUES (1,?,?,1,0,0)")
        .bind(chapter).bind(id).execute(&db).await.unwrap();
    assert_eq!(progress(&db, task.id).await.has_finish, Some(true));
}

#[tokio::test]
async fn achievements_repair_legacy_completion_and_keep_read_flags_and_first_finish_time() {
    let db = db().await;
    sqlx::query("INSERT INTO user_achievements(user_id,achievement_id,progress,has_finish,is_new,finish_time,created_at,updated_at) VALUES (1,10000501,4,0,0,0,1,1),(1,10000701,1,1,0,123,1,1)")
        .execute(&db).await.unwrap();
    let first = progress(&db, 10000501).await;
    assert_eq!(first.progress, Some(1));
    assert_eq!(first.has_finish, Some(true));
    assert_eq!(first.new, Some(true));
    achievements::clear_new_flags(&db, 1, vec![10000501])
        .await
        .unwrap();
    let later = progress(&db, 10000501).await;
    assert_eq!(later.new, Some(false));
    assert_eq!(later.finish_time, first.finish_time);
    let old = progress(&db, 10000701).await;
    assert_eq!(old.new, Some(false));
    assert_eq!(old.finish_time, Some(123));
}

#[tokio::test]
async fn achievements_complete_dependencies_from_saved_finished_children() {
    let db = db().await;
    for id in [41040102, 41040202, 41040302] {
        let goal = config::get().achievement_task.get(id).unwrap().max_progress;
        sqlx::query("INSERT INTO user_achievements(user_id,achievement_id,progress,has_finish,is_new,finish_time,created_at,updated_at) VALUES (1,?,?,1,0,123,1,1)")
            .bind(id).bind(goal).execute(&db).await.unwrap();
    }
    let a = progress(&db, 41040402).await;
    assert_eq!(a.progress, Some(3));
    assert_eq!(a.has_finish, Some(true));
    let repeated = progress(&db, 41040402).await;
    assert_eq!(a.finish_time, repeated.finish_time);
}

#[tokio::test]
async fn achievements_require_every_configured_battle_star_and_keep_earned_completion() {
    let db = db().await;
    let episodes = config::get()
        .episode
        .iter()
        .filter(|ep| ep.chapter_id == 101 && ep.battle_id > 0)
        .collect::<Vec<_>>();
    assert!(!episodes.is_empty());
    for (i, ep) in episodes.iter().enumerate() {
        let full = 1 + config::get()
            .battle
            .get(ep.battle_id)
            .unwrap()
            .advanced_condition
            .split('|')
            .filter(|v| !v.is_empty())
            .count() as i32;
        sqlx::query("INSERT INTO user_dungeons(user_id,chapter_id,episode_id,star,created_at,updated_at) VALUES (1,101,?,?,0,0)")
            .bind(ep.id).bind(if i==0 {full-1}else{full}).execute(&db).await.unwrap();
    }
    assert_eq!(progress(&db, 20000101).await.has_finish, Some(false));
    sqlx::query("UPDATE user_dungeons SET star=20 WHERE user_id=1 AND chapter_id=101")
        .execute(&db)
        .await
        .unwrap();
    let done = progress(&db, 20000101).await;
    assert_eq!(done.has_finish, Some(true));
    sqlx::query("UPDATE user_dungeons SET star=0 WHERE user_id=1")
        .execute(&db)
        .await
        .unwrap();
    let retained = progress(&db, 20000101).await;
    assert_eq!(retained.has_finish, Some(true));
    assert_eq!(retained.finish_time, done.finish_time);
}

#[tokio::test]
async fn achievements_count_each_beryl_plot_once_and_can_resume_after_relogin() {
    use crate::task::TaskEvent;
    let db = db().await;
    let task = config::get().achievement_task.get(41360801).unwrap();
    let groups = task
        .listener_param
        .split('#')
        .map(|v| v.parse::<i32>().unwrap())
        .collect::<Vec<_>>();
    let mut manager = CollectionManager::new(1);
    for _ in 0..4 {
        manager
            .sync_task_event(
                &db,
                TaskEvent::HeroStoryPlotFinish {
                    activity_id: 0,
                    plot_group_id: groups[0],
                },
            )
            .await
            .unwrap();
    }
    assert_eq!(progress(&db, task.id).await.progress, Some(1));
    for group in groups.iter().skip(1) {
        CollectionManager::new(1)
            .sync_task_event(
                &db,
                TaskEvent::HeroStoryPlotFinish {
                    activity_id: 0,
                    plot_group_id: *group,
                },
            )
            .await
            .unwrap();
    }
    let done = progress(&db, task.id).await;
    assert_eq!(done.progress, Some(6));
    assert_eq!(done.has_finish, Some(true));
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM user_achievement_facts WHERE user_id=1 AND kind='hero_plot'"
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        6
    );
    assert_eq!(progress(&db, task.id).await.finish_time, done.finish_time);
}

#[tokio::test]
async fn achievements_push_growth_after_initial_info_and_do_not_push_unchanged_snapshots() {
    let db = db().await;
    let mut manager = CollectionManager::new(1);
    assert!(
        manager
            .reconcile_achievement_progress(&db)
            .await
            .unwrap()
            .is_none()
    );
    manager.achievement_info(&db).await.unwrap();
    sqlx::query("INSERT INTO equipment(uid,user_id,equip_id,level,count,created_at,updated_at) VALUES (1,1,3101,60,1,0,0)").execute(&db).await.unwrap();
    let push = manager
        .reconcile_achievement_progress(&db)
        .await
        .unwrap()
        .unwrap();
    let equip = push.infos.iter().find(|a| a.id == Some(10000901)).unwrap();
    assert_eq!(equip.has_finish, Some(true));
    assert_eq!(equip.new, Some(true));
    assert!(
        manager
            .reconcile_achievement_progress(&db)
            .await
            .unwrap()
            .is_none()
    );
    manager
        .read_new_achievement(&db, vec![10000901])
        .await
        .unwrap();
    assert!(
        manager
            .reconcile_achievement_progress(&db)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn achievements_focus_uses_current_stars_and_exact_configured_activity() {
    let db = db().await;
    let mut stages = config::get()
        .activity229_episode
        .iter()
        .filter(|r| r.activity_id == 13601)
        .map(|r| r.stage)
        .collect::<std::collections::BTreeSet<_>>();
    assert!(!stages.is_empty());
    for stage in &stages {
        sqlx::query("INSERT INTO user_activity229_stages(user_id,activity_id,stage_id,star,max_star) VALUES (1,13601,?,0,4),(1,14010,?,4,4)")
            .bind(stage).bind(stage).execute(&db).await.unwrap();
    }
    assert_eq!(progress(&db, 41310601).await.progress, Some(0));
    for stage in stages.iter().take(3) {
        sqlx::query("UPDATE user_activity229_stages SET star=1 WHERE user_id=1 AND activity_id=13601 AND stage_id=?").bind(stage).execute(&db).await.unwrap();
    }
    let total = stages.len().min(3) as i32;
    assert_eq!(progress(&db, 41310601).await.progress, Some(total));
    stages.clear();
}

#[tokio::test]
async fn achievements_mane_best_scores_and_repeat_game_counts_use_separate_dimensions() {
    use database::db::game::activity_state::ActivityStateKind;
    let db = db().await;
    for kind in [1, 2, 3] {
        let stage = config::get()
            .activity128_stage
            .iter()
            .find(|s| s.r#type == kind)
            .unwrap();
        sqlx::query("INSERT INTO user_activity_state(user_id,activity_id,kind,entry_id,state,progress) VALUES (1,?,?,?,280000,280000)")
            .bind(stage.activity_id).bind(ActivityStateKind::Act128BossScore.id()).bind(stage.stage).execute(&db).await.unwrap();
    }
    let stage = config::get()
        .activity128_stage
        .iter()
        .find(|s| s.r#type == 1)
        .unwrap();
    for _ in 0..2 {
        let mut tx = db.begin().await.unwrap();
        achievements::record_mane_score_in_transaction(
            &mut tx,
            1,
            stage.activity_id,
            stage.stage,
            280000,
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
    }
    for id in [41040102, 41040202, 41040302, 41040402] {
        assert_eq!(progress(&db, id).await.has_finish, Some(true));
    }
    // Old bests plus new attempts must work before opening achievement info.
    assert_eq!(progress(&db, 30001102).await.progress, Some(3));
    assert_eq!(progress(&db, 30001102).await.has_finish, Some(true));
}

#[tokio::test]
async fn achievements_do_not_count_an_uncommitted_room_edit() {
    let db = db().await;
    let building = config::get()
        .room_building
        .iter()
        .filter(|b| b.build_degree > 0)
        .max_by_key(|b| b.build_degree)
        .unwrap();
    let number = (800 + building.build_degree - 1) / building.build_degree;
    for uid in 1..=number {
        sqlx::query("INSERT INTO user_buildings(uid,user_id,define_id,in_use,created_at,updated_at) VALUES (?,1,?,1,0,0)")
            .bind(uid).bind(building.id).execute(&db).await.unwrap();
    }
    let previous = serde_json::to_string(&sonettobuf::GetRoomInfoReply::default()).unwrap();
    sqlx::query("INSERT INTO user_room_state(user_id,edit_snapshot) VALUES (1,?)")
        .bind(previous)
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(progress(&db, 20001101).await.has_finish, Some(false));
    sqlx::query("UPDATE user_room_state SET edit_snapshot=NULL WHERE user_id=1")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(progress(&db, 20001101).await.has_finish, Some(true));
}

#[tokio::test]
async fn achievements_ignore_nonpositive_cumulative_events() {
    use crate::task::TaskEvent;
    let db = db().await;
    let mut manager = CollectionManager::new(1);
    for amount in [0, -1] {
        manager
            .sync_task_event(
                &db,
                TaskEvent::CurrencyDec {
                    currency_id: 4,
                    amount,
                },
            )
            .await
            .unwrap();
    }
    assert_eq!(progress(&db, 90000301).await.progress, Some(0));
    manager
        .sync_task_event(
            &db,
            TaskEvent::CurrencyDec {
                currency_id: 4,
                amount: 100,
            },
        )
        .await
        .unwrap();
    assert_eq!(progress(&db, 90000301).await.progress, Some(100));
}

#[tokio::test]
async fn achievements_reconciliation_rolls_back_when_a_dependency_update_fails() {
    let db = db().await;
    for id in [41040102, 41040202, 41040302] {
        let goal = config::get().achievement_task.get(id).unwrap().max_progress;
        sqlx::query("INSERT INTO user_achievements(user_id,achievement_id,progress,has_finish,is_new,finish_time,created_at,updated_at) VALUES (1,?,?,1,0,123,1,1)").bind(id).bind(goal).execute(&db).await.unwrap();
    }
    sqlx::raw_sql("CREATE TRIGGER reject_achievement_completion BEFORE UPDATE ON user_achievements WHEN NEW.achievement_id=41040402 AND NEW.has_finish=1 BEGIN SELECT RAISE(ABORT,'achievement rollback'); END;")
        .execute(&db).await.unwrap();
    assert!(
        CollectionManager::new(1)
            .achievement_info(&db)
            .await
            .is_err()
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM user_achievements WHERE user_id=1")
            .fetch_one(&db)
            .await
            .unwrap(),
        3
    );
    sqlx::query("DROP TRIGGER reject_achievement_completion")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(progress(&db, 41040402).await.has_finish, Some(true));
}

#[tokio::test]
async fn achievements_backfill_distinct_finished_plots_already_saved_by_the_story_system() {
    let db = db().await;
    let task = config::get().achievement_task.get(41360801).unwrap();
    for id in task
        .listener_param
        .split('#')
        .map(|v| v.parse::<i32>().unwrap())
    {
        let group = config::get().hero_story_plot_group.get(id).unwrap();
        sqlx::query("INSERT INTO user_necrologist_story_plots(user_id,story_id,plot_id,state) VALUES (1,?,?,4)")
            .bind(group.story_id).bind(id).execute(&db).await.unwrap();
    }
    assert_eq!(progress(&db, task.id).await.progress, Some(6));
    assert_eq!(progress(&db, task.id).await.has_finish, Some(true));
}
