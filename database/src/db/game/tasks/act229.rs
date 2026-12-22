use super::{TaskType, ensure_tasks_for_type_in_transaction};
use crate::models::game::tasks::UserTask;
use common::time::ServerTime;
use sqlx::{Sqlite, SqlitePool, Transaction};

pub async fn sync_tasks(db: &SqlitePool, user_id: i64) -> sqlx::Result<Vec<UserTask>> {
    let mut tx = db.begin().await?;
    let updated = sync_tasks_in_transaction(&mut tx, user_id).await?;
    tx.commit().await?;
    Ok(updated)
}

/// Rebuild achievements from the same current stage results shown by the client.
/// Keep earned achievements across team resets, but do not combine individual
/// historical bests earned using mutually exclusive, unlocked lineups.
pub async fn sync_tasks_in_transaction(
    tx: &mut Transaction<'_, Sqlite>,
    user_id: i64,
) -> sqlx::Result<Vec<UserTask>> {
    ensure_tasks_for_type_in_transaction(tx, user_id, TaskType::Activity229).await?;
    let stars = sqlx::query_as::<_, (i32, i32, i32)>(
        "SELECT activity_id, stage_id, star FROM user_activity229_stages WHERE user_id = ?",
    )
    .bind(user_id)
    .fetch_all(&mut **tx)
    .await?;
    let tasks = sqlx::query_as::<_, UserTask>(
        "SELECT user_id, type_id, task_id, progress, has_finished, finish_count,
                expiry_time, min_type_id, activity_id, created_at, updated_at
         FROM user_tasks WHERE user_id = ? AND type_id = ?",
    )
    .bind(user_id)
    .bind(TaskType::Activity229.id())
    .fetch_all(&mut **tx)
    .await?;
    let tables = config::configs::get();
    let mut updated = Vec::new();
    for task in tasks {
        let Some(config) = tables
            .activity229_task
            .get(task.task_id)
            .filter(|t| t.is_online != 0)
        else {
            continue;
        };
        let progress = task_progress(config, &stars, tables).map_err(|reason| {
            sqlx::Error::Protocol(format!(
                "invalid focused flashback task {}: {reason}",
                config.id
            ))
        })?;
        let progress = progress
            .max(task.progress)
            .clamp(0, config.max_progress.max(1));
        let has_finished =
            progress >= config.max_progress.max(1) && task.finish_count < config.max_finish_count;
        if progress == task.progress && has_finished == task.has_finished {
            continue;
        }
        let now = ServerTime::now_ms();
        sqlx::query(
            "UPDATE user_tasks SET progress = ?, has_finished = ?, updated_at = ?
             WHERE user_id = ? AND type_id = ? AND task_id = ?",
        )
        .bind(progress)
        .bind(has_finished)
        .bind(now)
        .bind(user_id)
        .bind(task.type_id)
        .bind(task.task_id)
        .execute(&mut **tx)
        .await?;
        updated.push(UserTask {
            progress,
            has_finished,
            updated_at: now,
            ..task
        });
    }
    Ok(updated)
}

fn task_progress(
    task: &config::activity229_task::Activity229Task,
    saved: &[(i32, i32, i32)],
    tables: &config::GameDB,
) -> Result<i32, String> {
    let params = task
        .listener_param
        .split('#')
        .map(str::parse::<i32>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| err.to_string())?;
    if params.first() != Some(&task.activity_id) {
        return Err("listener activity differs from task activity".into());
    }
    let stars = tables
        .activity229_episode
        .iter()
        .filter(|row| row.activity_id == task.activity_id)
        .map(|row| {
            let star = saved
                .iter()
                .find(|(activity, stage, _)| *activity == row.activity_id && *stage == row.stage)
                .map(|(_, _, star)| (*star).max(0))
                .unwrap_or(0);
            (row.stage, star)
        })
        .collect::<Vec<_>>();
    match (task.listener_type.as_str(), params.as_slice()) {
        ("Act229Star", [_]) => Ok(stars.iter().map(|(_, star)| *star).sum()),
        ("Act229EpisodeStar", [_, stage]) => Ok(stars
            .iter()
            .find(|(id, _)| id == stage)
            .map(|(_, star)| *star)
            .unwrap_or(0)),
        ("Act229PerEpisodeStar", [_, minimum, count, higher])
            if *minimum > 0 && *count > 0 && higher >= minimum =>
        {
            Ok(i32::from(
                !stars.is_empty()
                    && stars.iter().all(|(_, star)| star >= minimum)
                    && stars.iter().filter(|(_, star)| star >= higher).count() >= *count as usize,
            ))
        }
        _ => Err(format!(
            "unsupported listener {} params {:?}",
            task.listener_type, params
        )),
    }
}
