use super::*;
use sonettobuf::{
    EnterRougeSelectDifficultyReply, EnterRougeSelectDifficultyRequest,
    EnterRougeSelectRewardReply, EnterRougeSelectRewardRequest, EnterRougeSelectStyleReply,
    EnterRougeSelectStyleRequest, RougeAbortReply, RougeAbortRequest,
};

async fn request<M: Message>(
    ctx: &mut ConnectionContext,
    packets: &mut mpsc::Receiver<CommandPacket>,
    command: CmdId,
    message: M,
) -> Vec<u8> {
    let mut data = Vec::new();
    message.encode(&mut data).unwrap();
    dispatch_command(
        ctx,
        ClientPacket {
            sequence: 1,
            cmd_id: command as i16,
            up_tag: 12,
            data,
        }
        .encode(),
    )
    .await
    .unwrap();
    let CommandPacket::Reply {
        cmd_id,
        body,
        result_code,
        ..
    } = packets.try_recv().unwrap()
    else {
        panic!("expected a command reply");
    };
    assert_eq!(cmd_id, command);
    assert_eq!(result_code, 0);
    body
}

#[tokio::test]
async fn pending_reward_commands_follow_the_captured_client_order() {
    let data_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("data/excel2json");
    let _ = config::init(data_dir.to_str().unwrap());
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&pool).await.unwrap();
    let player = 93001;
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at) VALUES (?, 'dusks-route', 0, 0)",
    )
    .bind(player)
    .execute(&pool)
    .await
    .unwrap();
    database::db::game::rouge::get_or_create_start(&pool, player, 1)
        .await
        .unwrap();
    sqlx::query("UPDATE user_rouge_start SET state=2, difficulty=0, rewards='[21,22,23,24,25]' WHERE user_id=? AND season=1")
        .bind(player).execute(&pool).await.unwrap();
    let state = Box::leak(Box::new(AppState::new(pool, configs::get())));
    let (outbound, mut packets) = mpsc::channel(8);
    let mut ctx = ConnectionContext::new(outbound, state);
    ctx.player = Some(Player::new(player, PlayerState::new(player, 0)));

    let body = request(
        &mut ctx,
        &mut packets,
        CmdId::RougeAbortCmd,
        RougeAbortRequest { season: Some(1) },
    )
    .await;
    assert_eq!(
        RougeAbortReply::decode(&*body)
            .unwrap()
            .rouge_info
            .unwrap()
            .state,
        Some(2)
    );
    let body = request(
        &mut ctx,
        &mut packets,
        CmdId::EnterRougeSelectDifficultyCmd,
        EnterRougeSelectDifficultyRequest {
            season: Some(1),
            difficulty: Some(1),
            version: vec![],
            limiter_no: None,
        },
    )
    .await;
    let difficulty = EnterRougeSelectDifficultyReply::decode(&*body)
        .unwrap()
        .rouge_info
        .unwrap();
    assert_eq!(difficulty.state, Some(1));
    assert_eq!(difficulty.select_reward_num, Some(1));
    assert_eq!(
        difficulty
            .last_reward
            .iter()
            .filter_map(|item| item.id)
            .collect::<Vec<_>>(),
        vec![21, 22, 23, 24, 25]
    );
    let body = request(
        &mut ctx,
        &mut packets,
        CmdId::EnterRougeSelectRewardCmd,
        EnterRougeSelectRewardRequest {
            season: Some(1),
            reward_id: vec![21],
        },
    )
    .await;
    let reward = EnterRougeSelectRewardReply::decode(&*body)
        .unwrap()
        .rouge_info
        .unwrap();
    assert_eq!((reward.state, reward.difficulty), (Some(2), Some(1)));
    assert_eq!(reward.last_reward.len(), 5);
    let body = request(
        &mut ctx,
        &mut packets,
        CmdId::EnterRougeSelectStyleCmd,
        EnterRougeSelectStyleRequest {
            season: Some(1),
            style: Some(1),
        },
    )
    .await;
    assert_eq!(
        EnterRougeSelectStyleReply::decode(&*body)
            .unwrap()
            .rouge_info
            .unwrap()
            .state,
        Some(3)
    );
    assert!(packets.try_recv().is_err());
}
