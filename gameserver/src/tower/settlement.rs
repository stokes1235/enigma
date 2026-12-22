use crate::{error::AppError, player::battle::ActiveBattle};
use database::models::game::tower::TowerType;
use logic::reward::{self, AppliedRewards, RewardManager, RewardSet};
use sonettobuf::{EndDungeonPush, EpisodeNo, HeroNo, MaterialData, TowerBattleFinishPush};
use sqlx::{Sqlite, Transaction};

pub struct TowerSettlement {
    pub finish: TowerBattleFinishPush,
    pub end_dungeon: EndDungeonPush,
    pub rewards: AppliedRewards,
}

impl TowerSettlement {
    pub(super) async fn victory(
        tx: &mut Transaction<'_, Sqlite>,
        player_id: i64,
        active: &ActiveBattle,
        finish: TowerBattleFinishPush,
        first_reward: Option<&str>,
    ) -> Result<Self, AppError> {
        let configured = first_reward.map(reward::parse_strict).transpose()?;
        let end_dungeon = dungeon_result(active, active.star()?, configured.as_ref());
        let rewards = RewardManager::new(player_id)
            .apply_dungeon_in_transaction(tx, configured.unwrap_or_default())
            .await?;
        Ok(Self {
            finish,
            end_dungeon,
            rewards,
        })
    }
}

pub fn failed_boss_result(active: &ActiveBattle) -> EndDungeonPush {
    dungeon_result(active, 0, None)
}

fn dungeon_result(
    active: &ActiveBattle,
    star: i32,
    first_reward: Option<&RewardSet>,
) -> EndDungeonPush {
    let materials = first_reward
        .map(RewardSet::material_changes)
        .unwrap_or_default()
        .into_iter()
        .map(|(kind, id, count)| MaterialData {
            materil_type: Some(kind),
            materil_id: Some(id),
            quantity: Some(count),
        })
        .collect();
    // The permanent tower result view draws its reward row from normalBonus.
    let (normal_bonus, first_bonus) = if super::is_permanent_battle(active) {
        (materials, Vec::new())
    } else {
        (Vec::new(), materials)
    };
    EndDungeonPush {
        chapter_id: Some(active.chapter_id),
        episode_id: Some(active.episode_id),
        player_exp: Some(0),
        normal_bonus,
        first_bonus,
        star: Some(star),
        first_pass: Some(first_reward.is_some()),
        update_dungeon_record: Some(false),
        can_update_dungeon_record: Some(false),
        old_record_round: Some(0),
        new_record_round: Some(0),
        extra_str: Some(String::new()),
        assist_user_id: Some(0),
        assist_nickname: Some(String::new()),
        total_round: Some(active.current_round()),
        ..Default::default()
    }
}

#[derive(Clone, Copy)]
pub(super) struct TowerLayer {
    pub tower_type: TowerType,
    pub tower_id: i32,
    pub layer_id: i32,
}

impl TowerLayer {
    pub(super) async fn save_team(
        self,
        tx: &mut Transaction<'_, Sqlite>,
        player: i64,
        active: &ActiveBattle,
    ) -> Result<(), AppError> {
        for table in [
            "user_tower_episode_hero_equips",
            "user_tower_episode_heroes",
        ] {
            sqlx::query(&format!(
                "DELETE FROM {table} WHERE user_id = ? AND tower_type = ? \
                AND tower_id = ? AND layer_id = ? AND episode_id = ?"
            ))
            .bind(player)
            .bind(self.tower_type.id())
            .bind(self.tower_id)
            .bind(self.layer_id)
            .bind(active.episode_id)
            .execute(&mut **tx)
            .await?;
        }
        let Some(group) = &active.fight_group else {
            return Ok(());
        };
        for uid in group
            .hero_list
            .iter()
            .chain(&group.sub_hero_list)
            .copied()
            .filter(|uid| *uid != 0)
        {
            let runtime_model = active
                .runtime
                .entity_info(uid)
                .and_then(|entity| entity.model_id)
                .filter(|id| *id > 0);
            let model_id = if let Some(model_id) = runtime_model {
                model_id
            } else {
                sqlx::query_scalar::<_, i32>(
                    "SELECT hero_id FROM heroes WHERE uid = ? AND user_id = ?",
                )
                .bind(uid)
                .bind(player)
                .fetch_optional(&mut **tx)
                .await?
                .ok_or(AppError::InvalidRequest)?
            };
            let equips = group
                .equips
                .iter()
                .find(|equip| equip.hero_uid == Some(uid))
                .map(|equip| equip.equip_uid.as_slice())
                .unwrap_or(&[]);
            self.insert_hero(tx, player, active.episode_id, model_id, 0, equips)
                .await?;
        }
        for trial in &group.trial_hero_list {
            let trial_id = trial
                .trial_id
                .filter(|id| *id > 0)
                .ok_or(AppError::InvalidRequest)?;
            let hero_id = config::configs::get()
                .hero_trial
                .get(trial_id)
                .ok_or(AppError::InvalidRequest)?
                .hero_id;
            self.insert_hero(
                tx,
                player,
                active.episode_id,
                hero_id,
                trial_id,
                &trial.equip_uid,
            )
            .await?;
        }
        Ok(())
    }

    async fn insert_hero(
        self,
        tx: &mut Transaction<'_, Sqlite>,
        player: i64,
        episode: i32,
        hero_id: i32,
        trial_id: i32,
        equips: &[i64],
    ) -> Result<(), AppError> {
        sqlx::query(
            "INSERT INTO user_tower_episode_heroes
                (user_id, tower_type, tower_id, layer_id, episode_id, hero_id, trial_id)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(player)
        .bind(self.tower_type.id())
        .bind(self.tower_id)
        .bind(self.layer_id)
        .bind(episode)
        .bind(hero_id)
        .bind(trial_id)
        .execute(&mut **tx)
        .await?;
        for uid in equips.iter().copied().filter(|uid| *uid > 0) {
            sqlx::query(
                "INSERT OR IGNORE INTO user_tower_episode_hero_equips
                    (user_id, tower_type, tower_id, layer_id, episode_id, hero_id, equip_uid)
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(player)
            .bind(self.tower_type.id())
            .bind(self.tower_id)
            .bind(self.layer_id)
            .bind(episode)
            .bind(hero_id)
            .bind(uid)
            .execute(&mut **tx)
            .await?;
        }
        Ok(())
    }

    pub(super) async fn episode_info(
        self,
        tx: &mut Transaction<'_, Sqlite>,
        player: i64,
        episode: i32,
    ) -> Result<EpisodeNo, AppError> {
        let (status, boss): (i32, i32) = sqlx::query_as(
            "SELECT status, assist_boss_id FROM user_tower_episodes \
            WHERE user_id = ? AND tower_type = ? AND tower_id = ? AND layer_id = ? AND episode_id = ?",
        )
        .bind(player)
        .bind(self.tower_type.id())
        .bind(self.tower_id)
        .bind(self.layer_id)
        .bind(episode)
        .fetch_one(&mut **tx)
        .await?;
        let rows: Vec<(i32, i32)> = sqlx::query_as(
            "SELECT hero_id, trial_id FROM user_tower_episode_heroes
             WHERE user_id = ? AND tower_type = ? AND tower_id = ? AND layer_id = ? AND episode_id = ?
             ORDER BY id",
        )
        .bind(player)
        .bind(self.tower_type.id())
        .bind(self.tower_id)
        .bind(self.layer_id)
        .bind(episode)
        .fetch_all(&mut **tx)
        .await?;
        let mut heros = Vec::with_capacity(rows.len());
        for (hero_id, trial_id) in rows {
            let equip_uid = sqlx::query_scalar(
                "SELECT equip_uid FROM user_tower_episode_hero_equips
                 WHERE user_id = ? AND tower_type = ? AND tower_id = ? AND layer_id = ?
                   AND episode_id = ? AND hero_id = ?
                 ORDER BY equip_uid",
            )
            .bind(player)
            .bind(self.tower_type.id())
            .bind(self.tower_id)
            .bind(self.layer_id)
            .bind(episode)
            .bind(hero_id)
            .fetch_all(&mut **tx)
            .await?;
            heros.push(HeroNo {
                hero_id: Some(hero_id),
                trial_id: Some(trial_id),
                equip_uid,
                skin_id: None,
            });
        }
        Ok(EpisodeNo {
            episode_id: Some(episode),
            status: Some(status),
            heros,
            assist_boss_id: Some(boss),
        })
    }
}
