use crate::db::game::items as item_db;
use common::time::ServerTime;
use sonettobuf;
use sqlx::{FromRow, SqlitePool};

#[async_trait::async_trait]
pub trait ItemModel<T>: Send + Sync {
    async fn get_all(&self) -> Result<Vec<T>, sqlx::Error>;
    async fn get(&self, item_id: i64) -> Result<Option<T>, sqlx::Error>;
    async fn create(&self, item_id: i32, amount: i32) -> Result<Vec<i32>, sqlx::Error>;
    async fn update_quantity(&self, item_id: i32, delta: i32) -> Result<bool, sqlx::Error>;
}

pub struct UserItemModel {
    user_id: i64,
    pool: SqlitePool,
}

#[derive(Debug, Clone, FromRow)]
pub struct Item {
    pub user_id: i64,
    pub item_id: i64,
    pub quantity: i32,
    pub last_use_time: Option<i64>,
    pub last_update_time: Option<i64>,
    pub total_gain_count: i64,
}

impl From<Item> for sonettobuf::Item {
    fn from(item: Item) -> Self {
        sonettobuf::Item {
            item_id: Some(item.item_id as u32),
            quantity: Some(item.quantity),
            last_use_time: item.last_use_time.map(|t| t as u64),
            last_update_time: item.last_update_time.map(|t| t as u64),
            total_gain_count: Some(item.total_gain_count),
        }
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct PowerItem {
    pub uid: i64,
    pub user_id: i64,
    pub item_id: i64,
    pub quantity: i32,
    pub expire_time: i32,
    pub created_at: i64,
}

impl From<PowerItem> for sonettobuf::PowerItem {
    fn from(item: PowerItem) -> Self {
        sonettobuf::PowerItem {
            uid: Some(item.uid),
            item_id: Some(item.item_id),
            quantity: Some(item.quantity),
            expire_time: Some(item.expire_time),
        }
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct InsightItem {
    pub uid: i64,
    pub user_id: i64,
    pub item_id: i32,
    pub quantity: i32,
    pub expire_time: i32,
}

impl From<InsightItem> for sonettobuf::InsightItem {
    fn from(item: InsightItem) -> Self {
        sonettobuf::InsightItem {
            uid: Some(item.uid),
            item_id: Some(item.item_id),
            quantity: Some(item.quantity),
            expire_time: Some(item.expire_time),
        }
    }
}

impl UserItemModel {
    pub fn new(user_id: i64, pool: SqlitePool) -> Self {
        Self { user_id, pool }
    }
}

#[async_trait::async_trait]
impl ItemModel<Item> for UserItemModel {
    async fn get_all(&self) -> Result<Vec<Item>, sqlx::Error> {
        sqlx::query_as::<_, Item>(
            "SELECT user_id, item_id, quantity, last_use_time, last_update_time, total_gain_count
             FROM items WHERE user_id = ? ORDER BY item_id",
        )
        .bind(self.user_id)
        .fetch_all(&self.pool)
        .await
    }

    async fn get(&self, item_id: i64) -> Result<Option<Item>, sqlx::Error> {
        sqlx::query_as::<_, Item>(
            "SELECT user_id, item_id, quantity, last_use_time, last_update_time, total_gain_count
             FROM items WHERE user_id = ? AND item_id = ?",
        )
        .bind(self.user_id)
        .bind(item_id)
        .fetch_optional(&self.pool)
        .await
    }

    async fn create(&self, item_id: i32, amount: i32) -> Result<Vec<i32>, sqlx::Error> {
        sqlx::query(
            "INSERT INTO items (user_id, item_id, quantity, last_update_time, total_gain_count)
             VALUES (?, ?, ?, ?, ?)
             ON CONFLICT(user_id, item_id) DO UPDATE SET
                 quantity = quantity + excluded.quantity,
                 last_update_time = excluded.last_update_time,
                 total_gain_count = total_gain_count + excluded.total_gain_count",
        )
        .bind(self.user_id)
        .bind(item_id)
        .bind(amount)
        .bind(ServerTime::now_ms())
        .bind(amount)
        .execute(&self.pool)
        .await?;

        Ok(vec![item_id])
    }

    async fn update_quantity(&self, item_id: i32, delta: i32) -> Result<bool, sqlx::Error> {
        let current: Option<i32> =
            sqlx::query_scalar("SELECT quantity FROM items WHERE user_id = ? AND item_id = ?")
                .bind(self.user_id)
                .bind(item_id as i64)
                .fetch_optional(&self.pool)
                .await?;

        let current_qty = current.unwrap_or(0);

        if delta < 0 && current_qty < delta.abs() {
            return Ok(false);
        }

        let timestamp = ServerTime::now_ms();
        sqlx::query(
            "UPDATE items
                 SET quantity = quantity + ?,
                     last_use_time = ?,
                     last_update_time = ?
                 WHERE user_id = ? AND item_id = ?",
        )
        .bind(delta)
        .bind(timestamp)
        .bind(timestamp)
        .bind(self.user_id)
        .bind(item_id as i64)
        .execute(&self.pool)
        .await?;

        Ok(true)
    }
}

enum BatchKind {
    Power,
    Insight,
}

impl UserItemModel {
    async fn subtract_batches(
        &self,
        kind: BatchKind,
        item_id: i32,
        mut remaining: i64,
    ) -> Result<bool, sqlx::Error> {
        let (select, update, delete) = match kind {
            BatchKind::Power => (
                "SELECT uid, quantity FROM power_items
                 WHERE user_id = ? AND item_id = ? AND quantity > 0
                   AND (expire_time = 0 OR expire_time > ?) ORDER BY created_at, uid",
                "UPDATE power_items SET quantity = quantity - ?
                 WHERE user_id = ? AND uid = ? AND quantity >= ?",
                "DELETE FROM power_items WHERE user_id = ? AND uid = ? AND quantity = 0",
            ),
            BatchKind::Insight => (
                "SELECT uid, quantity FROM insight_items
                 WHERE user_id = ? AND item_id = ? AND quantity > 0 AND expire_time > ? ORDER BY uid",
                "UPDATE insight_items SET quantity = quantity - ?
                 WHERE user_id = ? AND uid = ? AND quantity >= ?",
                "DELETE FROM insight_items WHERE user_id = ? AND uid = ? AND quantity = 0",
            ),
        };
        let mut tx = self.pool.begin().await?;
        let batches = sqlx::query_as::<_, (i64, i64)>(select)
            .bind(self.user_id)
            .bind(item_id)
            .bind(ServerTime::now_ms() / 1000)
            .fetch_all(&mut *tx)
            .await?;
        for (uid, quantity) in batches {
            let used = remaining.min(quantity);
            let result = sqlx::query(update)
                .bind(used)
                .bind(self.user_id)
                .bind(uid)
                .bind(used)
                .execute(&mut *tx)
                .await?;
            if result.rows_affected() != 1 {
                return Ok(false);
            }
            if used == quantity {
                sqlx::query(delete)
                    .bind(self.user_id)
                    .bind(uid)
                    .execute(&mut *tx)
                    .await?;
            }
            remaining -= used;
            if remaining == 0 {
                tx.commit().await?;
                return Ok(true);
            }
        }
        // An insufficient balance rolls the whole request back.
        Ok(false)
    }
}

#[async_trait::async_trait]
impl ItemModel<PowerItem> for UserItemModel {
    async fn get_all(&self) -> Result<Vec<PowerItem>, sqlx::Error> {
        item_db::get_all_power_items(&self.pool, self.user_id).await
    }

    async fn get(&self, item_id: i64) -> Result<Option<PowerItem>, sqlx::Error> {
        let Ok(item_id) = u32::try_from(item_id) else {
            return Ok(None);
        };
        item_db::get_power_item(&self.pool, self.user_id, item_id).await
    }

    async fn create(&self, item_id: i32, amount: i32) -> Result<Vec<i32>, sqlx::Error> {
        item_db::add_power_items(&self.pool, self.user_id, &[(item_id, amount)]).await
    }

    async fn update_quantity(&self, item_id: i32, delta: i32) -> Result<bool, sqlx::Error> {
        if delta < 0 {
            return self
                .subtract_batches(BatchKind::Power, item_id, -i64::from(delta))
                .await;
        }
        if delta > 0 {
            ItemModel::<PowerItem>::create(self, item_id, delta).await?;
        }
        Ok(true)
    }
}

#[async_trait::async_trait]
impl ItemModel<InsightItem> for UserItemModel {
    async fn get_all(&self) -> Result<Vec<InsightItem>, sqlx::Error> {
        item_db::get_all_insight_items(&self.pool, self.user_id).await
    }

    async fn get(&self, item_id: i64) -> Result<Option<InsightItem>, sqlx::Error> {
        let Ok(item_id) = u32::try_from(item_id) else {
            return Ok(None);
        };
        item_db::get_insight_item(&self.pool, self.user_id, item_id).await
    }

    async fn create(&self, item_id: i32, amount: i32) -> Result<Vec<i32>, sqlx::Error> {
        item_db::add_insight_items(&self.pool, self.user_id, &[(item_id, amount)]).await
    }

    async fn update_quantity(&self, item_id: i32, delta: i32) -> Result<bool, sqlx::Error> {
        if delta < 0 {
            return self
                .subtract_batches(BatchKind::Insight, item_id, -i64::from(delta))
                .await;
        }
        if delta > 0 {
            ItemModel::<InsightItem>::create(self, item_id, delta).await?;
        }
        Ok(true)
    }
}

impl UserItemModel {
    pub async fn get_item(&self, item_id: u32) -> Result<Option<Item>, sqlx::Error> {
        ItemModel::<Item>::get(self, item_id as i64).await
    }

    pub async fn get_all_items(&self) -> Result<Vec<Item>, sqlx::Error> {
        ItemModel::<Item>::get_all(self).await
    }

    pub async fn get_all_power_items(&self) -> Result<Vec<PowerItem>, sqlx::Error> {
        ItemModel::<PowerItem>::get_all(self).await
    }

    pub async fn get_all_insight_items(&self) -> Result<Vec<InsightItem>, sqlx::Error> {
        ItemModel::<InsightItem>::get_all(self).await
    }

    pub async fn create_items(&self, items: Vec<(u32, i32)>) -> Result<Vec<i32>, sqlx::Error> {
        let mut all_changed_ids = Vec::new();
        for (item_id, amount) in items {
            let changed = ItemModel::<Item>::create(self, item_id as i32, amount).await?;
            all_changed_ids.extend(changed);
        }
        Ok(all_changed_ids)
    }

    pub async fn create_power_items(
        &self,
        items: Vec<(i32, i32)>,
    ) -> Result<Vec<i32>, sqlx::Error> {
        item_db::add_power_items(&self.pool, self.user_id, &items).await
    }

    pub async fn create_insight_items(
        &self,
        items: Vec<(i32, i32)>,
    ) -> Result<Vec<i32>, sqlx::Error> {
        item_db::add_insight_items(&self.pool, self.user_id, &items).await
    }

    pub async fn update_item_quantity(
        &self,
        item_id: i32,
        delta: i32,
    ) -> Result<bool, sqlx::Error> {
        ItemModel::<Item>::update_quantity(self, item_id, delta).await
    }

    pub async fn add_item_quantity(&self, item_id: i32, amount: i32) -> Result<bool, sqlx::Error> {
        self.update_item_quantity(item_id, amount).await
    }

    pub async fn remove_item_quantity(
        &self,
        item_id: u32,
        amount: i32,
    ) -> Result<bool, sqlx::Error> {
        self.update_item_quantity(item_id as i32, -amount).await
    }

    pub async fn update_power_item_quantity(
        &self,
        item_id: i32,
        delta: i32,
    ) -> Result<bool, sqlx::Error> {
        ItemModel::<PowerItem>::update_quantity(self, item_id, delta).await
    }

    pub async fn add_power_item_quantity(
        &self,
        item_id: i32,
        amount: i32,
    ) -> Result<bool, sqlx::Error> {
        if amount <= 0 {
            return Ok(false);
        }
        self.update_power_item_quantity(item_id, amount).await
    }

    pub async fn remove_power_item_quantity(
        &self,
        item_id: i32,
        amount: i32,
    ) -> Result<bool, sqlx::Error> {
        if amount <= 0 {
            return Ok(false);
        }
        self.update_power_item_quantity(item_id, -amount).await
    }

    pub async fn update_insight_item_quantity(
        &self,
        item_id: i32,
        delta: i32,
    ) -> Result<bool, sqlx::Error> {
        ItemModel::<InsightItem>::update_quantity(self, item_id, delta).await
    }

    pub async fn add_insight_item_quantity(
        &self,
        item_id: i32,
        amount: i32,
    ) -> Result<bool, sqlx::Error> {
        if amount <= 0 {
            return Ok(false);
        }
        self.update_insight_item_quantity(item_id, amount).await
    }

    pub async fn remove_insight_item_quantity(
        &self,
        item_id: i32,
        amount: i32,
    ) -> Result<bool, sqlx::Error> {
        if amount <= 0 {
            return Ok(false);
        }
        self.update_insight_item_quantity(item_id, -amount).await
    }
}
