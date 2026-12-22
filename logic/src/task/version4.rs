use super::{TaskType, UserTask};
use crate::error::AppError;
use sqlx::SqlitePool;

/// Reconstruct permanent objectives from saved gameplay, including objectives
/// completed before the concert's later opening date. Claims remain one-time.
pub async fn reconcile(db: &SqlitePool, user: i64, types: &[i32]) -> Result<(), AppError> {
    let tables = config::configs::get();
    let sonnet = types.is_empty() || types.contains(&TaskType::SonnetInterchapter.id());
    let flip = types.is_empty() || types.contains(&TaskType::ConcertFlip.id());
    if !sonnet && !flip {
        return Ok(());
    }
    if sonnet {
        database::db::game::tasks::ensure_tasks_for_type(db, user, TaskType::SonnetInterchapter)
            .await?;
    }
    if flip {
        database::db::game::tasks::ensure_tasks_for_type(db, user, TaskType::ConcertFlip).await?;
    }
    let mut tx = db.begin().await?;
    let episodes = sqlx::query_scalar::<_, i32>(
        "SELECT episode_id FROM user_dungeons WHERE user_id=? AND star>0",
    )
    .bind(user)
    .fetch_all(&mut *tx)
    .await?;
    let mut targets = Vec::new();
    if sonnet {
        for task in tables.sonnet_task.iter().filter(|t| t.is_online != 0) {
            let progress = match task.listener_type.as_str() {
                "EpisodePassCount" => i32::from(
                    task.listener_param
                        .parse::<i32>()
                        .is_ok_and(|id| episodes.contains(&id)),
                ),
                "TaskFinish" => {
                    let ids = task
                        .listener_param
                        .strip_prefix("taskIds=")
                        .unwrap_or("")
                        .split('#')
                        .filter_map(|x| x.parse::<i32>().ok());
                    let mut count = 0;
                    for id in ids {
                        let claimed:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM user_tasks WHERE user_id=? AND type_id=81 AND task_id=? AND finish_count>0)")
                            .bind(user).bind(id).fetch_one(&mut *tx).await?;
                        count += i32::from(claimed);
                    }
                    count
                }
                _ => continue,
            };
            targets.push((
                TaskType::SonnetInterchapter.id(),
                task.id,
                progress,
                task.max_progress,
            ));
        }
    }
    if flip {
        for task in tables
            .activity246_task
            .iter()
            .filter(|t| t.is_online != 0 && t.loop_type == 3)
        {
            let progress = match task.listener_type.as_str() {
                "EpisodeFinish" => i32::from(
                    task.listener_param
                        .parse::<i32>()
                        .is_ok_and(|id| episodes.contains(&id)),
                ),
                "Act244Episode" => {
                    let Some((act, id)) = task
                        .listener_param
                        .split_once('#')
                        .and_then(|(a, e)| Some((a.parse::<i32>().ok()?, e.parse::<i32>().ok()?)))
                    else {
                        continue;
                    };
                    let ext:Option<String>=sqlx::query_scalar("SELECT ext FROM user_activity_state WHERE user_id=? AND activity_id=? AND kind=49 AND entry_id=0")
                        .bind(user).bind(act).fetch_optional(&mut *tx).await?;
                    let value: serde_json::Value =
                        serde_json::from_str(ext.as_deref().unwrap_or("{}"))?;
                    i32::from(
                        value
                            .get("episodes")
                            .and_then(|e| e.get(id.to_string()))
                            .and_then(|e| e.get("isPass").or_else(|| e.get("is_pass")))
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                    )
                }
                "Act128AllBossTotalPoint" => {
                    let boss = task
                        .listener_param
                        .parse::<i32>()
                        .map_err(|_| AppError::InvalidRequest)?;
                    // The native task uses boss 1/2's highest evaluation, not a
                    // sum of repeat attempts at that boss.
                    sqlx::query_scalar::<_,i32>("SELECT progress FROM user_activity_state WHERE user_id=? AND activity_id=? AND kind=37 AND entry_id=?")
                        .bind(user).bind(task.open_limit_act_id).bind(boss).fetch_optional(&mut *tx).await?.unwrap_or(0)
                }
                // Other task families keep their own authoritative event progress.
                _ => continue,
            };
            targets.push((
                TaskType::ConcertFlip.id(),
                task.id,
                progress,
                task.max_progress,
            ));
        }
    }
    for (kind, id, progress, max) in targets {
        let progress = progress.clamp(0, max.max(1));
        sqlx::query("UPDATE user_tasks SET progress=MAX(progress,?), has_finished=CASE WHEN MAX(progress,?)>=? AND finish_count=0 THEN 1 ELSE has_finished END WHERE user_id=? AND type_id=? AND task_id=?")
            .bind(progress).bind(progress).bind(max).bind(user).bind(kind).bind(id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

pub fn validate_claim(task: &UserTask) -> Result<(), AppError> {
    if task.type_id == TaskType::ConcertFlip.id() {
        crate::activity::version4::validate(
            task.activity_id,
            246,
            common::time::ServerTime::now_ms(),
        )?;
    }
    Ok(())
}
