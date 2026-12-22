use super::*;

/// Restore tickets only when the old target-as-item bug left an identifiable
/// receipt. Unknown items alone are not evidence of a failed redemption.
pub(super) async fn restore_failed_uses(db: &SqlitePool, user: i64) -> Result<(), AppError> {
    let tables = config::configs::get();
    let records = items::get_all_items(db, user).await?;
    for phantom in records.iter().filter(|item| {
        item.quantity > 0
            && i32::try_from(item.item_id).is_ok_and(|id| tables.item.get(id).is_none())
    }) {
        let Ok(target) = i32::try_from(phantom.item_id) else {
            continue;
        };
        let Some(updated) = phantom.last_update_time.filter(|time| *time > 0) else {
            continue;
        };
        let receipts = records
            .iter()
            .filter(|source| {
                let Some(used) = source.last_use_time.filter(|time| *time > 0) else {
                    return false;
                };
                if updated < used
                    || updated - used > 10_000
                    || source.total_gain_count <= i64::from(source.quantity)
                {
                    return false;
                }
                i32::try_from(source.item_id)
                    .ok()
                    .and_then(|id| tables.item.get(id))
                    .is_some_and(|item| allows_target(tables, item, target))
            })
            .collect::<Vec<_>>();
        let [source] = receipts.as_slice() else {
            continue;
        };
        let amount = i64::from(phantom.quantity)
            .min(source.total_gain_count - i64::from(source.quantity)) as i32;
        let now = ServerTime::now_ms();
        let mut tx = db.begin().await?;
        if !items::consume_item_in_transaction(&mut tx, user, target as u32, amount, now).await? {
            continue;
        }
        // A concurrent redemption or refund invalidates this receipt snapshot.
        let restored = sqlx::query(
            "UPDATE items SET quantity = quantity + ?, last_update_time = ?
            WHERE user_id = ? AND item_id = ? AND quantity = ? AND last_use_time = ?
              AND total_gain_count - quantity >= ?",
        )
        .bind(amount)
        .bind(now)
        .bind(user)
        .bind(source.item_id)
        .bind(source.quantity)
        .bind(source.last_use_time)
        .bind(amount)
        .execute(&mut *tx)
        .await?;
        if restored.rows_affected() != 1 {
            continue;
        }
        sqlx::query("DELETE FROM items WHERE user_id = ? AND item_id = ? AND quantity = 0")
            .bind(user)
            .bind(target)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
    }
    Ok(())
}

fn allows_target(tables: &config::GameDB, item: &config::item::Item, target: i32) -> bool {
    let parts = item.effect.split('|').collect::<Vec<_>>();
    let contains = |ids: &str, id| {
        ids.split('#')
            .any(|part| part.parse::<i32>().ok() == Some(id))
    };
    if item.sub_type == ItemSubType::SkinSelect as i32 {
        return tables.skin.get(target).is_some()
            && parts.first().is_some_and(|ids| contains(ids, target));
    }
    if !ItemSubType::is_destiny(item.sub_type)
        || parts.get(1).is_some_and(|ids| contains(ids, target))
    {
        return false;
    }
    let Some(destiny) = tables
        .character_destiny
        .iter()
        .find(|row| contains(&row.facets_id, target))
    else {
        return false;
    };
    item.sub_type != ItemSubType::NewDestinyLevelUp as i32
        || parts
            .get(2)
            .is_some_and(|ids| contains(ids, destiny.hero_id))
}
