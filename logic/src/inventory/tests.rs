use super::power::is_item_expired;
use super::{
    auto_use_expired_power_items, buy_power, currency_list, exchange_diamond,
    exchange_same_currency, item_list, item_rewards, pop_exchange_same_currency, use_insight_item,
    use_items, use_power_item,
};
use common::time::ServerTime;
use database::models::game::heros::{HeroModel, InsightUpgrade, UserHeroModel};
use sonettobuf::M2qEntry;
use sqlx::SqlitePool;
use std::path::{Path, PathBuf};

fn init_config() {
    let data = std::env::var_os("ENIGMA_BATTLE_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/excel2json"));
    config::init(data.to_str().unwrap()).unwrap();
}

async fn gm_batch_pool() -> SqlitePool {
    init_config();
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at)
         VALUES (1, 'gm-batch-owner', 0, 0), (2, 'other-player', 0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool
}

fn use_entry(item: u32, quantity: i32) -> Vec<M2qEntry> {
    vec![M2qEntry {
        material_id: Some(item),
        quantity: Some(quantity),
        ..Default::default()
    }]
}

#[tokio::test]
async fn version4_item_list_restores_proven_legacy_failed_uses_only_once() {
    let pool = gm_batch_pool().await;
    // The old implementation consumed the ticket and inserted its target ID
    // as an ordinary inventory item in the same transaction.
    sqlx::query("INSERT INTO items (user_id, item_id, quantity, total_gain_count, last_use_time, last_update_time) VALUES
        (1, 644001, 0, 1, 1000, 1000), (1, 306601, 1, 1, 0, 1002),
        (1, 713702, 0, 1, 2000, 2000), (1, 306603, 1, 1, 0, 2002),
        (2, 306601, 1, 1, 0, 1002)")
        .execute(&pool).await.unwrap();
    for _ in 0..2 {
        let list = super::InventoryManager::new(1)
            .item_list(&pool)
            .await
            .unwrap();
        for id in [644001, 713702] {
            assert_eq!(
                list.items
                    .iter()
                    .find(|item| item.item_id == Some(id))
                    .unwrap()
                    .quantity,
                Some(1)
            );
        }
        assert!(
            !list
                .items
                .iter()
                .any(|item| matches!(item.item_id, Some(306601 | 306603)))
        );
    }
    // An unknown ID without an owned, consumed source ticket is not repaired.
    let untouched: i32 =
        sqlx::query_scalar("SELECT quantity FROM items WHERE user_id = 2 AND item_id = 306601")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(untouched, 1);
}

#[tokio::test]
async fn version4_37_reverie_item_unlocks_equips_and_persists_the_actual_facet() {
    let pool = gm_batch_pool().await;
    let heroes = UserHeroModel::new(1, pool.clone());
    heroes.create_hero(3066).await.unwrap();
    sqlx::query("UPDATE heroes SET rank = 4, level = 150, ex_skill_level = 5 WHERE user_id = 1 AND hero_id = 3066")
        .execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO items (user_id, item_id, quantity) VALUES (1, 644001, 2)")
        .execute(&pool)
        .await
        .unwrap();
    let (_, applied, consumed, _) = use_items(&pool, 1, use_entry(644001, 1), Some(306601))
        .await
        .unwrap();
    assert_eq!(applied.hero_ids, vec![3066]);
    assert_eq!(consumed, vec![644001]);
    let hero = heroes.get(3066).await.unwrap();
    assert_eq!(
        (
            hero.record.destiny_rank,
            hero.record.destiny_level,
            hero.record.destiny_stone
        ),
        (4, 10, 306601)
    );
    assert!(hero.destiny_stone_unlocks.contains(&306601));
    assert_eq!(
        config::configs::get().character_qte_group(
            3066,
            5,
            hero.record.destiny_stone,
            hero.record.destiny_rank
        ),
        Some(306605)
    );
    // A second use at the cap must leave the remaining owned ticket intact.
    assert!(
        use_items(&pool, 1, use_entry(644001, 1), Some(306601))
            .await
            .is_err()
    );
    let count: i32 =
        sqlx::query_scalar("SELECT quantity FROM items WHERE user_id = 1 AND item_id = 644001")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count, 1);
    let fake: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM items WHERE item_id IN (0, 306601)")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(fake, 0);
}

#[tokio::test]
async fn version4_reverie_item_rejects_unowned_wrong_locked_and_empty_targets_without_loss() {
    let pool = gm_batch_pool().await;
    let heroes = UserHeroModel::new(1, pool.clone());
    heroes.create_hero(3066).await.unwrap();
    heroes.create_hero(3003).await.unwrap();
    sqlx::query("INSERT INTO items (user_id, item_id, quantity) VALUES (1, 644001, 1)")
        .execute(&pool)
        .await
        .unwrap();
    for target in [0, 306601, 300301, 300302, 999999] {
        assert!(
            use_items(&pool, 1, use_entry(644001, 1), Some(target))
                .await
                .is_err()
        );
    }
    assert!(
        use_items(&pool, 2, use_entry(644001, 1), Some(306601))
            .await
            .is_err()
    );
    let count: i32 =
        sqlx::query_scalar("SELECT quantity FROM items WHERE user_id = 1 AND item_id = 644001")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count, 1);
    assert_eq!(heroes.get(3066).await.unwrap().record.destiny_rank, 0);
    assert!(
        heroes
            .get(3066)
            .await
            .unwrap()
            .destiny_stone_unlocks
            .is_empty()
    );
}

#[tokio::test]
async fn version4_skin_selector_unlocks_owned_wardrobe_and_survives_relogin() {
    let pool = gm_batch_pool().await;
    let heroes = UserHeroModel::new(1, pool.clone());
    heroes.create_hero(3066).await.unwrap();
    sqlx::query("INSERT INTO items (user_id, item_id, quantity) VALUES (1, 713702, 1)")
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        use_items(&pool, 1, use_entry(713702, 1), Some(315503))
            .await
            .is_err()
    );
    let (_, applied, _, changes) = use_items(&pool, 1, use_entry(713702, 1), Some(306603))
        .await
        .unwrap();
    assert_eq!(applied.hero_ids, vec![3066]);
    assert_eq!(applied.skin_gains[0].skin_id, 306603);
    assert!(applied.skin_gains[0].first_gain);
    assert_eq!(changes, vec![(5, 306603, 1)]);
    assert!(heroes.has_skin(306603).await.unwrap());
    let hero = UserHeroModel::new(1, pool.clone()).get(3066).await.unwrap();
    assert!(hero.skin_list.iter().any(|skin| skin.skin == 306603));
    assert!(
        !UserHeroModel::new(2, pool.clone())
            .has_skin(306603)
            .await
            .unwrap()
    );
    let fake: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM items WHERE item_id = 306603")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(fake, 0);
}

#[test]
fn version4_common_gift_target_zero_grants_every_reward_and_preserves_scaling() {
    init_config();
    let rewards = item_rewards(501019, 2, Some(0)).unwrap();
    assert_eq!(
        rewards.items,
        vec![
            (140123, 2),
            (140125, 2),
            (140127, 2),
            (140120, 2),
            (140130, 2)
        ]
    );
    assert!(item_rewards(501019, 0, Some(0)).is_err());
    assert!(item_rewards(501019, 1, Some(999999)).is_err());
    let skins = item_rewards(713702, 2, Some(306603)).unwrap();
    assert_eq!(skins.skins, vec![(306603, 2)]);
}

#[tokio::test]
async fn gm_batch_candies_and_insight_items_keep_their_usable_quantities() {
    let pool = gm_batch_pool().await;
    let model = super::UserItemModel::new(1, pool.clone());
    let before = ServerTime::now_ms() / 1000;
    let power = model
        .create_power_items(vec![(20, 7), (10, 9)])
        .await
        .unwrap();
    let insight = model
        .create_insight_items(vec![(489094, 3), (489092, 2)])
        .await
        .unwrap();
    let after = ServerTime::now_ms() / 1000;
    let inventory = super::InventoryManager::new(1);
    let changes = inventory
        .item_snapshots(&pool, vec![], power, insight)
        .await
        .unwrap();
    let login = item_list(&pool, 1).await.unwrap();
    assert_eq!(changes.power_items, login.power_items);
    assert_eq!(changes.insight_items, login.insight_items);
    assert_eq!(changes.power_items.len(), 2);
    assert_eq!(changes.insight_items.len(), 2);
    let permanent = &changes.power_items[0];
    assert_eq!(
        (permanent.item_id, permanent.quantity, permanent.expire_time),
        (Some(20), Some(7), Some(0))
    );
    let timed = &changes.power_items[1];
    assert_eq!((timed.item_id, timed.quantity), (Some(10), Some(9)));
    assert!((before..=after).contains(&(i64::from(timed.expire_time.unwrap()) - 10 * 86_400)));
    for (item, id, quantity, hours) in [
        (&changes.insight_items[0], 489092, 2, 504i64),
        (&changes.insight_items[1], 489094, 3, 70_128i64),
    ] {
        assert_eq!((item.item_id, item.quantity), (Some(id), Some(quantity)));
        assert!((before..=after).contains(&(i64::from(item.expire_time.unwrap()) - hours * 3600)));
    }
    let uses = [1, 2]
        .into_iter()
        .map(|num| sonettobuf::UsePowerItemInfo {
            uid: permanent.uid,
            num: Some(num),
            ..Default::default()
        })
        .collect();
    let (_, updates) = super::use_power_item_list(&pool, 1, uses).await.unwrap();
    assert_eq!(updates.len(), 1);
    assert_eq!(
        (updates[0].uid, updates[0].quantity),
        (permanent.uid, Some(4))
    );
    let power: i32 =
        sqlx::query_scalar("SELECT quantity FROM currencies WHERE user_id = 1 AND currency_id = 4")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(power, 180);
    UserHeroModel::new(1, pool.clone())
        .create_hero(3003)
        .await
        .unwrap();
    let uid = changes.insight_items[1].uid.unwrap();
    use_insight_item(&pool, 1, uid, 3003).await.unwrap();
    let partial = inventory
        .item_snapshots(&pool, vec![], vec![], vec![489094])
        .await
        .unwrap();
    assert_eq!(partial.insight_items.len(), 1);
    assert_eq!(
        (
            partial.insight_items[0].uid,
            partial.insight_items[0].quantity
        ),
        (Some(uid), Some(2))
    );
}

#[tokio::test]
async fn gm_batch_legacy_uids_stay_separate_and_expired_rows_do_not_hide_new_items() {
    use database::db::game::items;
    let pool = gm_batch_pool().await;
    let now = ServerTime::now_ms() / 1000;
    sqlx::query(
        "INSERT INTO power_items (uid, user_id, item_id, quantity, expire_time, created_at) VALUES
            (1, 1, 20, 1, 0, 0), (2, 1, 20, 2, 0, 1),
            (3, 1, 10, 7, 1, 2), (4, 1, 10, 1, ?, 3),
            (5, 1, 10, 1, ?, 4), (6, 1, 20, 0, 0, 5), (7, 2, 20, 10, 0, 0)",
    )
    .bind(now + 1800)
    .bind(now + 3600)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO insight_items (uid, user_id, item_id, quantity, expire_time) VALUES
            (1, 1, 489094, 1, 1), (2, 1, 489094, 0, ?), (3, 1, 489094, 1, ?)",
    )
    .bind(now + 1800)
    .bind(now + 3600)
    .execute(&pool)
    .await
    .unwrap();
    let model = super::UserItemModel::new(1, pool.clone());
    model
        .create_power_items(vec![(20, 5), (10, 4)])
        .await
        .unwrap();
    model.create_insight_items(vec![(489094, 6)]).await.unwrap();
    let list = item_list(&pool, 1).await.unwrap();
    assert_eq!(list.power_items.len(), 6);
    assert_eq!(
        list.power_items
            .iter()
            .map(|p| p.quantity.unwrap())
            .sum::<i32>(),
        14
    );
    assert_eq!(list.insight_items.len(), 2);
    assert_eq!(
        list.insight_items
            .iter()
            .map(|i| i.quantity.unwrap())
            .sum::<i32>(),
        7
    );
    let changes = super::InventoryManager::new(1)
        .item_snapshots(&pool, vec![], vec![20, 10, 20], vec![489094, 489094])
        .await
        .unwrap();
    assert_eq!(changes.power_items, list.power_items);
    assert_eq!(changes.insight_items.len(), 3);
    assert_eq!(
        (
            changes.insight_items[0].uid,
            changes.insight_items[0].quantity
        ),
        (Some(2), Some(0))
    );
    assert!(!changes.insight_items.iter().any(|i| i.uid == Some(1)));
    assert!(use_power_item(&pool, 1, 3).await.is_err());
    assert!(use_power_item(&pool, 1, 7).await.is_err());
    assert!(!model.remove_power_item_quantity(20, 9).await.unwrap());
    assert!(!model.remove_insight_item_quantity(489094, 8).await.unwrap());
    assert_eq!(
        item_list(&pool, 1).await.unwrap().power_items,
        list.power_items
    );
    assert!(model.remove_power_item_quantity(20, 4).await.unwrap());
    assert!(model.remove_insight_item_quantity(489094, 3).await.unwrap());
    assert_eq!(
        items::cleanup_expired_power_items(&pool, None)
            .await
            .unwrap(),
        1
    );
    let final_list = item_list(&pool, 1).await.unwrap();
    assert_eq!(final_list.power_items[0].quantity, Some(4));
    assert_eq!(final_list.insight_items[0].quantity, Some(4));
    assert_eq!(
        item_list(&pool, 2).await.unwrap().power_items[0].quantity,
        Some(10)
    );
}

#[tokio::test]
async fn gm_batch_rolls_back_bad_ids_and_rejects_overflow_without_spending() {
    let pool = gm_batch_pool().await;
    let model = super::UserItemModel::new(1, pool.clone());
    assert!(
        model
            .create_power_items(vec![(20, 5), (99999999, 1)])
            .await
            .is_err()
    );
    assert!(
        model
            .create_insight_items(vec![(489094, 6), (99999999, 1)])
            .await
            .is_err()
    );
    let list = item_list(&pool, 1).await.unwrap();
    assert!(list.power_items.is_empty() && list.insight_items.is_empty());
    model
        .create_power_items(vec![(10, i32::MAX)])
        .await
        .unwrap();
    let powers = model.get_all_power_items().await.unwrap();
    assert_eq!(powers.len(), 1);
    let uid = powers[0].uid;
    let request = [i32::MAX, 1]
        .into_iter()
        .map(|num| sonettobuf::UsePowerItemInfo {
            uid: Some(uid),
            num: Some(num),
            ..Default::default()
        })
        .collect();
    assert!(super::use_power_item_list(&pool, 1, request).await.is_err());
    assert_eq!(
        model.get_all_power_items().await.unwrap()[0].quantity,
        i32::MAX
    );
    sqlx::query("UPDATE power_items SET expire_time = 1 WHERE uid = ?")
        .bind(uid)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        auto_use_expired_power_items(&pool, 1).await.unwrap().used,
        Some(true)
    );
    let stamina: i32 =
        sqlx::query_scalar("SELECT quantity FROM currencies WHERE user_id = 1 AND currency_id = 4")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        stamina,
        config::configs::get().currency.get(4).unwrap().max_limit
    );
}

#[test]
fn selector_preserves_selected_reward_type_by_index() {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);

    let rewards = item_rewards(481020, 1, Some(0)).unwrap();

    assert_eq!(rewards.heroes, vec![(3010, 1)]);
    assert!(rewards.items.is_empty());
}

#[test]
fn selector_preserves_selected_reward_type_by_target_id() {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);

    let rewards = item_rewards(481022, 1, Some(3103)).unwrap();

    assert_eq!(rewards.heroes, vec![(3103, 1)]);
    assert!(rewards.items.is_empty());
}

#[test]
fn raw_hero_selector_uses_target_id_as_hero() {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);

    let rewards = item_rewards(520010, 1, Some(3020)).unwrap();

    assert_eq!(rewards.heroes, vec![(3020, 1)]);
    assert!(rewards.items.is_empty());
}

#[test]
fn item_expiry_uses_server_local_time_and_preserves_unknown_values() {
    let expiry = 1_786_615_199_000;

    assert!(!is_item_expired("2026-08-13 04:59:59", expiry - 1));
    assert!(is_item_expired("2026-08-13 04:59:59", expiry));
    assert!(is_item_expired("2024-12-12 5:00:00", i64::MAX));
    assert!(is_item_expired("2024-2-22 05:00:00", i64::MAX));
    assert!(!is_item_expired("", i64::MAX));
    assert!(!is_item_expired("not a datetime", i64::MAX));
}

#[tokio::test]
async fn item_list_omits_expired_and_zero_quantity_ordinary_rows_without_purging() {
    init_config();
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at)
         VALUES (29, 'item-list-expiry', 0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO items (user_id, item_id, quantity)
         VALUES
             (29, 823851, 1),
             (29, 140141, 1),
             (29, 622209, 1),
             (29, 622210, 1),
             (29, 481020, 0),
             (29, 481022, 1)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let reply = item_list(&pool, 29).await.unwrap();

    assert_eq!(
        reply
            .items
            .iter()
            .map(|item| item.item_id)
            .collect::<Vec<_>>(),
        vec![Some(481022)]
    );
    let rows: Vec<(i64, i32)> =
        sqlx::query_as("SELECT item_id, quantity FROM items WHERE user_id = 29 ORDER BY item_id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        rows,
        vec![
            (140141, 1),
            (481020, 0),
            (481022, 1),
            (622209, 1),
            (622210, 1),
            (823851, 1),
        ]
    );
}

#[tokio::test]
async fn equipment_level_item_consumes_once_and_maxes_the_configured_target() {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at)
             VALUES (24, 'equip-level-item', 0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO items (user_id, item_id, quantity) VALUES (24, 3858201, 1)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO equipment
                (uid, user_id, equip_id, level, exp, break_lv, count, is_lock, refine_lv,
                 created_at, updated_at)
             VALUES (99, 24, 1572, 1, 0, 0, 1, 1, 5, 0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();

    use_items(
        &pool,
        24,
        vec![M2qEntry {
            material_id: Some(3858201),
            quantity: Some(1),
            ..Default::default()
        }],
        Some(99),
    )
    .await
    .unwrap();

    let equip: (i32, i32, i32) =
        sqlx::query_as("SELECT level, break_lv, refine_lv FROM equipment WHERE uid = 99")
            .fetch_one(&pool)
            .await
            .unwrap();
    let quantity: i32 =
        sqlx::query_scalar("SELECT quantity FROM items WHERE user_id = 24 AND item_id = 3858201")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(equip, (60, 3, 5));
    assert_eq!(quantity, 0);
}

#[tokio::test]
async fn power_item_use_updates_the_owned_stack_and_stamina_together() {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at) VALUES (21, 'power', 0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO power_items (uid, user_id, item_id, quantity, expire_time, created_at)
             VALUES (31, 21, 20, 2, 0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let (_, updates) = use_power_item(&pool, 21, 31).await.unwrap();

    assert_eq!(updates[0].quantity, Some(1));
    let stamina: i32 = sqlx::query_scalar(
        "SELECT quantity FROM currencies WHERE user_id = 21 AND currency_id = 4",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stamina, 60);
}

#[tokio::test]
async fn starter_power_matches_level_cap_and_recovers_while_offline() {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at)
         VALUES (31, 'power-recovery', 0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    database::db::starter_data::load_all_starter_data(&pool, 31)
        .await
        .unwrap();

    let initial = currency_list(
        &pool,
        31,
        vec![database::db::game::currencies::POWER_CURRENCY_ID],
    )
    .await
    .unwrap();
    assert_eq!(initial.currency_list[0].quantity, Some(170));

    let power = config::configs::get()
        .currency
        .get(database::db::game::currencies::POWER_CURRENCY_ID)
        .unwrap();
    let interval = i64::from(power.recover_time) * 1_000;
    let last_recover_time = ServerTime::now_ms() - interval * 3;
    sqlx::query(
        "UPDATE currencies
         SET quantity = 100, last_recover_time = ?
         WHERE user_id = 31 AND currency_id = ?",
    )
    .bind(last_recover_time)
    .bind(database::db::game::currencies::POWER_CURRENCY_ID)
    .execute(&pool)
    .await
    .unwrap();

    let recovered = currency_list(
        &pool,
        31,
        vec![database::db::game::currencies::POWER_CURRENCY_ID],
    )
    .await
    .unwrap();
    assert_eq!(recovered.currency_list[0].quantity, Some(103));
    assert_eq!(
        recovered.currency_list[0].last_recover_time,
        Some((last_recover_time + interval * 3) as u64)
    );

    let spend_time = ServerTime::now_ms();
    sqlx::query(
        "UPDATE currencies
         SET quantity = 0, last_recover_time = ?
         WHERE user_id = 31 AND currency_id = ?",
    )
    .bind(spend_time - interval * 3)
    .bind(database::db::game::currencies::POWER_CURRENCY_ID)
    .execute(&pool)
    .await
    .unwrap();
    let mut tx = pool.begin().await.unwrap();
    assert!(
        database::db::game::currencies::consume_currency_in_transaction(
            &mut tx,
            31,
            database::db::game::currencies::POWER_CURRENCY_ID,
            2,
            spend_time,
        )
        .await
        .unwrap()
    );
    tx.commit().await.unwrap();
    let remaining: i32 = sqlx::query_scalar(
        "SELECT quantity FROM currencies WHERE user_id = 31 AND currency_id = ?",
    )
    .bind(database::db::game::currencies::POWER_CURRENCY_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(remaining, 1);
}

#[tokio::test]
async fn diamond_exchange_moves_the_requested_amount_atomically() {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at) VALUES (22, 'diamond', 0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO currencies (user_id, currency_id, quantity, last_recover_time, expired_time)
             VALUES (22, 1, 100, 0, 0), (22, 2, 10, 0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();

    exchange_diamond(&pool, 22, 30, 1).await.unwrap();

    let quantities: Vec<(i32, i32)> = sqlx::query_as(
        "SELECT currency_id, quantity FROM currencies WHERE user_id = 22 ORDER BY currency_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(quantities, vec![(1, 70), (2, 40)]);
}

#[tokio::test]
async fn power_purchase_uses_the_next_configured_price() {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at) VALUES (23, 'buy-power', 0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO player_state (player_id, created_at, updated_at) VALUES (23, 0, 0)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO currencies (user_id, currency_id, quantity, last_recover_time, expired_time)
             VALUES (23, 2, 200, ?, 0), (23, 4, 0, ?, 0)",
    )
    .bind(ServerTime::now_ms())
    .bind(ServerTime::now_ms())
    .execute(&pool)
    .await
    .unwrap();

    let (first, _) = buy_power(&pool, 23).await.unwrap();
    let (second, _) = buy_power(&pool, 23).await.unwrap();

    assert_eq!(first.can_buy_count, Some(7));
    assert_eq!(second.can_buy_count, Some(6));
    let quantities: Vec<(i32, i32)> = sqlx::query_as(
        "SELECT currency_id, quantity FROM currencies WHERE user_id = 23 ORDER BY currency_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(quantities, vec![(2, 50), (4, 200)]);
}

#[tokio::test]
async fn exchange_popup_state_stays_on_the_currency_row() {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at) VALUES (24, 'exchange', 0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO currencies (user_id, currency_id, quantity, last_recover_time, expired_time)
             VALUES (24, 28, 0, 0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();

    pop_exchange_same_currency(&pool, 24, vec![28])
        .await
        .unwrap();
    let reply = exchange_same_currency(&pool, 24).await.unwrap();

    assert_eq!(
        reply
            .currency_exchanges
            .iter()
            .find(|row| row.currency_id == Some(28))
            .and_then(|row| row.is_poped),
        Some(1)
    );
}

#[tokio::test]
async fn expired_power_conversion_rolls_back_when_the_set_changed() {
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at)
         VALUES (25, 'expired-power-race', 0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO power_items (uid, user_id, item_id, quantity, expire_time, created_at)
         VALUES (41, 25, 20, 1, 1, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(
        !database::db::game::items::convert_expired_power_items(&pool, 25, &[41, 42], 4, 60)
            .await
            .unwrap()
    );

    let remaining: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM power_items WHERE user_id = 25")
        .fetch_one(&pool)
        .await
        .unwrap();
    let stamina: Option<i32> = sqlx::query_scalar(
        "SELECT quantity FROM currencies WHERE user_id = 25 AND currency_id = 4",
    )
    .fetch_optional(&pool)
    .await
    .unwrap();
    assert_eq!(remaining, 1);
    assert_eq!(stamina, None);
}

#[tokio::test]
async fn expired_power_conversion_stops_at_the_configured_stamina_limit() {
    init_config();
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at)
         VALUES (27, 'expired-power-limit', 0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO currencies
             (user_id, currency_id, quantity, last_recover_time, expired_time)
         VALUES (27, 4, 1580, ?, 0)",
    )
    .bind(ServerTime::now_ms())
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO power_items (uid, user_id, item_id, quantity, expire_time, created_at)
         VALUES (43, 27, 20, 1, 1, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let reply = auto_use_expired_power_items(&pool, 27).await.unwrap();

    assert_eq!(reply.used, Some(true));
    let stamina: i32 = sqlx::query_scalar(
        "SELECT quantity FROM currencies WHERE user_id = 27 AND currency_id = 4",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let remaining: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM power_items WHERE user_id = 27")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stamina, 1600);
    assert_eq!(remaining, 0);
}

#[tokio::test]
async fn insight_item_rolls_back_when_hero_progress_changed() {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at)
         VALUES (26, 'insight-race', 0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    let heroes = UserHeroModel::new(26, pool.clone());
    heroes.create_hero(3003).await.unwrap();
    sqlx::query(
        "INSERT INTO insight_items (uid, user_id, item_id, quantity, expire_time)
         VALUES (51, 26, 1, 1, 9999999999)",
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(
        !heroes
            .apply_insight_item(InsightUpgrade {
                item_uid: 51,
                item_id: 1,
                hero_id: 3003,
                current_rank: 2,
                current_level: 1,
                target_rank: 2,
                target_level: 1,
            })
            .await
            .unwrap()
    );

    let quantity: i32 = sqlx::query_scalar("SELECT quantity FROM insight_items WHERE uid = 51")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(quantity, 1);
}

#[tokio::test]
async fn multi_item_use_rolls_back_when_any_cost_is_missing() {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at)
         VALUES (27, 'multi-item-race', 0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO items (user_id, item_id, quantity) VALUES (27, 481020, 1)")
        .execute(&pool)
        .await
        .unwrap();

    assert!(
        use_items(
            &pool,
            27,
            vec![
                M2qEntry {
                    material_id: Some(481020),
                    quantity: Some(1),
                    ..Default::default()
                },
                M2qEntry {
                    material_id: Some(481022),
                    quantity: Some(1),
                    ..Default::default()
                },
            ],
            None,
        )
        .await
        .is_err()
    );

    let quantity: i32 =
        sqlx::query_scalar("SELECT quantity FROM items WHERE user_id = 27 AND item_id = 481020")
            .fetch_one(&pool)
            .await
            .unwrap();
    let heroes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM heroes WHERE user_id = 27")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(quantity, 1);
    assert_eq!(heroes, 0);
}

#[tokio::test]
async fn insight_item_rejects_expired_empty_and_wrong_rarity_items() {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at)
         VALUES (28, 'insight-validation', 0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    UserHeroModel::new(28, pool.clone())
        .create_hero(3003)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO insight_items (uid, user_id, item_id, quantity, expire_time)
         VALUES
             (61, 28, 489094, 1, 1),
             (62, 28, 489094, 0, 9999999999),
             (63, 28, 489093, 1, 9999999999)",
    )
    .execute(&pool)
    .await
    .unwrap();

    for uid in [61, 62, 63] {
        assert!(use_insight_item(&pool, 28, uid, 3003).await.is_err());
    }
    let quantities: Vec<i32> =
        sqlx::query_scalar("SELECT quantity FROM insight_items WHERE user_id = 28 ORDER BY uid")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(quantities, vec![1, 0, 1]);
}

#[tokio::test]
async fn new_six_star_invitation_awards_an_unowned_configured_hero_atomically() {
    let db = gm_batch_pool().await;
    let heroes = UserHeroModel::new(1, db.clone());
    heroes.create_hero(3003).await.unwrap();
    database::db::game::items::add_item_quantity(&db, 1, 401001, 2)
        .await
        .unwrap();
    // A forced target cannot bypass the NEW rule while any candidate is missing.
    assert!(
        use_items(&db, 1, use_entry(401001, 1), Some(3003))
            .await
            .is_err()
    );
    assert!(use_items(&db, 1, use_entry(401001, 2), None).await.is_err());
    assert_eq!(
        database::db::game::items::get_item(&db, 1, 401001)
            .await
            .unwrap()
            .unwrap()
            .quantity,
        2
    );
    let (_, applied, spent, changes) = use_items(&db, 1, use_entry(401001, 1), None).await.unwrap();
    assert_eq!(spent, vec![401001]);
    assert_eq!(applied.hero_gains.len(), 1);
    let gain = &applied.hero_gains[0];
    assert!(gain.is_first);
    assert_ne!(gain.hero_id, 3003);
    assert_eq!(changes, vec![(4, gain.hero_id as u32, 1)]);
    assert_eq!(
        heroes.get(gain.hero_id).await.unwrap().record.hero_id,
        gain.hero_id
    );
    let (_, applied2, _, _) = use_items(&db, 1, use_entry(401001, 1), None).await.unwrap();
    assert!(applied2.hero_gains[0].is_first);
    assert_ne!(applied2.hero_gains[0].hero_id, gain.hero_id);
    assert!(use_items(&db, 1, use_entry(401001, 1), None).await.is_err());
}

#[tokio::test]
async fn new_six_star_invitation_all_owned_allows_one_explicit_configured_duplicate() {
    let db = gm_batch_pool().await;
    let heroes = UserHeroModel::new(1, db.clone());
    for id in config::configs::get()
        .item
        .get(401001)
        .unwrap()
        .effect
        .split('#')
    {
        heroes.create_hero(id.parse().unwrap()).await.unwrap();
    }
    database::db::game::items::add_item_quantity(&db, 1, 401001, 1)
        .await
        .unwrap();
    for target in [None, Some(0), Some(1), Some(u64::MAX)] {
        assert!(
            use_items(&db, 1, use_entry(401001, 1), target)
                .await
                .is_err()
        );
        assert_eq!(
            database::db::game::items::get_item(&db, 1, 401001)
                .await
                .unwrap()
                .unwrap()
                .quantity,
            1
        );
    }
    let (_, applied, _, _) = use_items(&db, 1, use_entry(401001, 1), Some(3003))
        .await
        .unwrap();
    assert_eq!(applied.hero_gains[0].hero_id, 3003);
    assert!(!applied.hero_gains[0].is_first);
    assert_eq!(applied.hero_gains[0].duplicate_count, 1);
    assert!(
        use_items(&db, 1, use_entry(401001, 1), Some(3003))
            .await
            .is_err()
    );
}
