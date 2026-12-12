use super::*;
use serde::{Deserialize, Serialize};
use sonettobuf::{FightTaskBox, WeekwalkVer2CupInfo, WeekwalkVer2FightSettlePush};

pub async fn mark_rule_read(db: &SqlitePool, player: i64) -> Result<(), AppError> {
    ensure_at(db, player, ServerTime::now_ms()).await?;
    sqlx::query("UPDATE user_weekwalk_v2_info SET pop_rule=0 WHERE user_id=?")
        .bind(player)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn mark_previous_read(db: &SqlitePool, player: i64) -> Result<(), AppError> {
    sqlx::query("UPDATE user_weekwalk_v2_prev_settle SET show=0 WHERE user_id=?")
        .bind(player)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn reset_layer(
    db: &SqlitePool,
    player: i64,
    layer_id: i32,
    battle_id: i32,
) -> Result<sonettobuf::WeekwalkVer2LayerInfo, AppError> {
    let seed = ensure_at(db, player, ServerTime::now_ms()).await?;
    let layer = seed
        .layers
        .iter()
        .find(|l| l.layer_id == layer_id)
        .ok_or(AppError::InvalidRequest)?;
    let index = layer
        .battles
        .iter()
        .position(|b| b.battle_id == battle_id)
        .ok_or(AppError::InvalidRequest)?;
    let mut tx = db.begin().await?;
    sqlx::query("UPDATE users SET updated_at=updated_at WHERE id=?")
        .bind(player)
        .execute(&mut *tx)
        .await?;
    let busy: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM fight_instances WHERE user_id=? AND active=1)",
    )
    .bind(player)
    .fetch_one(&mut *tx)
    .await?;
    if busy {
        return Err(AppError::InvalidRequest);
    }
    let unlocked: bool = sqlx::query_scalar(
        "SELECT unlock FROM user_weekwalk_v2_layers WHERE user_id=? AND layer_id=?",
    )
    .bind(player)
    .bind(layer_id)
    .fetch_one(&mut *tx)
    .await?;
    if !unlocked {
        return Err(AppError::InvalidRequest);
    }
    for (n, battle) in layer.battles.iter().enumerate().skip(index) {
        sqlx::query("UPDATE user_weekwalk_v2_battles SET status=0 WHERE user_id=? AND layer_id=? AND battle_id=?")
            .bind(player).bind(layer_id).bind(battle.battle_id).execute(&mut *tx).await?;
        for table in [
            "user_weekwalk_v2_battle_heroes",
            "user_weekwalk_v2_battle_skills",
        ] {
            sqlx::query(&format!(
                "DELETE FROM {table} WHERE user_id=? AND layer_id=? AND battle_id=?"
            ))
            .bind(player)
            .bind(layer_id)
            .bind(battle.battle_id)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query("UPDATE user_weekwalk_v2_elements SET finish=0,visible=? WHERE user_id=? AND layer_id=? AND element_id=?")
            .bind(n==index).bind(player).bind(layer_id).bind(battle.element_id).execute(&mut *tx).await?;
    }
    sqlx::query("UPDATE user_weekwalk_v2_layers SET all_pass=0,finished=0,show_finished=0 WHERE user_id=? AND layer_id=?")
        .bind(player).bind(layer_id).execute(&mut *tx).await?;
    tx.commit().await?;
    weekwalk_v2::get_weekwalk_v2_info(db, player)
        .await?
        .layer_infos
        .into_iter()
        .find(|l| l.id == Some(layer_id))
        .ok_or(AppError::InvalidRequest)
}

pub async fn settle_info(
    db: &SqlitePool,
    player: i64,
) -> Result<sonettobuf::WeekwalkVer2SettleInfo, AppError> {
    let info = weekwalk_v2::get_weekwalk_v2_info(db, player).await?;
    let layers = info
        .layer_infos
        .into_iter()
        .map(|l| sonettobuf::WeekwalkVer2SettleLayerInfo {
            layer_id: l.id,
            battle_infos: l
                .battle_infos
                .into_iter()
                .map(|b| sonettobuf::WeekwalkVer2SettleBattleInfo {
                    battle_id: b.battle_id,
                    cup_infos: b.cup_infos,
                })
                .collect(),
        })
        .collect();
    let rows: Vec<(i32, i64, i64, i64, i64, i64, i32)> = sqlx::query_as(
        "SELECT hero_id,all_harm,single_high_harm,all_hurt,all_heal,all_healed,battle_num
         FROM user_weekwalk_v2_statistics WHERE user_id=? ORDER BY hero_id",
    )
    .bind(player)
    .fetch_all(db)
    .await?;
    let summaries = rows
        .into_iter()
        .map(
            |(id, harm, peak, hurt, heal, healed, count)| sonettobuf::WeekwalkVer2SettleHeroInfo {
                hero_id: Some(id),
                all_harm: Some(harm),
                single_high_harm: Some(peak),
                all_hurt: Some(hurt),
                all_heal: Some(heal),
                all_healed: Some(healed),
                battle_num: Some(count),
            },
        )
        .collect::<Vec<_>>();
    let empty = sonettobuf::WeekwalkVer2SettleHeroInfo {
        hero_id: Some(0),
        all_harm: Some(0),
        single_high_harm: Some(0),
        all_hurt: Some(0),
        all_heal: Some(0),
        all_healed: Some(0),
        battle_num: Some(0),
    };
    Ok(sonettobuf::WeekwalkVer2SettleInfo {
        layer_infos: layers,
        harm_hero: Some(
            summaries
                .iter()
                .max_by_key(|s| s.all_harm)
                .copied()
                .unwrap_or(empty),
        ),
        heal_hero: Some(
            summaries
                .iter()
                .max_by_key(|s| s.all_heal)
                .copied()
                .unwrap_or(empty),
        ),
        hurt_hero: Some(
            summaries
                .iter()
                .max_by_key(|s| s.all_hurt)
                .copied()
                .unwrap_or(empty),
        ),
    })
}

pub const EPISODE_ID: i32 = 2600101;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattleContext {
    pub time_id: i32,
    pub layer_id: i32,
    pub element_id: i32,
    pub battle_id: i32,
    pub choose_skill_ids: Vec<i32>,
    pub hero_ids: Vec<i32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Params {
    layer_id: i32,
    element_id: i32,
    #[serde(default)]
    choose_skill_ids: Vec<i32>,
}

pub async fn select_battle(
    db: &SqlitePool,
    player: i64,
    raw: Option<&str>,
) -> Result<BattleContext, AppError> {
    let p: Params = serde_json::from_str(raw.ok_or(AppError::InvalidRequest)?)?;
    let seed = ensure_at(db, player, ServerTime::now_ms()).await?;
    let info = weekwalk_v2::get_weekwalk_v2_info(db, player).await?;
    let layer = info
        .layer_infos
        .iter()
        .find(|l| l.id == Some(p.layer_id) && l.unlock == Some(true))
        .ok_or(AppError::InvalidRequest)?;
    if !layer.element_infos.iter().any(|e| {
        e.element_id == Some(p.element_id) && e.visible == Some(true) && e.finish != Some(true)
    }) {
        return Err(AppError::InvalidRequest);
    }
    let fight = layer
        .battle_infos
        .iter()
        .find(|b| b.element_id == Some(p.element_id) && b.status == Some(0))
        .ok_or(AppError::InvalidRequest)?;
    let battle_id = fight.battle_id.ok_or(AppError::InvalidRequest)?;
    validate_skills(seed.time_id, p.layer_id, &p.choose_skill_ids)?;
    Ok(BattleContext {
        time_id: seed.time_id,
        layer_id: p.layer_id,
        element_id: p.element_id,
        battle_id,
        choose_skill_ids: p.choose_skill_ids,
        hero_ids: vec![],
    })
}

fn validate_skills(time_id: i32, layer_id: i32, ids: &[i32]) -> Result<(), AppError> {
    if ids.len() > 1 {
        return Err(AppError::InvalidRequest);
    }
    let game = config::get();
    let layer = game
        .weekwalk_ver2
        .get(layer_id)
        .ok_or(AppError::InvalidRequest)?;
    let time = game
        .weekwalk_ver2_time
        .iter()
        .find(|t| t.time_id == time_id && t.issue_id == layer.issue_id)
        .ok_or(AppError::InvalidRequest)?;
    let allowed = time
        .optional_skills
        .split('#')
        .take(layer.choose_skill_num as usize)
        .filter_map(|s| s.parse::<i32>().ok())
        .collect::<Vec<_>>();
    if ids
        .iter()
        .any(|id| !allowed.contains(id) || game.weekwalk_ver2_skill.get(*id).is_none())
    {
        return Err(AppError::InvalidRequest);
    }
    Ok(())
}

pub async fn set_heroes(
    db: &SqlitePool,
    player: i64,
    ctx: &mut BattleContext,
    heroes: Vec<i32>,
) -> Result<(), AppError> {
    let used: Vec<i32> = sqlx::query_scalar(
        "SELECT h.hero_id FROM user_weekwalk_v2_battle_heroes h
         JOIN user_weekwalk_v2_battles b ON b.user_id=h.user_id AND b.layer_id=h.layer_id AND b.battle_id=h.battle_id
         WHERE h.user_id=? AND h.layer_id=? AND b.status=1",
    ).bind(player).bind(ctx.layer_id).fetch_all(db).await?;
    if heroes.is_empty() || heroes.iter().any(|id| used.contains(id)) {
        return Err(AppError::InvalidRequest);
    }
    ctx.hero_ids = heroes;
    Ok(())
}

/// The fight builder also runs on reconnect; derive rules from the saved layer,
/// not from wall-clock time or whichever period is currently displayed.
pub fn configure_fight(
    built: &mut battle::dungeon::BuiltFight,
    raw: Option<&str>,
    battle_id: i32,
) -> anyhow::Result<()> {
    let p: Params = serde_json::from_str(
        raw.ok_or_else(|| anyhow::anyhow!("missing waking-dream parameters"))?,
    )?;
    let game = config::get();
    let layer = game
        .weekwalk_ver2
        .get(p.layer_id)
        .ok_or_else(|| anyhow::anyhow!("missing waking-dream layer"))?;
    let time = game
        .weekwalk_ver2_time
        .iter()
        .filter(|t| t.issue_id == layer.issue_id)
        .max_by_key(|t| t.time_id)
        .ok_or_else(|| anyhow::anyhow!("missing waking-dream period"))?;
    validate_skills(time.time_id, p.layer_id, &p.choose_skill_ids)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let front = layer.fight_id_front == battle_id;
    anyhow::ensure!(
        front || layer.fight_id_rear == battle_id,
        "waking-dream encounter mismatch"
    );
    let mut rules = vec![];
    for text in std::iter::once(if front {
        time.rule_front.as_str()
    } else {
        time.rule_rear.as_str()
    })
    .chain(
        p.choose_skill_ids
            .iter()
            .filter_map(|id| game.weekwalk_ver2_skill.get(*id))
            .map(|s| s.rules.as_str()),
    ) {
        for part in text.split('|').filter(|s| !s.is_empty()) {
            let (side, id) = part
                .split_once('#')
                .ok_or_else(|| anyhow::anyhow!("invalid waking-dream rule"))?;
            anyhow::ensure!(side == "1", "unsupported waking-dream rule side {side}");
            let id = id.parse()?;
            let row = game.rule.get(id).ok_or_else(|| anyhow::anyhow!("missing waking-dream rule {id}"))?;
            // Period rows can be display-only level descriptions. The encounter's
            // hiddenRule carries their actual combat skills.
            if row.r#type == 2 && row.effect.is_empty() {
                continue;
            }
            rules.push(id);
        }
    }
    built.apply_attacker_rules(game, &rules)?;
    let mut ids = Vec::new();
    for cup in game
        .weekwalk_ver2_cup
        .iter()
        .filter(|c| c.layer_id == layer.id && c.fight_type == if front { 1 } else { 2 })
    {
        for pair in cup.cup_task.split('|') {
            let (_, id) = pair
                .split_once('#')
                .ok_or_else(|| anyhow::anyhow!("invalid cup objective"))?;
            let id = id.parse::<i32>()?;
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    built.fight.fight_task_box = Some(battle::dungeon::configured_fight_tasks(
        battle::catalog::BattleCatalog::new(game),
        &ids,
    )?);
    Ok(())
}

pub fn earned_cups(ctx: &BattleContext, tasks: Option<&FightTaskBox>) -> Vec<WeekwalkVer2CupInfo> {
    let game = config::get();
    let Some(layer) = game.weekwalk_ver2.get(ctx.layer_id) else {
        return vec![];
    };
    let side = if layer.fight_id_front == ctx.battle_id {
        1
    } else {
        2
    };
    let finished = tasks
        .into_iter()
        .flat_map(|b| &b.tasks)
        .filter(|t| t.status == Some(3))
        .filter_map(|t| t.task_id)
        .collect::<std::collections::HashSet<_>>();
    game.weekwalk_ver2_cup
        .iter()
        .filter(|c| c.layer_id == ctx.layer_id && c.fight_type == side)
        .map(|cup| {
            let result = cup
                .cup_task
                .split('|')
                .filter_map(|s| {
                    let (tier, id) = s.split_once('#')?;
                    finished
                        .contains(&id.parse::<i32>().ok()?)
                        .then_some(tier.parse::<i32>().ok()?)
                })
                .max()
                .unwrap_or(0);
            WeekwalkVer2CupInfo {
                id: Some(cup.id),
                result: Some(result),
            }
        })
        .collect()
}

pub async fn complete_battle(
    db: &SqlitePool,
    player: i64,
    ctx: &BattleContext,
    fight_id: i64,
    won: bool,
    cups: &[WeekwalkVer2CupInfo],
    statistics: &[sonettobuf::WeekwalkVer2SettleHeroInfo],
) -> Result<WeekwalkVer2FightSettlePush, AppError> {
    let mut tx = db.begin().await?;
    let active: bool=sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM fight_instances WHERE user_id=? AND id=? AND battle_id=? AND active=1)"
    ).bind(player).bind(fight_id).bind(ctx.battle_id).fetch_one(&mut *tx).await?;
    if !active {
        return Err(AppError::InvalidRequest);
    }
    let current: Option<i32> =
        sqlx::query_scalar("SELECT time_id FROM user_weekwalk_v2_info WHERE user_id=?")
            .bind(player)
            .fetch_optional(&mut *tx)
            .await?;
    if current != Some(ctx.time_id) {
        return Err(AppError::InvalidRequest);
    }
    for cup in cups {
        sqlx::query("INSERT INTO user_weekwalk_v2_cups(user_id,layer_id,battle_id,cup_id,result)
            VALUES(?,?,?,?,?) ON CONFLICT(user_id,layer_id,battle_id,cup_id) DO UPDATE SET result=MAX(result,excluded.result)")
            .bind(player).bind(ctx.layer_id).bind(ctx.battle_id).bind(cup.id.unwrap_or_default())
            .bind(cup.result.unwrap_or_default()).execute(&mut *tx).await?;
    }
    if won {
        sqlx::query("UPDATE user_weekwalk_v2_battles SET status=1 WHERE user_id=? AND layer_id=? AND battle_id=?")
            .bind(player).bind(ctx.layer_id).bind(ctx.battle_id).execute(&mut *tx).await?;
        sqlx::query("UPDATE user_weekwalk_v2_elements SET finish=1 WHERE user_id=? AND layer_id=? AND element_id=?")
            .bind(player).bind(ctx.layer_id).bind(ctx.element_id).execute(&mut *tx).await?;
        for hero in &ctx.hero_ids {
            sqlx::query("INSERT OR IGNORE INTO user_weekwalk_v2_battle_heroes(user_id,layer_id,battle_id,hero_id) VALUES(?,?,?,?)")
                .bind(player).bind(ctx.layer_id).bind(ctx.battle_id).bind(hero).execute(&mut *tx).await?;
        }
        for skill in &ctx.choose_skill_ids {
            sqlx::query("INSERT OR IGNORE INTO user_weekwalk_v2_battle_skills(user_id,layer_id,battle_id,skill_id) VALUES(?,?,?,?)")
                .bind(player).bind(ctx.layer_id).bind(ctx.battle_id).bind(skill).execute(&mut *tx).await?;
        }
        sqlx::query(
            "UPDATE user_weekwalk_v2_elements SET visible=1 WHERE user_id=? AND layer_id=?",
        )
        .bind(player)
        .bind(ctx.layer_id)
        .execute(&mut *tx)
        .await?;
        let completed: bool=sqlx::query_scalar("SELECT NOT EXISTS(SELECT 1 FROM user_weekwalk_v2_battles WHERE user_id=? AND layer_id=? AND status<>1)")
            .bind(player).bind(ctx.layer_id).fetch_one(&mut *tx).await?;
        if completed {
            sqlx::query("UPDATE user_weekwalk_v2_layers SET all_pass=1,finished=1 WHERE user_id=? AND layer_id=?")
                .bind(player).bind(ctx.layer_id).execute(&mut *tx).await?;
            if let Some(next) = config::get()
                .weekwalk_ver2
                .iter()
                .find(|l| l.pre_id == ctx.layer_id)
            {
                sqlx::query(
                    "UPDATE user_weekwalk_v2_layers SET unlock=1 WHERE user_id=? AND layer_id=?",
                )
                .bind(player)
                .bind(next.id)
                .execute(&mut *tx)
                .await?;
            }
        }
    }
    for s in statistics {
        let Some(hero) = s.hero_id.filter(|id| ctx.hero_ids.contains(id)) else {
            continue;
        };
        sqlx::query("INSERT INTO user_weekwalk_v2_statistics
            (user_id,hero_id,all_harm,single_high_harm,all_hurt,all_heal,all_healed,battle_num)
            VALUES(?,?,?,?,?,?,?,1) ON CONFLICT(user_id,hero_id) DO UPDATE SET
            all_harm=all_harm+excluded.all_harm,single_high_harm=MAX(single_high_harm,excluded.single_high_harm),
            all_hurt=all_hurt+excluded.all_hurt,all_heal=all_heal+excluded.all_heal,
            all_healed=all_healed+excluded.all_healed,battle_num=battle_num+1")
            .bind(player).bind(hero).bind(s.all_harm.unwrap_or_default()).bind(s.single_high_harm.unwrap_or_default())
            .bind(s.all_hurt.unwrap_or_default()).bind(s.all_heal.unwrap_or_default()).bind(s.all_healed.unwrap_or_default())
            .execute(&mut *tx).await?;
    }
    database::db::game::battle::finish_fight_instance_in_transaction(&mut tx, player, fight_id)
        .await?;
    tx.commit().await?;
    Ok(WeekwalkVer2FightSettlePush {
        layer_id: Some(ctx.layer_id),
        battle_id: Some(ctx.battle_id),
        result: Some(if won { 1 } else { 0 }),
        cup_infos: cups.to_vec(),
    })
}
