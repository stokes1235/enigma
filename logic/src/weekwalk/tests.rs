use super::*;

#[test]
fn deep_40_tables_select_issue_62_and_its_fourteen_encounters() {
    let _ = config::init(&format!(
        "{}/../data/excel2json",
        env!("CARGO_MANIFEST_DIR")
    ));
    let cycle = current_cycle(config::get()).unwrap();
    assert_eq!(cycle.issue_id, 62);
    let maps = cycle.maps.iter().filter(|m| m.is_deep).collect::<Vec<_>>();
    assert_eq!(
        maps.iter().map(|m| m.map_id).collect::<Vec<_>>(),
        [9582, 9583, 9584, 9585, 9586, 9587, 9588]
    );
    assert_eq!(maps.iter().flat_map(|m| &m.encounters).count(), 14);
    for encounter in maps.iter().flat_map(|m| &m.encounters) {
        assert!(config::get().battle.get(encounter.battle_id).is_some());
    }
}

#[tokio::test]
async fn deep_unlock_upgrades_existing_save_without_shallow_clears() {
    let _ = config::init(&format!(
        "{}/../data/excel2json",
        env!("CARGO_MANIFEST_DIR")
    ));
    let db = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    database::run_migrations(&db).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id,username,created_at,updated_at) VALUES (1,'deep-unlock',0,0)",
    )
    .execute(&db)
    .await
    .unwrap();
    let cycle = current_cycle(config::configs::get()).unwrap();
    let now = ServerTime::now_sec_i32();
    weekwalk::ensure_cycle(&db, 1, cycle.issue_id, now, now + 86400, &cycle.maps[0])
        .await
        .unwrap();
    let shallow = &cycle.maps[0];
    sqlx::query("UPDATE user_weekwalk_battles SET star=1 WHERE user_id=1 AND battle_id=?")
        .bind(shallow.encounters[0].battle_id)
        .execute(&db)
        .await
        .unwrap();
    let manager = WeekwalkManager::new(1);
    let first = manager.info(&db).await.unwrap().info.unwrap();
    assert_eq!(first.issue_id, Some(cycle.issue_id));
    assert_eq!(first.is_open_deep, Some(true));
    let deep = cycle.maps.iter().find(|m| m.is_deep).unwrap();
    assert_eq!(first.max_layer, Some(deep.layer));
    assert!(first.map_info.iter().all(|m| m.is_finished == Some(0)));
    let shallow_after = first
        .map_info
        .iter()
        .find(|m| m.id == Some(shallow.map_id))
        .unwrap();
    assert_eq!(shallow_after.battle_infos[0].star, Some(1));
    let open = weekwalk::select_battle(&db, 1, deep.map_id, deep.encounters[0].element_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(open.battle_id, deep.encounters[0].battle_id);
    assert!(
        weekwalk::select_battle(&db, 1, deep.map_id, deep.encounters[1].element_id)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(manager.info(&db).await.unwrap().info.unwrap(), first);
    let task_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM user_tasks WHERE user_id=1")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(task_count, 0);
}

#[tokio::test]
async fn mark_show_finished_persists_the_client_flag() {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);
    let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&db).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at)
         VALUES (1, 'weekwalk-mark', 0, 0)",
    )
    .execute(&db)
    .await
    .unwrap();
    let manager = WeekwalkManager::new(1);
    let map_id = manager.info(&db).await.unwrap().info.unwrap().map_info[0]
        .id
        .unwrap();
    sqlx::query(
        "UPDATE user_weekwalk_maps SET is_show_finished = TRUE
         WHERE user_id = 1 AND map_id = ?",
    )
    .bind(map_id)
    .execute(&db)
    .await
    .unwrap();

    assert_eq!(
        manager.mark_show_finished(&db, map_id).await.unwrap(),
        MarkShowFinishedReply {
            layer_id: Some(map_id)
        }
    );
    let (_, maps) = weekwalk::get_weekwalk_info(&db, 1).await.unwrap();
    assert!(!maps[0].is_show_finished.unwrap());
    assert!(manager.mark_show_finished(&db, i32::MAX).await.is_err());
}

#[test]
fn current_cycle_maps_each_configured_layer_to_its_encounters() {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);
    let tables = config::configs::get();
    let cycle = current_cycle(tables).unwrap();
    assert!(!cycle.maps.is_empty());
    assert!(
        cycle
            .maps
            .windows(2)
            .all(|maps| maps[0].layer < maps[1].layer)
    );
    assert_eq!(cycle.maps.first().unwrap().layer, 1);

    for map in &cycle.maps {
        let config = tables.weekwalk.get(map.map_id).unwrap();
        assert_eq!(
            config.issue_id,
            if map.layer < 11 { 0 } else { cycle.issue_id }
        );
        assert!(!map.encounters.is_empty());
        for encounter in &map.encounters {
            let element = tables.weekwalk_element.get(encounter.element_id).unwrap();
            if map.layer < 11 {
                assert_eq!(cycle::battle_step(element).unwrap().1, encounter.battle_id);
            } else if element.round_id == 1 {
                assert_eq!(encounter.battle_id, config.fight_id_front);
            } else {
                assert_eq!(element.round_id, 2);
                assert_eq!(encounter.battle_id, config.fight_id_rear);
            }
        }
    }

    for (map_id, expected) in [
        (
            101,
            vec![
                (800101, 10112),
                (800102, 10113),
                (800103, 10115),
                (800104, 10114),
                (800105, 10117),
            ],
        ),
        (
            201,
            vec![
                (800601, 10121),
                (800602, 10124),
                (800603, 10126),
                (800604, 10125),
                (800605, 10129),
            ],
        ),
        (
            205,
            vec![
                (801001, 40314),
                (801002, 40315),
                (801003, 40316),
                (801004, 40317),
                (801005, 40318),
            ],
        ),
    ] {
        let encounters = &cycle
            .maps
            .iter()
            .find(|map| map.map_id == map_id)
            .unwrap()
            .encounters;
        assert_eq!(
            encounters
                .iter()
                .map(|encounter| (encounter.battle_id, encounter.element_id))
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[tokio::test]
async fn shallow_layers_nine_and_ten_open_battles_and_wait_for_closing_dialogue() {
    let _ = config::init(&format!(
        "{}/../data/excel2json",
        env!("CARGO_MANIFEST_DIR")
    ));
    let cycle = current_cycle(config::get()).unwrap();
    for (map_id, opening, closing) in [(204, 20115, 201151), (205, 40111, 40419)] {
        let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
        database::run_migrations(&db).await.unwrap();
        sqlx::query("INSERT INTO users (id,username,created_at,updated_at) VALUES (1,'walk',0,0)")
            .execute(&db)
            .await
            .unwrap();
        let map_index = cycle.maps.iter().position(|m| m.map_id == map_id).unwrap();
        let map = &cycle.maps[map_index];
        let encounter = map.encounters[0];
        let next = &cycle.maps[map_index + 1];
        weekwalk::ensure_cycle(&db, 1, 7, 1, 100, map)
            .await
            .unwrap();
        assert!(
            weekwalk::select_battle(&db, 1, map_id, encounter.element_id)
                .await
                .unwrap()
                .is_none()
        );
        let step = || WeekwalkElementState {
            current_index: 0,
            next_index: 1,
            is_finish: true,
            next_map: Some(next.clone()),
        };
        assert!(
            weekwalk::advance_element(&db, 1, map_id, opening, step())
                .await
                .unwrap()
        );
        assert!(
            weekwalk::select_battle(&db, 1, map_id, encounter.element_id)
                .await
                .unwrap()
                .is_some()
        );
        sqlx::query("UPDATE user_weekwalk_battles SET star=3")
            .execute(&db)
            .await
            .unwrap();
        sqlx::query("UPDATE user_weekwalk_elements SET is_finish=TRUE WHERE element_id IN (SELECT element_id FROM user_weekwalk_battles) AND element_id<>?").bind(encounter.element_id).execute(&db).await.unwrap();
        assert!(
            weekwalk::advance_element(&db, 1, map_id, encounter.element_id, step())
                .await
                .unwrap()
        );
        let (_, maps) = weekwalk::get_weekwalk_info(&db, 1).await.unwrap();
        assert_eq!(maps.len(), 1);
        assert!(
            maps[0]
                .element_infos
                .iter()
                .any(|e| e.element_id == Some(closing) && e.visible == Some(true))
        );
        assert!(
            weekwalk::advance_element(&db, 1, map_id, closing, step())
                .await
                .unwrap()
        );
        assert!(
            weekwalk::get_weekwalk_info(&db, 1)
                .await
                .unwrap()
                .1
                .iter()
                .any(|m| m.id == Some(next.map_id))
        );
    }
}
