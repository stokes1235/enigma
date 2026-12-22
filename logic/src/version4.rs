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

fn initial_college() -> Result<CollegeScene, AppError> {
    let tables = config::configs::get();
    let constant = |id| {
        tables
            .college_const
            .get(id)
            .map(|r| r.value.as_str())
            .ok_or(AppError::InvalidRequest)
    };
    let characters = constant(12)?
        .split('#')
        .enumerate()
        .map(|(i, id)| {
            Ok(CollegeCharacter {
                uid: Some(i as i32 + 1),
                id: Some(id.parse().map_err(|_| AppError::InvalidRequest)?),
                level: Some(1),
                entries: Vec::new(),
                attribute_container: Some(CollegeAttributeContainer::default()),
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    let items = constant(17)?
        .split('&')
        .enumerate()
        .map(|(i, part)| {
            let (id, count) = part.split_once(':').ok_or(AppError::InvalidRequest)?;
            Ok(CollegeBagItem {
                uid: Some(i as i32 + 1),
                id: Some(id.parse().map_err(|_| AppError::InvalidRequest)?),
                count: Some(count.parse().map_err(|_| AppError::InvalidRequest)?),
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    let first_resource = tables
        .college_building
        .iter()
        .filter(|b| b.building_type == "produceResource")
        .map(|b| b.id)
        .min();
    let buildings = tables
        .college_building
        .iter()
        .filter(|b| {
            Some(b.id) == first_resource
                || matches!(b.building_type.as_str(), "recruitCharacter" | "openReward")
        })
        .map(|b| CollegeBuilding {
            id: Some(b.id),
            level: Some(if b.building_type == "openReward" {
                1
            } else {
                0
            }),
            attribute_container: Some(CollegeAttributeContainer::default()),
            ..Default::default()
        })
        .collect();
    Ok(CollegeScene {
        prop: Some(CollegeSceneProp {
            stage: tables.college_stage.iter().map(|s| s.id).min(),
            round: Some(1),
            client_data: Some(String::new()),
            ..Default::default()
        }),
        building_box: Some(CollegeBuildingBox { buildings }),
        character_box: Some(CollegeCharacterBox { characters }),
        bag: Some(CollegeBag { items }),
        task_box: Some(CollegeTaskBox {
            tasks: tables
                .college_task
                .iter()
                .map(|t| CollegeTask {
                    id: Some(t.id),
                    progress: Some(0),
                    state: Some(1),
                })
                .collect(),
        }),
        world_map: Some(CollegeWorldMap::default()),
        milestone_box: Some(CollegeMilestoneBox::default()),
        event_box: Some(CollegeEventBox::default()),
        player: Some(CollegePlayer {
            status_box: Some(CollegeStatusBox::default()),
            attribute_container: Some(CollegeAttributeContainer::default()),
        }),
    })
}

pub async fn college_scene(db: &SqlitePool, user: i64) -> Result<CollegeSceneInfoReply, AppError> {
    let mut tx = db.begin().await?;
    let mut scene: CollegeScene = state::load(&mut tx, user, 0, state::COLLEGE).await?;
    if scene.prop.is_none() {
        scene = initial_college()?;
        state::save(&mut tx, user, 0, state::COLLEGE, &scene).await?;
    }
    tx.commit().await?;
    Ok(CollegeSceneInfoReply { scene: Some(scene) })
}
