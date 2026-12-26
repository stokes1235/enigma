use super::*;
use crate::{
    net::{app::AppState, outbound::CommandPacket},
    player::{Player, PlayerState},
};
use tokio::sync::mpsc;

#[tokio::test]
async fn college_router_pushes_a_committed_build_before_acknowledging_the_button() {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/excel2json");
    config::init(data.to_str().unwrap()).unwrap();
    let db = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    database::run_migrations(&db).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id,username,created_at,updated_at) VALUES (1,'college-test',0,0)",
    )
    .execute(&db)
    .await
    .unwrap();
    let state = Box::leak(Box::new(AppState::new(db, config::configs::get())));
    let (outbound, mut packets) = mpsc::channel(64);
    let mut ctx = ConnectionContext::new(outbound, state);
    ctx.player = Some(Player::new(1, PlayerState::new(1, 0)));
    let initial = logic::college::info(ctx.state.db, 1).await.unwrap();
    let request = ClientPacket {
        sequence: 0,
        cmd_id: CmdId::CollegeBuildingUpgradeCmd as i16,
        up_tag: 41,
        data: CollegeBuildingUpgradeRequest { id: Some(4010001) }.encode_to_vec(),
    };
    crate::net::router::dispatch_packet(&mut ctx, request)
        .await
        .unwrap();
    let mut pushes = None;
    let mut replied = false;
    while let Ok(packet) = packets.try_recv() {
        match packet {
            CommandPacket::Push {
                cmd_id: CmdId::CollegePushsCmd,
                body,
                ..
            } => {
                assert!(!replied);
                pushes = Some(CollegePushs::decode(&*body).unwrap());
            }
            CommandPacket::Reply {
                cmd_id: CmdId::CollegeBuildingUpgradeCmd,
                result_code,
                up_tag,
                body,
                ..
            } => {
                assert!(pushes.is_some());
                assert_eq!(result_code, 0);
                assert_eq!(up_tag, 41);
                CollegeBuildingUpgradeReply::decode(&*body).unwrap();
                replied = true;
            }
            _ => {}
        }
    }
    assert!(replied);
    let final_scene = logic::college::info(ctx.state.db, 1).await.unwrap();
    // Optional local artifact feeds the real client MO and build-button code.
    if let Some(dir) = std::env::var_os("ENIGMA_COLLEGE_NATIVE_AUDIT") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::write(
            dir.join("initial-scene.json"),
            serde_json::to_vec_pretty(&initial).unwrap(),
        )
        .unwrap();
        std::fs::write(
            dir.join("build-pushes.json"),
            serde_json::to_vec_pretty(&pushes.unwrap()).unwrap(),
        )
        .unwrap();
        std::fs::write(
            dir.join("built-scene.json"),
            serde_json::to_vec_pretty(&final_scene).unwrap(),
        )
        .unwrap();
    }
}
