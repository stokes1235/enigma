//! Permanent tower victories are committed with their floor rewards and result.

use super::{TowerSettlement, settlement::TowerLayer};
use crate::{error::AppError, player::battle::ActiveBattle};
use database::{db::game::battle as battle_db, models::game::tower::TowerType};
use sonettobuf::{LayerNo, TowerBattleFinishPush};
use sqlx::SqlitePool;

pub fn is_permanent_battle(active: &ActiveBattle) -> bool {
    active.tower_type == Some(TowerType::Normal.id()) && active.tower_id.unwrap_or_default() == 0
}

/// Finish a normal permanent-tower fight exactly once. The fight marker,
/// per-episode state, floor advancement and first-clear rewards share a single
/// transaction; a failure leaves the active fight and all progress intact.
pub async fn settle_permanent_victory(
    db: &SqlitePool,
    player_id: i64,
    active: &ActiveBattle,
) -> Result<TowerSettlement, AppError> {
    if !is_permanent_battle(active) || !active.is_victory() {
        return Err(AppError::InvalidRequest);
    }
    let fight_id = active.fight_id.ok_or(AppError::InvalidRequest)?;
    let layer_id = active.layer_id.ok_or(AppError::InvalidRequest)?;
    let layer = TowerLayer {
        tower_type: TowerType::Normal,
        tower_id: 0,
        layer_id,
    };
    let tables = config::configs::get();
    let floor = tables
        .tower_permanent_episode
        .iter()
        .find(|row| row.layer_id == layer_id)
        .ok_or(AppError::InvalidRequest)?;
    let episode_ids = floor
        .episode_ids
        .split('|')
        .map(|value| value.parse::<i32>().map_err(|_| AppError::InvalidRequest))
        .collect::<Result<Vec<_>, _>>()?;
    if episode_ids.is_empty() || !episode_ids.contains(&active.episode_id) {
        return Err(AppError::InvalidRequest);
    }
    let episode = tables
        .episode
        .get(active.episode_id)
        .ok_or(AppError::InvalidRequest)?;
    if episode.chapter_id != active.chapter_id || episode.battle_id != active.battle_id {
        return Err(AppError::InvalidRequest);
    }
    let mut tx = db.begin().await?;
    // This update guards duplicate and stale requests before any grant is made.
    battle_db::finish_fight_instance_in_transaction(&mut tx, player_id, fight_id).await?;
    sqlx::query(
        "INSERT INTO user_towers (user_id, tower_type, tower_id) VALUES (?, 1, 0) \
        ON CONFLICT(user_id, tower_type, tower_id) DO NOTHING",
    )
    .bind(player_id)
    .execute(&mut *tx)
    .await?;
    // For pre-existing saves, treat already passed layers as already rewarded.
    // Initialization is one-time so subsequently clearing floors out of order
    // does not hide the first-clear reward of an earlier floor.
    let initialized = sqlx::query(
        "INSERT INTO user_tower_permanent_reward_init (user_id) VALUES (?) \
        ON CONFLICT(user_id) DO NOTHING",
    )
    .bind(player_id)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        == 1;
    if initialized {
        let old_pass: i32 = sqlx::query_scalar(
            "SELECT pass_layer_id FROM user_towers \
            WHERE user_id = ? AND tower_type = 1 AND tower_id = 0",
        )
        .bind(player_id)
        .fetch_one(&mut *tx)
        .await?;
        for prior in tables
            .tower_permanent_episode
            .iter()
            .filter(|row| row.layer_id <= old_pass)
        {
            sqlx::query(
                "INSERT INTO user_tower_permanent_reward_claims (user_id, layer_id) VALUES (?, ?) \
                ON CONFLICT(user_id, layer_id) DO NOTHING",
            )
            .bind(player_id)
            .bind(prior.layer_id)
            .execute(&mut *tx)
            .await?;
        }
    }
    sqlx::query(
        "INSERT INTO user_tower_layers (user_id, tower_type, tower_id, layer_id) \
        VALUES (?, 1, 0, ?) ON CONFLICT(user_id, tower_type, tower_id, layer_id) DO NOTHING",
    )
    .bind(player_id)
    .bind(layer_id)
    .execute(&mut *tx)
    .await?;
    for episode_id in &episode_ids {
        sqlx::query(
            "INSERT INTO user_tower_episodes \
            (user_id, tower_type, tower_id, layer_id, episode_id) VALUES (?, 1, 0, ?, ?) \
            ON CONFLICT(user_id, tower_type, tower_id, layer_id, episode_id) DO NOTHING",
        )
        .bind(player_id)
        .bind(layer_id)
        .bind(episode_id)
        .execute(&mut *tx)
        .await?;
    }
    let old_status: i32 = sqlx::query_scalar(
        "SELECT status FROM user_tower_episodes \
        WHERE user_id = ? AND tower_type = 1 AND tower_id = 0 AND layer_id = ? AND episode_id = ?",
    )
    .bind(player_id)
    .bind(layer_id)
    .bind(active.episode_id)
    .fetch_one(&mut *tx)
    .await?;
    if !matches!(old_status, 0 | 1) {
        return Err(AppError::InvalidRequest);
    }
    if old_status != 1 {
        layer.save_team(&mut tx, player_id, active).await?;
        let boss_id = active
            .fight_group
            .as_ref()
            .and_then(|group| group.assist_boss_id)
            .unwrap_or(0);
        sqlx::query("UPDATE user_tower_episodes SET status = 1, assist_boss_id = ? \
            WHERE user_id = ? AND tower_type = 1 AND tower_id = 0 AND layer_id = ? AND episode_id = ?")
            .bind(boss_id).bind(player_id).bind(layer_id).bind(active.episode_id)
            .execute(&mut *tx).await?;
    }
    let mut episode_n_os = Vec::with_capacity(episode_ids.len());
    for episode_id in &episode_ids {
        episode_n_os.push(layer.episode_info(&mut tx, player_id, *episode_id).await?);
    }
    let all_completed = episode_n_os.iter().all(|episode| episode.status == Some(1));
    let first_clear = if all_completed {
        sqlx::query(
            "UPDATE user_towers SET pass_layer_id = MAX(pass_layer_id, ?) \
            WHERE user_id = ? AND tower_type = 1 AND tower_id = 0",
        )
        .bind(layer_id)
        .bind(player_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO user_tower_permanent_reward_claims (user_id, layer_id) VALUES (?, ?) \
            ON CONFLICT(user_id, layer_id) DO NOTHING",
        )
        .bind(player_id)
        .bind(layer_id)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            == 1
    } else {
        false
    };
    let history_high_score: i32 = sqlx::query_scalar(
        "SELECT history_high_score FROM user_towers \
        WHERE user_id = ? AND tower_type = 1 AND tower_id = 0",
    )
    .bind(player_id)
    .fetch_one(&mut *tx)
    .await?;
    let (curr_high_score, layer_high_score): (i32, i32) = sqlx::query_as(
        "SELECT curr_high_score, history_high_score FROM user_tower_layers \
         WHERE user_id = ? AND tower_type = 1 AND tower_id = 0 AND layer_id = ?",
    )
    .bind(player_id)
    .bind(layer_id)
    .fetch_one(&mut *tx)
    .await?;
    let finish = TowerBattleFinishPush {
        r#type: Some(TowerType::Normal.id()),
        tower_id: Some(0),
        layer_id: Some(layer_id),
        difficulty: Some(active.difficulty.unwrap_or_default()),
        score: Some(0),
        boss_level: Some(active.assist_boss_level.unwrap_or_default()),
        team_level: Some(active.team_level.unwrap_or_default()),
        layer: Some(LayerNo {
            layer_id: Some(layer_id),
            curr_high_score: Some(curr_high_score),
            history_high_score: Some(layer_high_score),
            episode_n_os,
        }),
        history_high_score: Some(history_high_score),
        params: active.params.clone(),
    };
    let settlement = TowerSettlement::victory(
        &mut tx,
        player_id,
        active,
        finish,
        first_clear.then_some(floor.first_reward.as_str()),
    )
    .await?;
    tx.commit().await?;
    Ok(settlement)
}
