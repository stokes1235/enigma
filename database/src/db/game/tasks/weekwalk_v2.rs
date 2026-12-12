use super::{TaskType, ensure_tasks_for_type, sync_progress};
use crate::models::game::tasks::UserTask;
use sqlx::SqlitePool;

pub async fn sync_weekwalk_v2_tasks(db: &SqlitePool, user: i64) -> sqlx::Result<Vec<UserTask>> {
    ensure_tasks_for_type(db, user, TaskType::WeekWalkV2).await?;
    let rows: Vec<(i32, i32)> =
        sqlx::query_as("SELECT layer_id,result FROM user_weekwalk_v2_cups WHERE user_id=?")
            .bind(user)
            .fetch_all(db)
            .await?;
    let mut updates = vec![];
    for task in config::get()
        .task_weekwalk_ver2
        .iter()
        .filter(|t| t.is_online != 0)
    {
        let params = task
            .listener_param
            .split('#')
            .map(str::parse::<i32>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
        let (layer, min, max) = match (task.listener_type.as_str(), params.as_slice()) {
            ("WeekwalkVer2SeasonCup", [min, max]) => (None, *min, *max),
            ("WeekwalkVer2LayerCup", [layer, min, max]) => (Some(*layer), *min, *max),
            _ => {
                return Err(sqlx::Error::Protocol(format!(
                    "unsupported waking-dream task {}",
                    task.id
                )));
            }
        };
        let progress = rows
            .iter()
            .filter(|(id, result)| {
                (*result >= min && *result <= max)
                    && layer.is_none_or(|number| {
                        config::get()
                            .weekwalk_ver2
                            .get(*id)
                            .is_some_and(|l| l.layer == number)
                    })
            })
            .count() as i32;
        if let Some(updated) = sync_progress(
            db,
            user,
            TaskType::WeekWalkV2.id(),
            task.id,
            progress,
            task.max_progress,
        )
        .await?
        {
            updates.push(updated);
        }
    }
    Ok(updates)
}
