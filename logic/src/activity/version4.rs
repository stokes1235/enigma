use crate::error::AppError;
use serde::{Serialize, de::DeserializeOwned};
use sqlx::{Sqlite, Transaction};

pub const MATCH3: i32 = 49;
pub const LOTTERY: i32 = 50;
pub const SCRATCH: i32 = 51;
pub const BADGES: i32 = 52;
pub const COLLEGE: i32 = 53;
pub const SONNET: i32 = 54;

/// Reserve the row before reading it. Concurrent requests cannot both spend
/// against the same old state, and rewards share this transaction.
pub async fn load<T: DeserializeOwned + Default>(
    tx: &mut Transaction<'_, Sqlite>,
    user: i64,
    activity: i32,
    kind: i32,
) -> Result<T, AppError> {
    sqlx::query("INSERT OR IGNORE INTO user_activity_state (user_id, activity_id, kind, entry_id, state, progress, ext, updated_at) VALUES (?, ?, ?, 0, 0, 0, '{}', ?)")
        .bind(user).bind(activity).bind(kind).bind(common::time::ServerTime::now_ms())
        .execute(&mut **tx).await?;
    let json: String = sqlx::query_scalar("SELECT ext FROM user_activity_state WHERE user_id = ? AND activity_id = ? AND kind = ? AND entry_id = 0")
        .bind(user).bind(activity).bind(kind).fetch_one(&mut **tx).await?;
    Ok(serde_json::from_str(&json)?)
}

pub async fn save<T: Serialize>(
    tx: &mut Transaction<'_, Sqlite>,
    user: i64,
    activity: i32,
    kind: i32,
    value: &T,
) -> Result<(), AppError> {
    sqlx::query("UPDATE user_activity_state SET ext = ?, updated_at = ? WHERE user_id = ? AND activity_id = ? AND kind = ? AND entry_id = 0")
        .bind(serde_json::to_string(value)?).bind(common::time::ServerTime::now_ms())
        .bind(user).bind(activity).bind(kind).execute(&mut **tx).await?;
    Ok(())
}

pub fn validate(activity: i32, activity_type: i32, now: i64) -> Result<(), AppError> {
    #[cfg(test)]
    crate::init_test_server_config();
    let valid = config::configs::get()
        .activity
        .get(activity)
        .is_some_and(|a| a.type_id == activity_type)
        && super::schedule::get(activity)
            .is_some_and(|s| now >= 0 && s.start_time <= now as u64 && now as u64 <= s.end_time);
    if valid {
        Ok(())
    } else {
        Err(AppError::InvalidRequest)
    }
}

#[cfg(test)]
pub async fn test_pool() -> sqlx::SqlitePool {
    config::init(&format!(
        "{}/../data/excel2json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    crate::init_test_server_config();
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    database::run_migrations(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id,username,created_at,updated_at) VALUES (1,'version4',0,0)")
        .execute(&pool)
        .await
        .unwrap();
    pool
}
