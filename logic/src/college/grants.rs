use super::*;

pub struct ItemGrant {
    pub item_id: i32,
    pub requested: i32,
    pub added: i32,
    pub quantity: i32,
    pub limit: i32,
    pub pushes: CollegePushs,
}

/// College items belong to CollegeBag, not the normal inventory. Admin grants
/// preserve item UIDs, respect configured caps and do not advance gameplay.
pub async fn grant_item(
    db: &SqlitePool,
    user: i64,
    id: i32,
    amount: i32,
) -> Result<ItemGrant, AppError> {
    if amount <= 0 {
        return Err(AppError::InvalidRequest);
    }
    let config = config::configs::get()
        .college_item
        .get(id)
        .ok_or(AppError::InvalidRequest)?;
    let mut tx = db.begin().await?;
    let mut save: Save = storage::load(&mut tx, user, 0, storage::COLLEGE).await?;
    state::prepare(&mut save)?;
    let before = save.scene.clone();
    let old = economy::count(&save.scene, id);
    economy::add(&mut save, id, amount)?;
    let quantity = economy::count(&save.scene, id);
    let pushes = state::diff(&before, &save.scene);
    storage::save(&mut tx, user, 0, storage::COLLEGE, &save).await?;
    tx.commit().await?;
    Ok(ItemGrant {
        item_id: id,
        requested: amount,
        added: quantity - old,
        quantity,
        limit: config.max,
        pushes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn college_grants_preserve_progress_and_item_identity_and_reject_invalid_input() {
        let db = storage::test_pool().await;
        let before = info(&db, 1).await.unwrap().scene.unwrap();
        let old = before
            .bag
            .as_ref()
            .unwrap()
            .items
            .iter()
            .find(|i| i.id == Some(4001001))
            .unwrap();
        let result = grant_item(&db, 1, 4001001, 25).await.unwrap();
        assert_eq!(result.quantity, 25);
        assert_eq!(result.limit, 25);
        assert_eq!(result.added, 25 - old.count.unwrap());
        let mut expected = before;
        expected
            .bag
            .as_mut()
            .unwrap()
            .items
            .iter_mut()
            .find(|i| i.id == Some(4001001))
            .unwrap()
            .count = Some(25);
        assert_eq!(info(&db, 1).await.unwrap().scene.unwrap(), expected);
        let full = grant_item(&db, 1, 4001001, i32::MAX).await.unwrap();
        assert_eq!(full.added, 0);
        assert!(full.pushes.pushs.is_empty());
        for (id, amount) in [(4001001, 0), (4001001, -1), (1, 20)] {
            assert!(grant_item(&db, 1, id, amount).await.is_err());
            assert_eq!(info(&db, 1).await.unwrap().scene.unwrap(), expected);
        }
    }

    #[tokio::test]
    async fn concurrent_college_grants_never_exceed_the_afterglow_cap() {
        let db = storage::test_pool().await;
        let before = info(&db, 1).await.unwrap().scene.unwrap();
        let original = economy::count(&before, 4001001);
        let (a, b, c) = tokio::join!(
            grant_item(&db, 1, 4001001, 12),
            grant_item(&db, 1, 4001001, 12),
            grant_item(&db, 1, 4001001, 12)
        );
        assert_eq!(
            a.unwrap().added + b.unwrap().added + c.unwrap().added,
            25 - original
        );
        assert_eq!(
            economy::count(&info(&db, 1).await.unwrap().scene.unwrap(), 4001001),
            25
        );
    }
}
