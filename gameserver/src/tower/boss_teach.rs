use super::TowerSettlement;
use crate::{error::AppError, player::battle::ActiveBattle};
use database::{db::game::battle as battle_db, models::game::tower::TowerType};
use sonettobuf::TowerBattleFinishPush;

pub fn is_boss_teach(active: &ActiveBattle) -> bool {
    active.tower_type == Some(TowerType::Boss.id()) && active.layer_id == Some(0)
}

pub async fn settle_boss_teach(
    db: &sqlx::SqlitePool,
    player_id: i64,
    active: &ActiveBattle,
    tower_id: i32,
    fight_id: i64,
) -> Result<TowerSettlement, AppError> {
    if !is_boss_teach(active)
        || !active.is_victory()
        || active.tower_id != Some(tower_id)
        || active.fight_id != Some(fight_id)
    {
        return Err(AppError::InvalidRequest);
    }
    let tables = config::configs::get();
    let teach_id = active.difficulty.ok_or(AppError::InvalidRequest)?;
    let teach = tables
        .tower_boss_teach
        .iter()
        .find(|row| {
            row.tower_id == tower_id
                && row.teach_id == teach_id
                && row.episode_id == active.episode_id
        })
        .ok_or(AppError::InvalidRequest)?;
    let boss = tables
        .tower_boss
        .iter()
        .find(|row| row.tower_id == tower_id)
        .ok_or(AppError::InvalidRequest)?;
    let episode = tables
        .episode
        .get(active.episode_id)
        .ok_or(AppError::InvalidRequest)?;
    if episode.chapter_id != active.chapter_id || episode.battle_id != active.battle_id {
        return Err(AppError::InvalidRequest);
    }
    let mut tx = db.begin().await?;
    let matches: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM fight_instances WHERE id = ? AND user_id = ? AND episode_id = ? AND battle_id = ? AND active = 1")
        .bind(fight_id).bind(player_id).bind(active.episode_id).bind(active.battle_id).fetch_one(&mut *tx).await?;
    if matches != 1 {
        return Err(AppError::InvalidRequest);
    }
    battle_db::finish_fight_instance_in_transaction(&mut tx, player_id, fight_id).await?;
    sqlx::query("INSERT INTO user_towers (user_id, tower_type, tower_id) VALUES (?, 2, ?) ON CONFLICT(user_id, tower_type, tower_id) DO NOTHING")
        .bind(player_id).bind(tower_id).execute(&mut *tx).await?;
    let first_clear = sqlx::query("INSERT INTO user_tower_pass_teaches (user_id, tower_type, tower_id, teach_id) VALUES (?, 2, ?, ?) ON CONFLICT DO NOTHING")
        .bind(player_id).bind(tower_id).bind(teach_id).execute(&mut *tx).await?.rows_affected() == 1;
    let boss_level: i32 = sqlx::query_scalar("SELECT COALESCE((SELECT level FROM user_assist_bosses WHERE user_id = ? AND boss_id = ?), 0)")
        .bind(player_id).bind(boss.boss_id).fetch_one(&mut *tx).await?;
    let finish = TowerBattleFinishPush {
        r#type: Some(2),
        tower_id: Some(tower_id),
        layer_id: Some(0),
        difficulty: Some(teach_id),
        score: Some(0),
        boss_level: Some(boss_level),
        team_level: Some(active.team_level.unwrap_or_default()),
        layer: None,
        history_high_score: Some(0),
        params: active.params.clone(),
    };
    let settlement = TowerSettlement::victory(
        &mut tx,
        player_id,
        active,
        finish,
        first_clear.then_some(teach.first_bonus.as_str()),
    )
    .await?;
    tx.commit().await?;
    Ok(settlement)
}
