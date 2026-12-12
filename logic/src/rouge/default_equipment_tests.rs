use super::original_tests::{init_config, insert_hero, test_db};
use super::*;

async fn set_default(db: &SqlitePool, hero_id: i32, equip_uid: i64) {
    sqlx::query("UPDATE heroes SET default_equip_uid = ? WHERE user_id = 1 AND hero_id = ?")
        .bind(equip_uid).bind(hero_id).execute(db).await.unwrap();
}

fn slot(index: i32, hero_id: i32, equip_uid: Option<i64>) -> RougeBattleHero {
    RougeBattleHero { index: Some(index), hero_id: Some(hero_id), equip_uid, ..Default::default() }
}

async fn start(db: &SqlitePool) -> (RougeManager, RougeTeamInfo, i64, i64) {
    insert_hero(db, 1, 1, 3003).await;
    insert_hero(db, 1, 2, 3004).await;
    let first = database::db::game::equipment::add_equipment(db, 1, 1501, 1).await.unwrap()[0];
    let second = database::db::game::equipment::add_equipment(db, 1, 1541, 1).await.unwrap()[0];
    set_default(db, 3003, first).await;
    set_default(db, 3004, first).await;
    let player = RougeManager::new(1);
    player.select_difficulty(db, 1, 1, &[], false).await.unwrap();
    player.select_style(db, 1, 1).await.unwrap();
    let team = player.select_heroes(db, 1, &[3003, 3004], 0).await.unwrap().team_info.unwrap();
    (player, team, first, second)
}

#[tokio::test]
async fn rouge_defaults_follow_heroes_and_preserve_manual_choices() {
    init_config();
    let db = test_db().await;
    let (player, team, first, second) = start(&db).await;
    assert_eq!(team.battle_hero_list[0].equip_uid, Some(first));
    assert_eq!(team.battle_hero_list[1].equip_uid.unwrap_or_default(), 0, "the same psychube cannot be automatically used twice");

    let changed = player.group_change(&db, 1, &[slot(1, 3003, Some(second)), slot(2, 3004, Some(0))]).await.unwrap();
    assert_eq!(changed.battle_hero_list[0].equip_uid, Some(second));
    assert_eq!(changed.battle_hero_list[1].equip_uid, Some(0));
    player.group_change(&db, 1, &[slot(1, 3003, None)]).await.unwrap();
    let changed = player.group_change(&db, 1, &[slot(1, 3003, None), slot(2, 3004, Some(0))]).await.unwrap();
    assert_eq!(changed.battle_hero_list[0].equip_uid, Some(second), "omitted gear keeps the hero's manual choice");
    assert_eq!(changed.battle_hero_list[1].equip_uid, Some(first), "a newly added hero receives its default");

    player.group_change(&db, 1, &[slot(1, 3003, Some(second)), slot(2, 3004, Some(0))]).await.unwrap();
    let reconnected = player.original_info(&db, 1).await.unwrap().rouge_info.unwrap().team_info.unwrap();
    assert_eq!(reconnected.battle_hero_list[0].equip_uid, Some(second));
    assert_eq!(reconnected.battle_hero_list[1].equip_uid, Some(0), "an explicit unequip survives reconnect");
}

#[tokio::test]
async fn rouge_legacy_run_recovers_missing_defaults_once_without_overriding_manual_gear() {
    init_config();
    let db = test_db().await;
    let (player, _, first, second) = start(&db).await;
    let run = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    let mut details: serde_json::Value = serde_json::from_str(&run.details).unwrap();
    details.as_object_mut().unwrap().remove("default_psychubes_initialized");
    let mut team = persisted_team(&run).unwrap();
    team.battle_hero_list[0].equip_uid = Some(second);
    team.battle_hero_list[1].equip_uid = Some(0);
    sqlx::query("UPDATE user_rouge_run SET details = ?, team = ? WHERE user_id = 1 AND season = 1")
        .bind(serde_json::to_string(&details).unwrap())
        .bind(serde_json::to_string(&team).unwrap())
        .execute(&db).await.unwrap();

    let team = player.original_info(&db, 1).await.unwrap().rouge_info.unwrap().team_info.unwrap();
    assert_eq!(team.battle_hero_list[0].equip_uid, Some(second));
    assert_eq!(team.battle_hero_list[1].equip_uid, Some(first));
    let saved = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    assert_eq!(persisted_team(&saved).unwrap(), team);

    player.group_change(&db, 1, &[slot(1, 3003, Some(second)), slot(2, 3004, Some(0))]).await.unwrap();
    let again = player.original_info(&db, 1).await.unwrap().rouge_info.unwrap().team_info.unwrap();
    assert_eq!(again.battle_hero_list[1].equip_uid, Some(0));
}

#[tokio::test]
async fn rouge_legacy_group_change_recovers_defaults_even_before_get_info() {
    init_config();
    let db = test_db().await;
    let (player, _, first, second) = start(&db).await;
    let run = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    let mut details: serde_json::Value = serde_json::from_str(&run.details).unwrap();
    details.as_object_mut().unwrap().remove("default_psychubes_initialized");
    let mut team = persisted_team(&run).unwrap();
    team.battle_hero_list[0].equip_uid = Some(second);
    team.battle_hero_list[1].equip_uid = Some(0);
    sqlx::query("UPDATE user_rouge_run SET details = ?, team = ? WHERE user_id = 1 AND season = 1")
        .bind(serde_json::to_string(&details).unwrap())
        .bind(serde_json::to_string(&team).unwrap())
        .execute(&db).await.unwrap();
    let changed = player.group_change(&db, 1, &[slot(1, 3003, Some(0)), slot(2, 3004, Some(0))]).await.unwrap();
    assert_eq!(changed.battle_hero_list[0].equip_uid, Some(second));
    assert_eq!(changed.battle_hero_list[1].equip_uid, Some(first));
    let saved = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
    assert!(flow::details(&saved).default_psychubes_initialized);
    assert_eq!(persisted_team(&saved).unwrap(), changed);
}

#[tokio::test]
async fn rouge_does_not_autoselect_equipment_owned_by_another_player() {
    init_config();
    let db = test_db().await;
    insert_hero(&db, 1, 1, 3003).await;
    let foreign = database::db::game::equipment::add_equipment(&db, 2, 1501, 1).await.unwrap()[0];
    set_default(&db, 3003, foreign).await;
    let player = RougeManager::new(1);
    player.select_difficulty(&db, 1, 1, &[], false).await.unwrap();
    player.select_style(&db, 1, 1).await.unwrap();
    let team = player.select_heroes(&db, 1, &[3003], 0).await.unwrap().team_info.unwrap();
    assert_eq!(team.battle_hero_list[0].equip_uid.unwrap_or_default(), 0);
}
