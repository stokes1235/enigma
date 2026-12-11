use super::PreferenceManager;
use crate::error::AppError;
use common::time::ServerTime;
use database::db::game::bgm;
use sonettobuf::{BgmInfo, GetBgmInfoReply, ReadBgmReply, SetFavoriteBgmReply, SetUseBgmReply};
use sqlx::SqlitePool;

impl PreferenceManager {
    pub async fn bgm_info(&self, db: &SqlitePool) -> Result<GetBgmInfoReply, AppError> {
        let items: std::collections::HashSet<i32> = sqlx::query_scalar(
            "SELECT item_id FROM items WHERE user_id = ? AND (quantity > 0 OR total_gain_count > 0)")
            .bind(self.player_id).fetch_all(db).await?.into_iter().collect();
        let cleared: std::collections::HashSet<i32> = sqlx::query_scalar(
            "SELECT DISTINCT episode_id FROM user_dungeons WHERE user_id = ? AND star > 0")
            .bind(self.player_id).fetch_all(db).await?.into_iter().collect();
        let ids: Vec<_> = config::get().bgm_switch.iter().filter(|row| {
            items.contains(&row.item_id) || row.unlock_condition.strip_prefix("EpisodeFinish=")
                .and_then(|s| s.parse::<i32>().ok()).is_some_and(|id| cleared.contains(&id))
        }).map(|row|row.id).collect();
        bgm::unlock_bgms(db,self.player_id,&ids,ServerTime::now_sec_i32()).await?;
        let (bgm_infos, use_bgm_id) = bgm::load_user_bgm(db, self.player_id).await?;
        Ok(GetBgmInfoReply {
            bgm_infos,
            use_bgm_id,
        })
    }

    pub async fn set_use_bgm(
        &self,
        db: &SqlitePool,
        bgm_id: i32,
    ) -> Result<SetUseBgmReply, AppError> {
        bgm::set_active_bgm(db, self.player_id, bgm_id).await?;
        Ok(SetUseBgmReply {
            bgm_id: Some(bgm_id),
        })
    }

    pub async fn read_bgm(&self, db: &SqlitePool, bgm_id: i32) -> Result<ReadBgmReply, AppError> {
        bgm::mark_bgm_read(db, self.player_id, bgm_id).await?;
        Ok(ReadBgmReply {
            bgm_id: Some(bgm_id),
        })
    }

    pub async fn set_favorite_bgm(
        &self,
        db: &SqlitePool,
        bgm_id: i32,
        favorite: bool,
    ) -> Result<SetFavoriteBgmReply, AppError> {
        bgm::set_bgm_favorite(db, self.player_id, bgm_id, favorite).await?;
        Ok(SetFavoriteBgmReply {
            bgm_id: Some(bgm_id),
            favorite: Some(favorite),
        })
    }

    pub async fn unlock_all_bgms(&self, db: &SqlitePool) -> Result<Vec<BgmInfo>, AppError> {
        let bgm_ids = config::configs::get()
            .bgm_switch
            .iter()
            .map(|bgm| bgm.id)
            .collect::<Vec<_>>();

        Ok(bgm::unlock_bgms(db, self.player_id, &bgm_ids, ServerTime::now_sec_i32()).await?)
    }
}

#[cfg(test)]
mod tests;
