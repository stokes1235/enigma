use super::*;
use tokio::sync::mpsc;

async fn setup() -> (&'static AppState, mpsc::Receiver<CommandPacket>) {
    config::init(&format!(
        "{}/../data/excel2json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let db = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    database::run_migrations(&db).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id,username,created_at,updated_at) VALUES (1,'college-gm',0,0)",
    )
    .execute(&db)
    .await
    .unwrap();
    let state = Box::leak(Box::new(AppState::new(db, config::configs::get())));
    let (tx, rx) = mpsc::channel(32);
    state.register_session(1, tx);
    crate::logic::college::info(state.db, 1).await.unwrap();
    (state, rx)
}

async fn quantity(state: &AppState, id: i32) -> i32 {
    crate::logic::college::info(state.db, 1)
        .await
        .unwrap()
        .scene
        .unwrap()
        .bag
        .unwrap()
        .items
        .iter()
        .filter(|i| i.id == Some(id))
        .map(|i| i.count.unwrap_or_default())
        .sum()
}

#[tokio::test]
async fn college_afterglow_gm_fills_the_college_bag_and_pushes_the_committed_quantity() {
    let (state, mut rx) = setup().await;
    let initial = quantity(state, 4001001).await;
    let response = run_command(state, 1, "material 1 4001001 25")
        .await
        .unwrap();
    assert_eq!(quantity(state, 4001001).await, 25);
    assert_eq!(response.retcode, 0);
    let data = response.data.unwrap();
    assert_eq!(data["scope"], "college");
    assert_eq!(data["grantedAmount"], 25 - initial);
    assert_eq!(data["quantity"], 25);
    assert_eq!(data["limit"], 25);
    assert!(
        items::get_item(state.db, 1, 4001001)
            .await
            .unwrap()
            .is_none()
    );
    let CommandPacket::Push { cmd_id, body, .. } = rx.try_recv().unwrap() else {
        panic!("expected a College push")
    };
    assert_eq!(cmd_id, CmdId::CollegePushsCmd);
    let push = sonettobuf::CollegePushs::decode(body.as_slice()).unwrap();
    assert!(push.pushs.iter().any(|p| {
        p.r#type == Some(1)
            && p.item
                .iter()
                .any(|i| i.id == Some(4001001) && i.count == Some(25))
    }));
    assert!(rx.try_recv().is_err());
    let response = run_command(state, 1, "material 1 4001001 1000")
        .await
        .unwrap();
    assert_eq!(response.data.unwrap()["grantedAmount"], 0);
    assert_eq!(quantity(state, 4001001).await, 25);
    assert!(rx.try_recv().is_err());
}

#[tokio::test]
async fn college_afterglow_gm_alias_persists_offline_and_rejects_nonpositive_amounts() {
    let (state, _) = setup().await;
    state.unregister_session(1);
    let before = quantity(state, 4001001).await;
    run_command(state, 1, "give item 4001001 2").await.unwrap();
    assert_eq!(quantity(state, 4001001).await, before + 2);
    for command in [
        "material 1 4001001 0",
        "material 1 4001001 -2",
        "material 1 4001001 2147483648",
    ] {
        assert!(run_command(state, 1, command).await.is_err());
        assert_eq!(quantity(state, 4001001).await, before + 2);
    }
    let material_before = quantity(state, 4002001).await;
    run_command(state, 1, "give item 4002001 100")
        .await
        .unwrap();
    assert_eq!(quantity(state, 4002001).await, material_before + 100);
    assert!(
        items::get_item(state.db, 1, 4002001)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn college_afterglow_gm_granting_activity_does_not_count_as_spending_activity() {
    let (state, _rx) = setup().await;
    let before = quantity(state, 4001001).await;
    run_command(state, 1, "material 2 4 1000").await.unwrap();
    assert_eq!(quantity(state, 4001001).await, before);
    assert_eq!(
        currencies::get_currency(state.db, 1, 4)
            .await
            .unwrap()
            .unwrap()
            .quantity,
        1000
    );
}
