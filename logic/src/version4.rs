use crate::{activity::version4 as state, error::AppError};
use sonettobuf::*;
use sqlx::SqlitePool;

pub async fn badges(db: &SqlitePool, user: i64) -> Result<RoleBadgeGetInfoReply, AppError> {
    let mut tx = db.begin().await?;
    let info: RoleBadgeInfo = state::load(&mut tx, user, 0, state::BADGES).await?;
    tx.commit().await?;
    Ok(RoleBadgeGetInfoReply { info: Some(info) })
}

pub async fn wear_badge(
    db: &SqlitePool,
    user: i64,
    msg: RoleBadgeWearRequest,
) -> Result<RoleBadgeWearReply, AppError> {
    let uid = msg.hero_uid.ok_or(AppError::InvalidRequest)?;
    let wear = msg.wear.ok_or(AppError::InvalidRequest)?;
    if !matches!(wear.position, Some(1..=3)) {
        return Err(AppError::InvalidRequest);
    }
    let mut tx = db.begin().await?;
    let owned: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM heroes WHERE user_id=? AND uid=?)")
            .bind(user)
            .bind(uid)
            .fetch_one(&mut *tx)
            .await?;
    if !owned {
        return Err(AppError::InvalidRequest);
    }
    let mut info: RoleBadgeInfo = state::load(&mut tx, user, 0, state::BADGES).await?;
    if info.records.iter().all(|r| r.hero_uid != Some(uid)) {
        info.records.push(RoleBadgeRecord {
            hero_uid: Some(uid),
            ..Default::default()
        });
    }
    let record = info
        .records
        .iter_mut()
        .find(|r| r.hero_uid == Some(uid))
        .ok_or(AppError::InvalidRequest)?;
    let badge = wear.badge_id.ok_or(AppError::InvalidRequest)?;
    if badge != 0
        && !record
            .badges
            .iter()
            .any(|b| b.id == Some(badge) && b.status == Some(1))
    {
        return Err(AppError::InvalidRequest);
    }
    record.wears.retain(|w| w.position != wear.position);
    if badge != 0 {
        record.wears.push(wear)
    }
    record.wears.sort_by_key(|w| w.position);
    let reply = RoleBadgeWearReply {
        hero_uid: Some(uid),
        wears: record.wears.clone(),
    };
    state::save(&mut tx, user, 0, state::BADGES, &info).await?;
    tx.commit().await?;
    Ok(reply)
}

pub async fn college_scene(db: &SqlitePool, user: i64) -> Result<CollegeSceneInfoReply, AppError> {
    crate::college::info(db, user).await
}
