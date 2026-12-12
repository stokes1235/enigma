use super::{TowerSettlement, settlement::TowerLayer};
use crate::{error::AppError, player::battle::ActiveBattle};
use database::{
    db::game::battle as battle_db,
    models::game::tower::{TowerConstId, TowerType},
};
use sonettobuf::{LayerNo, TowerBattleFinishPush};
use sqlx::{Sqlite, SqlitePool, Transaction};

pub fn is_boss_challenge(active: &ActiveBattle) -> bool {
    active.tower_type == Some(TowerType::Boss.id()) && active.layer_id.is_some_and(|id| id > 0)
}

pub async fn settle_boss_challenge_victory(
    db: &SqlitePool,
    player_id: i64,
    active: &ActiveBattle,
) -> Result<TowerSettlement, AppError> {
    if !is_boss_challenge(active) || !active.is_victory() {
        return Err(AppError::InvalidRequest);
    }
    let fight_id = active.fight_id.ok_or(AppError::InvalidRequest)?;
    let tower_type = TowerType::Boss.id();
    let tower_id = active.tower_id.ok_or(AppError::InvalidRequest)?;
    let layer_id = active.layer_id.ok_or(AppError::InvalidRequest)?;
    let layer = TowerLayer {
        tower_type: TowerType::Boss,
        tower_id,
        layer_id,
    };
    let tables = config::configs::get();
    let floor = tables
        .tower_boss_episode
        .iter()
        .find(|row| row.tower_id == tower_id && row.layer_id == layer_id)
        .filter(|row| row.episode_id == active.episode_id)
        .ok_or(AppError::InvalidRequest)?;
    let episode = tables
        .episode
        .get(floor.episode_id)
        .ok_or(AppError::InvalidRequest)?;
    if episode.chapter_id != active.chapter_id || episode.battle_id != active.battle_id {
        return Err(AppError::InvalidRequest);
    }
    let boss = tables
        .tower_boss
        .iter()
        .find(|row| row.tower_id == tower_id)
        .ok_or(AppError::InvalidRequest)?;

    let mut tx = db.begin().await?;
    battle_db::finish_fight_instance_in_transaction(&mut tx, player_id, fight_id).await?;

    // The boss challenges are a linear chain. The client uses the highest
    // passed layer to mark all earlier rewards as claimed, even after a replay.
    let advanced = sqlx::query(
        "INSERT INTO user_towers (user_id, tower_type, tower_id, pass_layer_id)
         VALUES (?, ?, ?, ?)
         ON CONFLICT(user_id, tower_type, tower_id) DO UPDATE SET pass_layer_id = excluded.pass_layer_id
         WHERE user_towers.pass_layer_id < excluded.pass_layer_id",
    )
    .bind(player_id)
    .bind(tower_type)
    .bind(tower_id)
    .bind(layer_id)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        == 1;
    let history_high_score = sqlx::query_scalar(
        "SELECT history_high_score FROM user_towers
         WHERE user_id = ? AND tower_type = ? AND tower_id = ?",
    )
    .bind(player_id)
    .bind(tower_type)
    .bind(tower_id)
    .fetch_one(&mut *tx)
    .await?;

    let (curr_high_score, layer_high_score) = sqlx::query_as(
        "INSERT INTO user_tower_layers (user_id, tower_type, tower_id, layer_id)
         VALUES (?, ?, ?, ?)
         ON CONFLICT(user_id, tower_type, tower_id, layer_id) DO UPDATE SET layer_id = excluded.layer_id
         RETURNING curr_high_score, history_high_score",
    )
    .bind(player_id)
    .bind(tower_type)
    .bind(tower_id)
    .bind(layer_id)
    .fetch_one(&mut *tx)
    .await?;
    let selected_boss = active
        .fight_group
        .as_ref()
        .and_then(|group| group.assist_boss_id)
        .unwrap_or_default();
    let episode_completed = sqlx::query(
        "INSERT INTO user_tower_episodes
            (user_id, tower_type, tower_id, layer_id, episode_id, status, assist_boss_id)
         VALUES (?, ?, ?, ?, ?, 1, ?)
         ON CONFLICT(user_id, tower_type, tower_id, layer_id, episode_id)
         DO UPDATE SET status = 1, assist_boss_id = excluded.assist_boss_id
         WHERE user_tower_episodes.status <> 1",
    )
    .bind(player_id)
    .bind(tower_type)
    .bind(tower_id)
    .bind(layer_id)
    .bind(floor.episode_id)
    .bind(selected_boss)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        == 1;
    if episode_completed {
        layer.save_team(&mut tx, player_id, active).await?;
    }

    let boss_level =
        upgrade_assist_boss(&mut tx, player_id, boss.boss_id, floor.boss_level).await?;
    let finish = TowerBattleFinishPush {
        r#type: Some(tower_type),
        tower_id: Some(tower_id),
        layer_id: Some(layer_id),
        difficulty: Some(active.difficulty.unwrap_or_default()),
        score: Some(0),
        boss_level: Some(boss_level),
        team_level: Some(active.team_level.unwrap_or_default()),
        layer: Some(LayerNo {
            layer_id: Some(layer_id),
            curr_high_score: Some(curr_high_score),
            history_high_score: Some(layer_high_score),
            episode_n_os: vec![
                layer
                    .episode_info(&mut tx, player_id, floor.episode_id)
                    .await?,
            ],
        }),
        history_high_score: Some(history_high_score),
        params: active.params.clone(),
    };
    let settlement = TowerSettlement::victory(
        &mut tx,
        player_id,
        active,
        finish,
        (advanced && episode_completed).then_some(floor.first_reward.as_str()),
    )
    .await?;
    tx.commit().await?;
    Ok(settlement)
}

async fn upgrade_assist_boss(
    tx: &mut Transaction<'_, Sqlite>,
    player_id: i64,
    boss_id: i32,
    floor_level: i32,
) -> Result<i32, AppError> {
    let old_level = sqlx::query_scalar::<_, i32>(
        "SELECT level FROM user_assist_bosses WHERE user_id = ? AND boss_id = ?",
    )
    .bind(player_id)
    .bind(boss_id)
    .fetch_optional(&mut **tx)
    .await?
    .unwrap_or_default();
    if old_level >= floor_level {
        return Ok(old_level);
    }

    let tables = config::configs::get();
    let use_talent_plan = tables
        .tower_talent_plans(boss_id)
        .map(|row| row.plan_id)
        .min()
        .unwrap_or(1);
    sqlx::query(
        "INSERT INTO user_assist_bosses (user_id, boss_id, level, use_talent_plan)
         VALUES (?, ?, ?, ?)
         ON CONFLICT(user_id, boss_id) DO UPDATE SET level = excluded.level",
    )
    .bind(player_id)
    .bind(boss_id)
    .bind(floor_level)
    .bind(use_talent_plan)
    .execute(&mut **tx)
    .await?;

    let custom_plan_count = tables
        .tower_const
        .get(TowerConstId::CustomTalentPlanCount.id())
        .and_then(|row| row.value.parse::<i32>().ok())
        .unwrap_or(1);
    let mut total_points = 0;
    let mut gained_points = 0;
    for level in tables
        .tower_assist_development(boss_id)
        .filter(|row| row.level <= floor_level)
    {
        total_points += level.talent_point;
        if level.level > old_level {
            gained_points += level.talent_point;
        }
    }
    for plan_id in 1..=custom_plan_count {
        sqlx::query(
            "INSERT INTO user_assist_boss_talent_plans (user_id, boss_id, plan_id, talent_point)
             VALUES (?, ?, ?, ?)
             ON CONFLICT(user_id, boss_id, plan_id) DO UPDATE
             SET talent_point = user_assist_boss_talent_plans.talent_point + ?",
        )
        .bind(player_id)
        .bind(boss_id)
        .bind(plan_id)
        .bind(total_points)
        .bind(gained_points)
        .execute(&mut **tx)
        .await?;
    }
    Ok(floor_level)
}
