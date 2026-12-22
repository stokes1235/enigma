mod snapshot;

use super::tasks::TaskEvent;
use crate::models::game::achievements::Achievement;
use anyhow::Result;
use common::time::ServerTime;
use sqlx::{QueryBuilder, Sqlite, SqlitePool, Transaction};
use std::collections::{BTreeMap, HashMap, HashSet};

pub async fn get_achievements(pool: &SqlitePool, user_id: i64) -> Result<Vec<Achievement>> {
    Ok(
        sqlx::query_as("SELECT * FROM user_achievements WHERE user_id = ? ORDER BY achievement_id")
            .bind(user_id)
            .fetch_all(pool)
            .await?,
    )
}

pub async fn reconcile_snapshot(pool: &SqlitePool, user_id: i64) -> Result<()> {
    let mut tx = pool.begin().await?;
    reconcile_in_transaction(&mut tx, user_id).await?;
    tx.commit().await?;
    Ok(())
}

async fn reconcile_in_transaction(
    tx: &mut Transaction<'_, Sqlite>,
    user: i64,
) -> Result<Vec<Achievement>> {
    let tables = config::get();
    let now = i64::from(ServerTime::now_sec_i32());
    // Keep the complete task catalog expected by the client, without one SQL
    // statement per unchanged task on every subsequent progress event.
    for tasks in tables.achievement_task.all().chunks(200) {
        let mut q = QueryBuilder::<Sqlite>::new(
            "INSERT INTO user_achievements (user_id,achievement_id,progress,has_finish,is_new,finish_time,created_at,updated_at) ",
        );
        q.push_values(tasks, |mut row, task| {
            row.push_bind(user)
                .push_bind(task.id)
                .push("0")
                .push("0")
                .push("0")
                .push("0")
                .push_bind(now)
                .push_bind(now);
        });
        q.push(" ON CONFLICT DO NOTHING");
        q.build().execute(&mut **tx).await?;
    }
    let mut saved: HashMap<i32, Achievement> =
        sqlx::query_as::<_, Achievement>("SELECT * FROM user_achievements WHERE user_id=?")
            .bind(user)
            .fetch_all(&mut **tx)
            .await?
            .into_iter()
            .map(|a| (a.achievement_id, a))
            .collect();
    let mut facts = snapshot::Facts::load(tx, user).await?;
    facts.recover_plot_finishes(&saved);
    let mut changed = BTreeMap::new();
    for task in tables.achievement_task.iter() {
        let old = saved.get(&task.id).cloned();
        let value = facts.value(task).unwrap_or_default();
        if let Some(next) =
            set_snapshot_progress(tx, user, task.id, value, task.max_progress, old.as_ref()).await?
        {
            saved.insert(task.id, next.clone());
            changed.insert(task.id, next);
        }
    }
    let dependencies = tables
        .achievement_task
        .iter()
        .filter(|t| t.listener_type == "AchievementTaskFinish")
        .collect::<Vec<_>>();
    // A parent can precede its children in the data file. Resolve the small
    // dependency graph to a fixed point; malformed cycles never grant progress.
    for _ in 0..=dependencies.len() {
        let mut advanced = false;
        for task in &dependencies {
            let Ok(ids) = task
                .listener_param
                .split('#')
                .map(str::parse::<i32>)
                .collect::<Result<HashSet<_>, _>>()
            else {
                continue;
            };
            let value = ids
                .iter()
                .filter(|id| saved.get(id).is_some_and(|a| a.has_finish))
                .count() as i32;
            let old = saved.get(&task.id).cloned();
            if let Some(next) =
                set_snapshot_progress(tx, user, task.id, value, task.max_progress, old.as_ref())
                    .await?
            {
                advanced = true;
                saved.insert(task.id, next.clone());
                changed.insert(task.id, next);
            }
        }
        if !advanced {
            break;
        }
    }
    Ok(changed.into_values().collect())
}

pub async fn sync_event(
    pool: &SqlitePool,
    user_id: i64,
    event: TaskEvent,
) -> Result<Vec<Achievement>> {
    let mut tx = pool.begin().await?;
    let updated = sync_event_in_transaction(&mut tx, user_id, event).await?;
    tx.commit().await?;
    Ok(updated)
}

/// Before the initial catalog arrives, keep the established event push order
/// without mixing unrelated historical snapshot repairs into that event.
pub fn event_updates(event: TaskEvent, changes: Vec<Achievement>) -> Vec<Achievement> {
    let tables = config::get();
    let mut relevant = HashSet::new();
    for task in tables.achievement_task.iter() {
        let direct = event
            .achievement_increment(&task.listener_type, &task.listener_param)
            .is_some()
            || event
                .progress(&task.listener_type, &task.listener_param)
                .is_some()
            || match (event, task.listener_type.as_str()) {
                (
                    TaskEvent::HeroStoryPlotFinish { plot_group_id, .. },
                    "HeroStoryPlotFinishMultiple",
                ) => task
                    .listener_param
                    .split('#')
                    .any(|id| id.parse::<i32>() == Ok(plot_group_id)),
                (
                    TaskEvent::Act244 {
                        activity_id,
                        episode_id,
                    },
                    "Act244Episode",
                ) => task.listener_param == format!("{activity_id}#{episode_id}"),
                _ => false,
            };
        if direct {
            relevant.insert(task.id);
        }
    }
    loop {
        let before = relevant.len();
        for task in tables
            .achievement_task
            .iter()
            .filter(|t| t.listener_type == "AchievementTaskFinish")
        {
            if task
                .listener_param
                .split('#')
                .filter_map(|id| id.parse::<i32>().ok())
                .any(|id| relevant.contains(&id))
            {
                relevant.insert(task.id);
            }
        }
        if relevant.len() == before {
            break;
        }
    }
    changes
        .into_iter()
        .filter(|a| relevant.contains(&a.achievement_id))
        .collect()
}

pub async fn sync_event_in_transaction(
    tx: &mut Transaction<'_, Sqlite>,
    user: i64,
    event: TaskEvent,
) -> Result<Vec<Achievement>> {
    let fact = match event {
        TaskEvent::HeroStoryPlotFinish {
            activity_id,
            plot_group_id,
        } => Some(("hero_plot", activity_id, plot_group_id)),
        TaskEvent::Act244 {
            activity_id,
            episode_id,
        } => Some(("act244", activity_id, episode_id)),
        _ => None,
    };
    if let Some((kind, scope, entry)) = fact {
        sqlx::query("INSERT INTO user_achievement_facts (user_id,kind,scope_id,entry_id,completed_at) VALUES (?,?,?,?,?) ON CONFLICT DO NOTHING")
            .bind(user).bind(kind).bind(scope).bind(entry).bind(ServerTime::now_sec_i32()).execute(&mut **tx).await?;
    }
    let mut changed = BTreeMap::new();
    for task in config::get().achievement_task.iter() {
        // Plot completions are rebuilt from distinct facts below, including the
        // multi-plot Beryl achievement. Rewatching a plot is not another finish.
        if task.listener_type == "HeroStoryPlotFinish" {
            continue;
        }
        let Some(increment) = event
            .achievement_increment(&task.listener_type, &task.listener_param)
            .filter(|v| *v > 0)
        else {
            continue;
        };
        let old = get_in_transaction(tx, user, task.id).await?;
        let value = old
            .as_ref()
            .map_or(0, |a| a.progress)
            .saturating_add(increment);
        if let Some(next) =
            set_snapshot_progress(tx, user, task.id, value, task.max_progress, old.as_ref()).await?
        {
            changed.insert(task.id, next);
        }
    }
    for next in reconcile_in_transaction(tx, user).await? {
        changed.insert(next.achievement_id, next);
    }
    Ok(changed.into_values().collect())
}

async fn get_in_transaction(
    tx: &mut Transaction<'_, Sqlite>,
    user: i64,
    id: i32,
) -> Result<Option<Achievement>> {
    Ok(
        sqlx::query_as("SELECT * FROM user_achievements WHERE user_id=? AND achievement_id=?")
            .bind(user)
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?,
    )
}

async fn set_snapshot_progress(
    tx: &mut Transaction<'_, Sqlite>,
    user: i64,
    id: i32,
    value: i32,
    goal: i32,
    old: Option<&Achievement>,
) -> Result<Option<Achievement>> {
    if goal <= 0 {
        return Ok(None);
    }
    let now = ServerTime::now_sec_i32();
    let progress = if old.is_some_and(|a| a.has_finish) {
        goal
    } else {
        value.max(old.map_or(0, |a| a.progress)).clamp(0, goal)
    };
    let finished = progress >= goal;
    let is_new = finished && old.is_none_or(|a| a.is_new || !a.has_finish);
    let finish_time = if !finished {
        0
    } else {
        old.map(|a| a.finish_time).filter(|t| *t > 0).unwrap_or(now)
    };
    if old.is_some_and(|a| {
        a.progress == progress
            && a.has_finish == finished
            && a.is_new == is_new
            && a.finish_time == finish_time
    }) {
        return Ok(None);
    }
    let next = Achievement {
        user_id: user,
        achievement_id: id,
        progress,
        has_finish: finished,
        is_new,
        finish_time,
        created_at: old.map_or(i64::from(now), |a| a.created_at),
        updated_at: i64::from(now),
    };
    sqlx::query("INSERT INTO user_achievements (user_id,achievement_id,progress,has_finish,is_new,finish_time,created_at,updated_at) VALUES (?,?,?,?,?,?,?,?) ON CONFLICT(user_id,achievement_id) DO UPDATE SET progress=excluded.progress,has_finish=excluded.has_finish,is_new=excluded.is_new,finish_time=excluded.finish_time,updated_at=excluded.updated_at")
        .bind(user).bind(id).bind(progress).bind(finished).bind(is_new).bind(finish_time).bind(next.created_at).bind(next.updated_at).execute(&mut **tx).await?;
    Ok(Some(next))
}

pub async fn update_achievement_progress(
    pool: &SqlitePool,
    user: i64,
    id: i32,
    progress: i32,
) -> Result<()> {
    let goal = config::get()
        .achievement_task
        .get(id)
        .ok_or_else(|| anyhow::anyhow!("unknown achievement task {id}"))?
        .max_progress;
    let mut tx = pool.begin().await?;
    let old = get_in_transaction(&mut tx, user, id).await?;
    set_snapshot_progress(&mut tx, user, id, progress, goal, old.as_ref()).await?;
    tx.commit().await?;
    Ok(())
}

pub async fn finish_achievement(pool: &SqlitePool, user: i64, id: i32) -> Result<()> {
    let goal = config::get()
        .achievement_task
        .get(id)
        .ok_or_else(|| anyhow::anyhow!("unknown achievement task {id}"))?
        .max_progress;
    update_achievement_progress(pool, user, id, goal).await
}

/// Called once by authoritative, transactional Mane score settlement. A saved
/// highest score cannot reconstruct how many repeat investigations were played.
/// New qualifying attempts therefore update these lifetime counters directly.
pub async fn record_mane_score_in_transaction(
    tx: &mut Transaction<'_, Sqlite>,
    user: i64,
    activity: i32,
    stage: i32,
    score: i32,
) -> Result<()> {
    let Some(boss_type) = config::get().activity128_boss_type(activity, stage) else {
        return Ok(());
    };
    // This runs before storing the new score, so old saved bests establish a
    // lower bound without counting this investigation twice on a new account.
    let facts = snapshot::Facts::load(tx, user).await?;
    for task in config::get()
        .achievement_task
        .iter()
        .filter(|t| t.listener_type == "AllAct128BossTypeHighestPointCount")
    {
        let Ok(p) = task
            .listener_param
            .split('#')
            .map(str::parse::<i32>)
            .collect::<Result<Vec<_>, _>>()
        else {
            continue;
        };
        if !matches!(p.as_slice(),[kind,minimum] if *kind==boss_type && score>=*minimum) {
            continue;
        }
        let old = get_in_transaction(tx, user, task.id).await?;
        let value = old
            .as_ref()
            .map_or(0, |a| a.progress)
            .max(facts.value(task).unwrap_or_default())
            .saturating_add(1);
        set_snapshot_progress(tx, user, task.id, value, task.max_progress, old.as_ref()).await?;
    }
    Ok(())
}

pub async fn clear_new_flags(
    pool: &SqlitePool,
    user_id: i64,
    achievement_ids: Vec<i32>,
) -> Result<Vec<Achievement>> {
    if achievement_ids.is_empty() {
        return Ok(Vec::new());
    }

    let mut query =
        QueryBuilder::<Sqlite>::new("UPDATE user_achievements SET is_new = 0, updated_at = ");
    query
        .push_bind(i64::from(ServerTime::now_sec_i32()))
        .push(" WHERE user_id = ")
        .push_bind(user_id)
        .push(" AND achievement_id IN (");
    let mut ids = query.separated(", ");
    for achievement_id in achievement_ids {
        ids.push_bind(achievement_id);
    }
    ids.push_unseparated(") RETURNING *");

    Ok(query.build_query_as().fetch_all(pool).await?)
}
