use super::*;
use crate::{
    net::{app::AppState, outbound::CommandPacket},
    player::{Player, PlayerState},
};
use database::db::game::{currencies, items, room_ob};
use sonettobuf::{FormulaProduce, ItemChangePush, MaterialChangePush, StartProductionLineReply};
use sqlx::SqlitePool;
use tokio::sync::mpsc;

const PLAYER: i64 = 977101;
const SPRING: i32 = 7;

async fn room() -> (ConnectionContext, mpsc::Receiver<CommandPacket>) {
    let data_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/excel2json");
    config::init(data_dir.to_str().unwrap()).unwrap();
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    database::run_migrations(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at) VALUES (?, 'spring', 0, 0)",
    )
    .bind(PLAYER)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO user_room_state (user_id, room_level) VALUES (?, 3)")
        .bind(PLAYER)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO user_room_production_lines (user_id, line_id, formula_id, level)
         VALUES (?, 7, 3001012, 2), (?, 1, 2002001, 1)",
    )
    .bind(PLAYER)
    .bind(PLAYER)
    .execute(&pool)
    .await
    .unwrap();
    let state = Box::leak(Box::new(AppState::new(pool, config::configs::get())));
    let (outbound, packets) = mpsc::channel(32);
    let mut ctx = ConnectionContext::new(outbound, state);
    ctx.player = Some(Player::new(PLAYER, PlayerState::new(PLAYER, 0)));
    (ctx, packets)
}

fn craft_request(line_id: i32, recipes: &[(i32, i32)]) -> ClientPacket {
    ClientPacket {
        sequence: 0,
        cmd_id: CmdId::StartProductionLineCmd as i16,
        up_tag: 1,
        data: StartProductionLineRequest {
            id: Some(line_id),
            formula_produce: recipes
                .iter()
                .map(|&(id, count)| FormulaProduce {
                    formula_id: Some(id),
                    count: Some(count),
                })
                .collect(),
            ..Default::default()
        }
        .encode_to_vec(),
    }
}

async fn quantity(db: &SqlitePool, id: u32) -> i32 {
    items::get_item(db, PLAYER, id)
        .await
        .unwrap()
        .map_or(0, |item| item.quantity)
}

fn assert_craft_result(packets: &mut mpsc::Receiver<CommandPacket>, product: u32) {
    let mut saw_item = false;
    let mut saw_result = false;
    let mut saw_reply = false;
    while let Ok(packet) = packets.try_recv() {
        match packet {
            CommandPacket::Push {
                cmd_id: CmdId::ItemChangePushCmd,
                body,
                ..
            } => {
                assert!(!saw_reply);
                saw_item |= ItemChangePush::decode(&*body)
                    .unwrap()
                    .items
                    .iter()
                    .any(|item| item.item_id == Some(product) && item.quantity == Some(1));
            }
            CommandPacket::Push {
                cmd_id: CmdId::MaterialChangePushCmd,
                body,
                ..
            } => {
                assert!(!saw_reply);
                let msg = MaterialChangePush::decode(&*body).unwrap();
                assert_eq!(
                    msg.get_approach,
                    Some(MaterialGetApproach::RoomProductChange.id())
                );
                assert_eq!(msg.data_list.len(), 1);
                assert_eq!(msg.data_list[0].materil_id, Some(product));
                assert_eq!(msg.data_list[0].quantity, Some(1));
                saw_result = true;
            }
            CommandPacket::Reply {
                cmd_id: CmdId::StartProductionLineCmd,
                result_code: 0,
                body,
                ..
            } => {
                let line = StartProductionLineReply::decode(&*body)
                    .unwrap()
                    .production_line
                    .unwrap();
                assert_eq!(
                    (line.id, line.finish_count, line.next_finish_time),
                    (Some(SPRING), Some(0), Some(0))
                );
                saw_reply = true;
            }
            _ => {}
        }
    }
    assert!(saw_item && saw_result && saw_reply);
}

#[tokio::test]
async fn wishing_spring_synthesizes_single_and_chained_recipes_atomically() {
    let (mut ctx, mut packets) = room().await;
    let db = ctx.state.db;
    items::add_item_quantity(db, PLAYER, 110101, 12)
        .await
        .unwrap();
    items::add_item_quantity(db, PLAYER, 110502, 1)
        .await
        .unwrap();
    currencies::add_currency(db, PLAYER, 3, 149).await.unwrap();
    // The material deduction rolls back when the later currency deduction fails.
    let error = on_start_production_line(&mut ctx, craft_request(SPRING, &[(3001012, 1)]))
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        AppError::Logic(logic::LogicError::InsufficientCurrency)
    ));
    assert_eq!(quantity(db, 110101).await, 12);
    assert_eq!(quantity(db, 110102).await, 0);
    assert!(packets.try_recv().is_err());

    currencies::add_currency(db, PLAYER, 3, 851).await.unwrap();
    on_start_production_line(&mut ctx, craft_request(SPRING, &[(3001012, 1)]))
        .await
        .unwrap();
    assert_craft_result(&mut packets, 110102);

    on_start_production_line(
        &mut ctx,
        craft_request(SPRING, &[(3001012, 2), (3001013, 1)]),
    )
    .await
    .unwrap();
    assert_craft_result(&mut packets, 110103);
    assert_eq!(quantity(db, 110101).await, 3);
    assert_eq!(quantity(db, 110102).await, 0);
    assert_eq!(quantity(db, 110502).await, 0);
    assert_eq!(quantity(db, 110103).await, 1);
    let coins: i32 =
        sqlx::query_scalar("SELECT quantity FROM currencies WHERE user_id = ? AND currency_id = 3")
            .bind(PLAYER)
            .fetch_one(db)
            .await
            .unwrap();
    assert_eq!(coins, 250);

    on_start_production_line(&mut ctx, craft_request(1, &[(2002001, 1)]))
        .await
        .unwrap();
    let line = room_ob::find_production_line(db, PLAYER, 1)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(line.finish_count, 0);
    assert!(line.next_finish_time > 0);
    while let Ok(packet) = packets.try_recv() {
        assert!(!matches!(
            packet,
            CommandPacket::Push {
                cmd_id: CmdId::MaterialChangePushCmd,
                ..
            }
        ));
    }
}

#[tokio::test]
async fn wishing_spring_delivers_a_previously_paid_batch_once_on_room_entry() {
    let (mut ctx, mut packets) = room().await;
    let db = ctx.state.db;
    sqlx::query(
        "UPDATE user_room_production_lines SET finish_count = 2 WHERE user_id = ? AND line_id = 7",
    )
    .bind(PLAYER)
    .execute(db)
    .await
    .unwrap();
    for entry in 0..2 {
        crate::handlers::room::on_get_room_ob_info(
            &mut ctx,
            ClientPacket {
                sequence: 0,
                cmd_id: CmdId::GetRoomObInfoCmd as i16,
                up_tag: 1,
                data: GetRoomObInfoRequest::default().encode_to_vec(),
            },
        )
        .await
        .unwrap();
        let mut received = 0;
        while let Ok(packet) = packets.try_recv() {
            if let CommandPacket::Push {
                cmd_id: CmdId::MaterialChangePushCmd,
                body,
                ..
            } = packet
            {
                let reward = MaterialChangePush::decode(&*body).unwrap();
                assert_eq!(reward.data_list[0].materil_id, Some(110102));
                received += reward.data_list[0].quantity.unwrap();
            }
        }
        assert_eq!(received, if entry == 0 { 2 } else { 0 });
        assert_eq!(quantity(db, 110102).await, 2);
    }
}
