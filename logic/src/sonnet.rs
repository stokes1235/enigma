use crate::{activity::version4 as state, error::AppError};
use sonettobuf::{
    SonnetConsumeWordReply, SonnetGetInfoReply, SonnetNo, SonnetUseWordReply, SonnetWordNo,
};
use sqlx::{Sqlite, SqlitePool, Transaction};

async fn load(tx: &mut Transaction<'_, Sqlite>, user: i64) -> Result<SonnetNo, AppError> {
    let mut info: SonnetNo = state::load(tx, user, 0, state::SONNET).await?;
    let finished = sqlx::query_scalar::<_, i32>(
        "SELECT element_id FROM user_dungeon_elements WHERE user_id=? AND is_finished=1",
    )
    .bind(user)
    .fetch_all(&mut **tx)
    .await?;
    for word in config::configs::get()
        .sonnet_words
        .iter()
        .filter(|w| finished.contains(&w.element_id))
    {
        if !info.words.iter().any(|w| w.id == Some(word.id)) {
            info.words.push(SonnetWordNo {
                id: Some(word.id),
                status: Some(1),
            });
        }
    }
    info.words.sort_by_key(|w| w.id);
    Ok(info)
}

pub async fn info(db: &SqlitePool, user: i64) -> Result<SonnetGetInfoReply, AppError> {
    let mut tx = db.begin().await?;
    let info = load(&mut tx, user).await?;
    state::save(&mut tx, user, 0, state::SONNET, &info).await?;
    tx.commit().await?;
    Ok(SonnetGetInfoReply { sonnet: Some(info) })
}

pub async fn use_word(db: &SqlitePool, user: i64, id: i32) -> Result<SonnetUseWordReply, AppError> {
    let mut tx = db.begin().await?;
    let mut info = load(&mut tx, user).await?;
    let word = info
        .words
        .iter_mut()
        .find(|w| w.id == Some(id) && w.status == Some(1))
        .ok_or(AppError::InvalidRequest)?;
    word.status = Some(2);
    state::save(&mut tx, user, 0, state::SONNET, &info).await?;
    tx.commit().await?;
    Ok(SonnetUseWordReply { id: Some(id) })
}

pub async fn consume_words(db: &SqlitePool, user: i64) -> Result<SonnetConsumeWordReply, AppError> {
    let mut tx = db.begin().await?;
    let mut info = load(&mut tx, user).await?;
    if !info.words.iter().any(|w| w.status == Some(2)) {
        return Err(AppError::InvalidRequest);
    }
    for word in &mut info.words {
        if word.status == Some(2) {
            word.status = Some(3)
        }
    }
    state::save(&mut tx, user, 0, state::SONNET, &info).await?;
    tx.commit().await?;
    Ok(SonnetConsumeWordReply { words: info.words })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn version4_sonnet_unlocks_after_its_map_element_and_persists_usage() {
        let db = state::test_pool().await;
        assert!(info(&db, 1).await.unwrap().sonnet.unwrap().words.is_empty());
        assert!(use_word(&db, 1, 1).await.is_err());
        sqlx::query("INSERT INTO user_dungeon_elements (user_id,element_id,is_finished) VALUES (1,3130501,1)").execute(&db).await.unwrap();
        assert_eq!(info(&db, 1).await.unwrap().sonnet.unwrap().words.len(), 3);
        use_word(&db, 1, 1).await.unwrap();
        assert!(use_word(&db, 1, 1).await.is_err());
        assert_eq!(
            consume_words(&db, 1)
                .await
                .unwrap()
                .words
                .iter()
                .find(|w| w.id == Some(1))
                .unwrap()
                .status,
            Some(3)
        );
        assert_eq!(
            info(&db, 1).await.unwrap().sonnet.unwrap().words[0].status,
            Some(3)
        );
    }
}
