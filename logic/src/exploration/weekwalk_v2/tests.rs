use super::*;

#[tokio::test]
async fn weekwalk_40_next_period_rolls_at_boundary_with_all_eight_new_encounters() {
    let db = test_db().await;
    let current = common::config()
        .weekwalk_v2
        .schedule
        .iter()
        .find(|s| s.time_id == 22)
        .unwrap();
    let next = common::config()
        .weekwalk_v2
        .schedule
        .iter()
        .find(|s| s.time_id == 23)
        .unwrap();
    assert_eq!(current.end_time + 1, next.start_time);
    assert_eq!(
        info_at(&db, 1, current.end_time)
            .await
            .unwrap()
            .info
            .unwrap()
            .time_id,
        Some(22)
    );
    let first = info_at(&db, 1, next.start_time)
        .await
        .unwrap()
        .info
        .unwrap();
    assert_eq!(first.time_id, Some(23));
    assert_eq!(
        first
            .layer_infos
            .iter()
            .map(|l| l.id.unwrap())
            .collect::<Vec<_>>(),
        [1077, 1078, 1079, 1080]
    );
    assert_eq!(
        first
            .layer_infos
            .iter()
            .flat_map(|l| &l.battle_infos)
            .map(|b| b.battle_id.unwrap())
            .collect::<Vec<_>>(),
        [
            120402100, 120402200, 120402300, 120402400, 120402500, 120402600, 120402700, 120402800
        ]
    );
    assert_eq!(
        info_at(&db, 1, next.start_time)
            .await
            .unwrap()
            .info
            .unwrap(),
        first
    );
    let archives: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM user_weekwalk_v2_season_archives WHERE user_id=1 AND time_id=22",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(archives, 1);
    let seed = season_seed(next).unwrap();
    assert_eq!(seed.layers.iter().filter(|l| l.unlock).count(), 1);
    for layer in seed.layers {
        for battle in layer.battles {
            assert!(config::get().battle.get(battle.battle_id).is_some());
        }
    }
}

#[tokio::test]
async fn weekwalk_current_season_completes_eight_encounters_and_rewards_once() {
    let db = test_db().await;
    let schedule = common::config()
        .weekwalk_v2
        .schedule
        .iter()
        .find(|s| s.time_id == 22)
        .unwrap();
    let seed = ensure_at(&db, 1, schedule.start_time).await.unwrap();
    for (index, layer) in seed.layers.iter().enumerate() {
        for (side, battle) in layer.battles.iter().enumerate() {
            let context = BattleContext {
                time_id: 22,
                layer_id: layer.layer_id,
                element_id: battle.element_id,
                battle_id: battle.battle_id,
                hero_ids: vec![3003 + side as i32],
                choose_skill_ids: vec![],
            };
            let mut tasks = battle::dungeon::configured_fight_tasks(
                battle::catalog::BattleCatalog::new(config::get()),
                &config::get()
                    .weekwalk_ver2_cup
                    .iter()
                    .filter(|c| c.layer_id == layer.layer_id && c.fight_type == side as i32 + 1)
                    .flat_map(|c| c.cup_task.split('|'))
                    .map(|s| s.split_once('#').unwrap().1.parse().unwrap())
                    .collect::<Vec<_>>(),
            )
            .unwrap();
            for task in &mut tasks.tasks {
                task.status = Some(3);
            }
            let cups = earned_cups(&context, Some(&tasks));
            assert_eq!(cups.len(), 3);
            let fight = database::db::game::battle::create_fight_instance(
                &db,
                database::db::game::battle::NewFightInstance {
                    user_id: 1,
                    episode_id: EPISODE_ID,
                    battle_id: battle.battle_id,
                    multiplication: 1,
                    entry_cost: "{}",
                    checkpoint: "{}",
                    created_at: 0,
                },
            )
            .await
            .unwrap();
            let stats = sonettobuf::WeekwalkVer2SettleHeroInfo {
                hero_id: Some(context.hero_ids[0]),
                all_harm: Some(1200),
                single_high_harm: Some(700),
                ..Default::default()
            };
            complete_battle(&db, 1, &context, fight, true, &cups, &[stats])
                .await
                .unwrap();
            assert!(
                complete_battle(&db, 1, &context, fight, true, &cups, &[stats])
                    .await
                    .is_err()
            );
            let info = weekwalk_v2::get_weekwalk_v2_info(&db, 1).await.unwrap();
            let row = &info.layer_infos[index];
            assert_eq!(row.element_infos[side].finish, Some(true));
            assert_eq!(row.all_pass, Some(side == 1));
            if side == 0 {
                assert_eq!(row.element_infos[1].visible, Some(true));
            }
            if side == 1 && index + 1 < 4 {
                assert_eq!(info.layer_infos[index + 1].unlock, Some(true));
            }
        }
    }
    database::db::game::tasks::sync_weekwalk_v2_tasks(&db, 1)
        .await
        .unwrap();
    let manager = crate::task::TaskManager::new(1);
    // TaskManager has mutable cache state; reward claims below exercise persisted finish_count.
    let mut manager = manager;
    let list = manager.get_info(&db, vec![54]).await.unwrap();
    assert_eq!(list.task_info.len(), 24);
    assert!(list.task_info.iter().all(|t| t.has_finished));
    manager.finish(&db, 2610000).await.unwrap();
    assert!(manager.finish(&db, 2610000).await.is_err());
    let before = weekwalk_v2::get_weekwalk_v2_info(&db, 1).await.unwrap();
    let reset = reset_layer(&db, 1, 1073, 120393200).await.unwrap();
    assert_eq!(reset.battle_infos[0].status, Some(1));
    assert_eq!(reset.battle_infos[1].status, Some(0));
    assert_eq!(
        reset.battle_infos[1].cup_infos,
        before.layer_infos[0].battle_infos[1].cup_infos
    );
    assert!(reset.battle_infos[1].hero_ids.is_empty());
    let summary = settle_info(&db, 1).await.unwrap();
    assert_eq!(summary.harm_hero.unwrap().all_harm, Some(4800));
    assert_eq!(summary.harm_hero.unwrap().single_high_harm, Some(700));
    assert_eq!(summary.harm_hero.unwrap().battle_num, Some(4));
}

#[tokio::test]
async fn current_39_period_rolls_old_save_to_configured_layers() {
    let db = test_db().await;
    let schedules = &common::config().weekwalk_v2.schedule;
    info_at(&db, 1, schedules[0].start_time).await.unwrap();
    let now = 1_797_004_800_000; // 2026-12-12 00:00 UTC, inside the configured current period.
    let info = info_at(&db, 1, now).await.unwrap().info.unwrap();
    assert_eq!(info.time_id, Some(22));
    assert!((info.start_time.unwrap()..=info.end_time.unwrap()).contains(&now));
    assert_eq!(
        info.layer_infos
            .iter()
            .map(|l| l.id.unwrap())
            .collect::<Vec<_>>(),
        [1073, 1074, 1075, 1076]
    );
    assert_eq!(info.layer_infos[0].unlock, Some(true));
    assert_eq!(
        info.layer_infos[0].battle_infos[0].battle_id,
        Some(120393100)
    );
    assert_eq!(
        info.layer_infos[3].battle_infos[1].battle_id,
        Some(120393800)
    );
    assert!(info.layer_infos.iter().all(|l| l.finished == Some(false)));
    assert_eq!(info_at(&db, 1, now).await.unwrap().info.unwrap(), info);
    let archived: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM user_weekwalk_v2_season_archives WHERE user_id=1 AND time_id=21",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(archived, 1);
    let shallow_rows: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM user_weekwalk_info WHERE user_id=1")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(shallow_rows, 0);
}

async fn test_db() -> SqlitePool {
    crate::init_test_server_config();
    config::init(&format!(
        "{}/../data/excel2json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let db = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    database::run_migrations(&db).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at)
         VALUES (1, 'weekwalk-v2', 0, 0)",
    )
    .execute(&db)
    .await
    .unwrap();
    db
}

#[tokio::test]
async fn login_after_season_end_reads_progress_and_rejects_stale_actions() {
    let db = test_db().await;
    let season = common::config().weekwalk_v2.schedule.last().unwrap();
    info_at(&db, 1, season.end_time).await.unwrap();
    let layer = season.layers[0].layer_id;
    sqlx::query(
        "UPDATE user_weekwalk_v2_layers SET all_pass = 1, finished = 1
         WHERE user_id = 1 AND layer_id IN (?, ?)",
    )
    .bind(layer)
    .bind(season.layers[1].layer_id)
    .execute(&db)
    .await
    .unwrap();
    mark_finished_shown_at(&db, 1, layer, season.end_time)
        .await
        .unwrap();
    let saved = weekwalk_v2::get_weekwalk_v2_info(&db, 1).await.unwrap();

    let after = season.end_time + 1;
    for _ in 0..2 {
        let mut closed = info_at(&db, 1, after).await.unwrap().info.unwrap();
        assert_eq!(closed.pop_rule, Some(false));
        assert_eq!(closed.end_time, Some(season.end_time));
        assert_eq!(closed.layer_infos[0].show_finished, Some(true));
        closed.pop_rule = saved.pop_rule;
        assert_eq!(closed, saved);
    }
    assert!(matches!(
        mark_finished_shown_at(&db, 1, season.layers[1].layer_id, after).await,
        Err(AppError::InvalidRequest)
    ));
    assert!(matches!(
        choose_skill_at(&db, 1, 1, vec![], after).await,
        Err(AppError::InvalidRequest)
    ));
    assert_eq!(
        weekwalk_v2::get_weekwalk_v2_info(&db, 1).await.unwrap(),
        saved
    );
}

#[tokio::test]
async fn first_login_outside_season_returns_closed_window_without_creating_progress() {
    let db = test_db().await;
    let schedules = &common::config().weekwalk_v2.schedule;
    for (season, now) in [
        (&schedules[0], schedules[0].start_time - 1),
        (
            schedules.last().unwrap(),
            schedules.last().unwrap().end_time + 1,
        ),
    ] {
        let info = info_at(&db, 1, now).await.unwrap().info.unwrap();
        assert_eq!(info.time_id, Some(season.time_id));
        assert!(!(info.start_time.unwrap()..=info.end_time.unwrap()).contains(&now));
        assert_eq!(info.pop_rule, Some(false));
        assert!(info.layer_infos.is_empty());
    }
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM user_weekwalk_v2_info")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(rows, 0);
    let season = schedules.last().unwrap();
    let open = info_at(&db, 1, season.start_time)
        .await
        .unwrap()
        .info
        .unwrap();
    assert_eq!(open.layer_infos.len(), season.layers.len());
}

#[tokio::test]
async fn info_seeds_captured_season_and_preserves_progress() {
    let db = test_db().await;
    let schedule = &common::config().weekwalk_v2.schedule[0];

    let reply = info_at(&db, 1, schedule.start_time).await.unwrap();
    let info = reply.info.unwrap();
    assert_eq!(info.time_id, Some(21));
    assert_eq!(info.start_time, Some(1_793_527_200_000));
    assert_eq!(info.end_time, Some(1_796_119_199_999));
    assert_eq!(info.pop_rule, Some(true));
    assert!(info.snapshot_infos.is_empty());
    assert_eq!(
        info.layer_infos
            .iter()
            .map(|layer| (layer.id, layer.scene_id, layer.unlock))
            .collect::<Vec<_>>(),
        [
            (Some(1069), Some(41), Some(true)),
            (Some(1070), Some(42), Some(false)),
            (Some(1071), Some(43), Some(false)),
            (Some(1072), Some(44), Some(false)),
        ]
    );
    let expected = [
        (120384100, 400001),
        (120384200, 400002),
        (120384300, 400006),
        (120384400, 400007),
        (120384500, 400011),
        (120384600, 400012),
        (120384700, 400016),
        (120384800, 400017),
    ];
    for (layer_index, layer) in info.layer_infos.iter().enumerate() {
        assert_eq!(layer.all_pass, Some(false));
        assert_eq!(layer.finished, Some(false));
        assert_eq!(layer.show_finished, Some(false));
        assert_eq!(layer.params, None);
        assert_eq!(layer.battle_infos.len(), 2);
        assert_eq!(layer.element_infos.len(), 2);
        for (battle_index, battle) in layer.battle_infos.iter().enumerate() {
            let (battle_id, element_id) = expected[layer_index * 2 + battle_index];
            assert_eq!(battle.battle_id, Some(battle_id));
            assert_eq!(battle.status, Some(0));
            assert!(battle.hero_ids.is_empty());
            assert!(battle.choose_skill_ids.is_empty());
            assert_eq!(battle.hero_group_select, Some(0));
            assert_eq!(battle.element_id, Some(element_id));
            assert!(battle.cup_infos.is_empty());
            assert_eq!(battle.params, None);
            assert_eq!(
                layer.element_infos[battle_index],
                sonettobuf::WeekwalkVer2ElementInfo {
                    element_id: Some(element_id),
                    finish: Some(false),
                    index: Some(battle_index as i32 + 1),
                    visible: Some(battle_index == 0),
                }
            );
        }
    }
    let previous = info.prev_settle.unwrap();
    assert_eq!(previous.max_layer_id, Some(0));
    assert_eq!(previous.max_battle_id, Some(0));
    assert_eq!(previous.max_battle_index, Some(0));
    assert_eq!(previous.show, Some(false));
    assert_eq!(
        previous
            .layer_infos
            .iter()
            .map(|layer| layer.layer_id)
            .collect::<Vec<_>>(),
        [Some(1077), Some(1078), Some(1079), Some(1080)]
    );

    sqlx::query(
        "UPDATE user_weekwalk_v2_layers SET show_finished = 1
         WHERE user_id = 1 AND layer_id = 1069",
    )
    .execute(&db)
    .await
    .unwrap();
    let reloaded = info_at(&db, 1, schedule.start_time)
        .await
        .unwrap()
        .info
        .unwrap();
    assert_eq!(reloaded.layer_infos[0].show_finished, Some(true));
}

#[tokio::test]
async fn mark_finished_shown_persists_the_captured_layer_flag() {
    let db = test_db().await;
    let schedule = &common::config().weekwalk_v2.schedule[0];

    assert!(
        mark_finished_shown_at(&db, 1, 1069, schedule.start_time)
            .await
            .is_err()
    );
    sqlx::query(
        "UPDATE user_weekwalk_v2_layers SET all_pass = 1, finished = 1
         WHERE user_id = 1 AND layer_id = 1069",
    )
    .execute(&db)
    .await
    .unwrap();
    let reply = mark_finished_shown_at(&db, 1, 1069, schedule.start_time)
        .await
        .unwrap();
    assert_eq!(reply.layer_id, Some(1069));
    let info = info_at(&db, 1, schedule.start_time)
        .await
        .unwrap()
        .info
        .unwrap();
    assert_eq!(info.layer_infos[0].show_finished, Some(true));

    assert!(
        mark_finished_shown_at(&db, 1, 9999, schedule.start_time)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn change_group_persists_an_owned_group_for_the_captured_battle() {
    let db = test_db().await;
    let schedule = &common::config().weekwalk_v2.schedule[0];
    sqlx::query(
        "INSERT INTO hero_groups_common
         (user_id, group_id, created_at, updated_at) VALUES (1, 3, 0, 0)",
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at)
         VALUES (2, 'other-weekwalk-player', 0, 0)",
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO hero_groups_common
         (user_id, group_id, created_at, updated_at) VALUES (2, 4, 0, 0)",
    )
    .execute(&db)
    .await
    .unwrap();

    let reply = change_group_at(&db, 1, 1069, 120384100, 3, schedule.start_time)
        .await
        .unwrap();
    assert_eq!(reply.layer_id, Some(1069));
    assert_eq!(reply.battle_id, Some(120384100));
    assert_eq!(reply.select, Some(3));
    let info = info_at(&db, 1, schedule.start_time)
        .await
        .unwrap()
        .info
        .unwrap();
    assert_eq!(
        info.layer_infos[0].battle_infos[0].hero_group_select,
        Some(3)
    );

    assert!(
        change_group_at(&db, 1, 1069, 120384100, 4, schedule.start_time)
            .await
            .is_err()
    );
    assert!(
        change_group_at(&db, 1, 1070, 120384300, 3, schedule.start_time)
            .await
            .is_err()
    );
    assert!(
        change_group_at(&db, 1, 1069, 120384200, 3, schedule.start_time)
            .await
            .is_err()
    );
    sqlx::query(
        "UPDATE user_weekwalk_v2_battles SET status = 1
         WHERE user_id = 1 AND layer_id = 1069 AND battle_id = 120384100",
    )
    .execute(&db)
    .await
    .unwrap();
    assert!(
        change_group_at(&db, 1, 1069, 120384100, 3, schedule.start_time)
            .await
            .is_err()
    );
    assert!(
        change_group_at(&db, 1, 1069, 9999, 3, schedule.start_time)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn choose_skill_persists_one_unlocked_skill_for_an_owned_group() {
    let db = test_db().await;
    let schedule = &common::config().weekwalk_v2.schedule[0];
    sqlx::query(
        "INSERT INTO hero_groups_common
         (user_id, group_id, created_at, updated_at) VALUES (1, 3, 0, 0)",
    )
    .execute(&db)
    .await
    .unwrap();

    let reply = choose_skill_at(&db, 1, 3, vec![2017], schedule.start_time)
        .await
        .unwrap();
    assert_eq!(reply.no, Some(3));
    assert_eq!(reply.skill_ids, [2017]);
    let info = info_at(&db, 1, schedule.start_time)
        .await
        .unwrap()
        .info
        .unwrap();
    assert_eq!(info.snapshot_infos[0].no, Some(3));
    assert_eq!(info.snapshot_infos[0].skill_ids, [2017]);

    assert!(
        choose_skill_at(&db, 1, 3, vec![2033], schedule.start_time)
            .await
            .is_err()
    );
    assert!(
        choose_skill_at(&db, 1, 3, vec![2017, 2019], schedule.start_time)
            .await
            .is_err()
    );
    assert!(
        choose_skill_at(&db, 1, 4, vec![2017], schedule.start_time)
            .await
            .is_err()
    );
    sqlx::query(
        "UPDATE user_weekwalk_v2_layers SET unlock = 1
         WHERE user_id = 1 AND layer_id = 1071",
    )
    .execute(&db)
    .await
    .unwrap();
    let later = choose_skill_at(&db, 1, 3, vec![2033], schedule.start_time)
        .await
        .unwrap();
    assert_eq!(later.skill_ids, [2033]);

    let cleared = choose_skill_at(&db, 1, 3, vec![], schedule.start_time)
        .await
        .unwrap();
    assert!(cleared.skill_ids.is_empty());
    let info = info_at(&db, 1, schedule.start_time)
        .await
        .unwrap()
        .info
        .unwrap();
    assert!(info.snapshot_infos[0].skill_ids.is_empty());
}
