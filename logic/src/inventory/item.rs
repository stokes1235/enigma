use super::*;
use rand::prelude::IndexedRandom;

pub(super) async fn use_items(
    db: &SqlitePool,
    player_id: i64,
    entries: Vec<M2qEntry>,
    target_id: Option<u64>,
) -> Result<
    (
        UseItemReply,
        reward::AppliedRewards,
        Vec<u32>,
        Vec<(u32, u32, i32)>,
    ),
    AppError,
> {
    if entries.is_empty() || entries.iter().any(|entry| entry.quantity.unwrap_or(1) <= 0) {
        return Err(AppError::InvalidRequest);
    }
    if entries.iter().any(|entry| {
        entry
            .material_id
            .and_then(|id| config::configs::get().item.get(id as i32))
            .is_some_and(|item| item.sub_type == 401)
    }) {
        return use_unowned_six_star_invitation(db, player_id, entries, target_id).await;
    }
    if let Some(target_uid) = target_id.filter(|target_id| *target_id != 0) {
        if entries.len() != 1 {
            return Err(AppError::InvalidRequest);
        }
        let entry = &entries[0];
        let item_id = entry.material_id.ok_or(AppError::InvalidRequest)?;
        let quantity = entry.quantity.unwrap_or(1);
        let item = config::configs::get()
            .item
            .get(item_id as i32)
            .ok_or(AppError::InvalidRequest)?;
        if ItemSubType::is_destiny(item.sub_type) {
            if quantity != 1 {
                return Err(AppError::InvalidRequest);
            }
            let target = i32::try_from(target_uid).map_err(|_| AppError::InvalidRequest)?;
            let hero_id = use_destiny_level_item(db, player_id, item, target).await?;
            return Ok((
                UseItemReply {
                    entry: entries,
                    target_id,
                },
                reward::AppliedRewards {
                    hero_ids: vec![hero_id],
                    ..Default::default()
                },
                vec![item_id],
                Vec::new(),
            ));
        }
        if item.sub_type == ItemSubType::EquipmentLevelUp as i32 {
            if quantity != 1 {
                return Err(AppError::InvalidRequest);
            }
            let target_uid = i64::try_from(target_uid).map_err(|_| AppError::InvalidRequest)?;
            use_equipment_level_item(db, player_id, item_id, target_uid, &item.effect).await?;
            let changed = reward::AppliedRewards {
                equip_uids: vec![target_uid],
                ..Default::default()
            };
            return Ok((
                UseItemReply {
                    entry: entries,
                    target_id,
                },
                changed,
                vec![item_id],
                Vec::new(),
            ));
        }
    }

    let mut material_changes = Vec::new();
    let mut costs = reward::RewardSet::default();
    let mut rewards = reward::RewardSet::default();

    for entry in &entries {
        let item_id = entry.material_id.ok_or(AppError::InvalidRequest)?;
        let quantity = entry.quantity.unwrap_or(1);
        let item_rewards = item_rewards(item_id as i32, quantity, target_id)?;
        material_changes.extend(item_rewards.material_changes());
        costs.items.push((item_id, quantity));
        rewards.extend(item_rewards);
    }

    let mut tx = db.begin().await?;
    let consumed = reward::consume(&mut tx, player_id, &costs).await?;
    let changed = reward::apply_in_transaction(&mut tx, db, player_id, rewards).await?;
    tx.commit().await?;

    Ok((
        UseItemReply {
            entry: entries,
            target_id,
        },
        changed,
        consumed.item_ids,
        material_changes,
    ))
}

async fn use_unowned_six_star_invitation(
    db: &SqlitePool,
    player_id: i64,
    entries: Vec<M2qEntry>,
    target_id: Option<u64>,
) -> Result<
    (
        UseItemReply,
        reward::AppliedRewards,
        Vec<u32>,
        Vec<(u32, u32, i32)>,
    ),
    AppError,
> {
    if entries.len() != 1 || entries[0].quantity.unwrap_or(1) != 1 {
        return Err(AppError::InvalidRequest);
    }
    let item_id = entries[0].material_id.ok_or(AppError::InvalidRequest)?;
    let tables = config::configs::get();
    let item = tables
        .item
        .get(item_id as i32)
        .ok_or(AppError::InvalidRequest)?;
    let mut allowed: Vec<i32> = item
        .effect
        .split('#')
        .filter_map(|s| s.parse().ok())
        .filter(|id| tables.character.get(*id).is_some_and(|hero| hero.rare == 5))
        .collect();
    allowed.sort_unstable();
    allowed.dedup();
    if allowed.is_empty() {
        return Err(AppError::InvalidRequest);
    }
    let mut tx = db.begin().await?;
    let consumed = reward::consume(
        &mut tx,
        player_id,
        &reward::RewardSet {
            items: vec![(item_id, 1)],
            ..Default::default()
        },
    )
    .await?;
    let owned: Vec<i32> = sqlx::query_scalar("SELECT hero_id FROM heroes WHERE user_id = ?")
        .bind(player_id)
        .fetch_all(&mut *tx)
        .await?;
    let unowned: Vec<i32> = allowed
        .iter()
        .copied()
        .filter(|id| !owned.contains(id))
        .collect();
    let selected = if let Some(target) = target_id.filter(|id| *id > 0) {
        let target = i32::try_from(target).map_err(|_| AppError::InvalidRequest)?;
        // The native view offers an explicit choice only after owning the
        // whole configured pool. A partially collected pool must award NEW.
        if !unowned.is_empty() || !allowed.contains(&target) {
            return Err(AppError::InvalidRequest);
        }
        target
    } else {
        unowned
            .choose(&mut rand::rng())
            .copied()
            .ok_or(AppError::InvalidRequest)?
    };
    let set = reward::RewardSet {
        heroes: vec![(selected, 1)],
        ..Default::default()
    };
    let material_changes = set.material_changes();
    let applied = reward::apply_in_transaction(&mut tx, db, player_id, set).await?;
    tx.commit().await?;
    Ok((
        UseItemReply {
            entry: entries,
            target_id,
        },
        applied,
        consumed.item_ids,
        material_changes,
    ))
}

pub(super) async fn use_insight_item(
    db: &SqlitePool,
    player_id: i64,
    uid: i64,
    hero_id: i32,
) -> Result<(UseInsightItemReply, i32), AppError> {
    let item = items::get_insight_item_by_uid(db, player_id, uid)
        .await?
        .ok_or(AppError::InvalidRequest)?;
    let item_id = item.item_id;

    if item.quantity <= 0 || item.expire_time <= ServerTime::now_sec_i32() {
        return Err(AppError::InvalidRequest);
    }

    let config = config::configs::get()
        .insight_item
        .get(item_id)
        .ok_or(AppError::InvalidRequest)?;
    let target_rank = config.hero_rank + 1;
    let target_level = config
        .effect
        .split('#')
        .nth(1)
        .and_then(|level| level.parse().ok())
        .unwrap_or(1);

    let heroes = UserHeroModel::new(player_id, db.clone());
    let current = heroes.get(hero_id).await?;
    let character = config::configs::get()
        .character
        .get(hero_id)
        .ok_or(AppError::InvalidRequest)?;
    if current.record.rank >= target_rank
        || !config
            .hero_rares
            .split('#')
            .filter_map(|rare| rare.parse::<i32>().ok())
            .any(|rare| rare == character.rare + 1)
    {
        return Err(AppError::InvalidRequest);
    }
    if !heroes
        .apply_insight_item(InsightUpgrade {
            item_uid: uid,
            item_id,
            hero_id,
            current_rank: current.record.rank,
            current_level: current.record.level,
            target_rank,
            target_level,
        })
        .await?
    {
        return Err(AppError::InvalidRequest);
    }

    Ok((
        UseInsightItemReply {
            uid: Some(uid),
            hero_id: Some(hero_id),
        },
        item_id,
    ))
}

pub(super) async fn mark_read_sub_type21(
    db: &SqlitePool,
    player_id: i64,
    item_id: i32,
) -> Result<MarkReadSubType21Reply, AppError> {
    red_dots::hide_red_dot_infos(
        db,
        player_id,
        RedDotId::PlayerChangeBgItemNew.id(),
        vec![item_id],
    )
    .await?;

    Ok(MarkReadSubType21Reply {
        item_id: Some(item_id),
    })
}

pub(super) fn item_rewards(
    item_id: i32,
    quantity: i32,
    target_id: Option<u64>,
) -> Result<reward::RewardSet, AppError> {
    let item = config::configs::get()
        .item
        .get(item_id)
        .ok_or(AppError::InvalidRequest)?;

    if quantity <= 0 || ItemSubType::is_destiny(item.sub_type) {
        return Err(AppError::InvalidRequest);
    }
    let mut rewards =
        if item.sub_type == ItemSubType::EquipmentLevelUp as i32 && target_id == Some(0) {
            reward::parse(&item.effect)
        } else if item.sub_type == ItemSubType::SkinSelect as i32 {
            let skin = target_id
                .and_then(|id| i32::try_from(id).ok())
                .ok_or(AppError::InvalidRequest)?;
            let allowed = item
                .effect
                .split('|')
                .next()
                .unwrap_or_default()
                .split('#')
                .any(|id| id.parse::<i32>().ok() == Some(skin));
            if !allowed || config::configs::get().skin.get(skin).is_none() {
                return Err(AppError::InvalidRequest);
            }
            reward::RewardSet {
                skins: vec![(skin, 1)],
                ..Default::default()
            }
        } else if let Some(target_id) =
            target_id.filter(|id| *id > 0 || matches!(item.sub_type, 48 | 49 | 52 | 53 | 75))
        {
            let target = i32::try_from(target_id).map_err(|_| AppError::InvalidRequest)?;
            target_item_rewards(&item.effect, target).ok_or(AppError::InvalidRequest)?
        } else {
            reward::parse(&item.effect)
        };
    rewards.checked_scale(quantity)?;

    if rewards.is_empty() {
        Err(AppError::InvalidRequest)
    } else {
        Ok(rewards)
    }
}
