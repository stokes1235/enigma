use super::*;
use sonettobuf::{EndDungeonRequest, StartDungeonReply, StartDungeonRequest};

#[tokio::test]
async fn weekwalk_v2_real_entry_reconnect_abort_and_control_messages() {
    // This is a regression fixture for the December 2026 shipped schedule.
    crate::net::app::init_test_server_config();
    let _ = config::init(&format!(
        "{}/../data/excel2json",
        env!("CARGO_MANIFEST_DIR")
    ));
    let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&db).await.unwrap();
    sqlx::query("INSERT INTO users(id,username,created_at,updated_at) VALUES(1980,'wake-rpc',0,0)")
        .execute(&db)
        .await
        .unwrap();
    database::db::starter_data::load_all_starter_data(&db, 1980)
        .await
        .unwrap();
    let roster = database::models::game::heros::UserHeroModel::new(1980, db.clone());
    for hero in [3141, 3053, 3146, 3117] {
        roster.create_hero(hero).await.unwrap();
    }
    let heroes: Vec<i64> =
        sqlx::query_scalar("SELECT uid FROM heroes WHERE user_id=1980 ORDER BY uid LIMIT 4")
            .fetch_all(&db)
            .await
            .unwrap();
    let state = Box::leak(Box::new(AppState::new(db, configs::get())));
    let (outbound, mut packets) = mpsc::channel(64);
    let mut ctx = ConnectionContext::new(outbound, state);
    ctx.player = Some(Player::new(1980, PlayerState::new(1980, 0)));
    let request = StartDungeonRequest {
        chapter_id: Some(26001),
        episode_id: Some(2600101),
        multiplication: Some(1),
        fight_group: Some(sonettobuf::FightGroup {
            hero_list: heroes,
            ..Default::default()
        }),
        params: Some(r#"{"layerId":1073,"elementId":400001,"chooseSkillIds":[2006]}"#.into()),
        ..Default::default()
    };
    assert_eq!(request.fight_group.as_ref().unwrap().hero_list.len(), 4);
    dispatch_command(
        &mut ctx,
        ClientPacket {
            sequence: 1,
            cmd_id: CmdId::StartDungeonCmd as i16,
            up_tag: 1,
            data: request.encode_to_vec(),
        }
        .encode(),
    )
    .await
    .unwrap();
    let mut got_start = false;
    while let Ok(p) = packets.try_recv() {
        if let CommandPacket::Reply {
            cmd_id: CmdId::StartDungeonCmd,
            result_code: 0,
            body,
            ..
        } = p
        {
            let start = StartDungeonReply::decode(&*body).unwrap();
            assert_eq!(start.fight.as_ref().unwrap().battle_id, Some(120393100));
            assert_eq!(start.fight.unwrap().fight_task_box.unwrap().tasks.len(), 7);
            got_start = true;
        }
    }
    assert!(got_start);
    let active = ctx.player().unwrap().battle.active_snapshot().unwrap();
    assert_eq!(active.weekwalk_v2_context.as_ref().unwrap().layer_id, 1073);
    let restored = crate::dungeon::restore_active_fight(ctx.state.db, 1980)
        .await
        .unwrap();
    let crate::dungeon::ActiveFightRestore::Active(restored) = restored else {
        panic!("waking-dream reconnect lost battle")
    };
    assert_eq!(restored.weekwalk_v2_context, active.weekwalk_v2_context);
    assert_eq!(
        restored.reconnect_reply().fight_reason.unwrap().data,
        request.params
    );
    dispatch_command(
        &mut ctx,
        ClientPacket {
            sequence: 2,
            cmd_id: CmdId::DungeonEndDungeonCmd as i16,
            up_tag: 2,
            data: EndDungeonRequest {
                is_abort: Some(true),
                ..Default::default()
            }
            .encode_to_vec(),
        }
        .encode(),
    )
    .await
    .unwrap();
    assert!(!ctx.player().unwrap().battle.has_active());
    let mut got_reply = false;
    while let Ok(p) = packets.try_recv() {
        if let CommandPacket::Reply {
            cmd_id: CmdId::DungeonEndDungeonCmd,
            result_code: 0,
            ..
        } = p
        {
            got_reply = true;
        }
    }
    assert!(got_reply);
    let info = database::db::game::weekwalk_v2::get_weekwalk_v2_info(ctx.state.db, 1980)
        .await
        .unwrap();
    assert_eq!(info.layer_infos[0].battle_infos[0].status, Some(0));
    assert!(info.layer_infos[0].battle_infos[0].cup_infos.is_empty());
    let dungeons: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM user_dungeons WHERE user_id=1980 AND episode_id=2600101",
    )
    .fetch_one(ctx.state.db)
    .await
    .unwrap();
    assert_eq!(dungeons, 0);
    for (seq, cmd) in [
        (3, CmdId::WeekwalkVer2MarkPopRuleCmd),
        (4, CmdId::WeekwalkVer2MarkPreSettleCmd),
        (5, CmdId::WeekwalkVer2GetSettleInfoCmd),
    ] {
        dispatch_command(
            &mut ctx,
            ClientPacket {
                sequence: seq,
                cmd_id: cmd as i16,
                up_tag: seq as u8,
                data: vec![],
            }
            .encode(),
        )
        .await
        .unwrap();
        assert!(matches!(
            packets.recv().await,
            Some(CommandPacket::Reply { result_code: 0, .. })
        ));
    }
    let info = database::db::game::weekwalk_v2::get_weekwalk_v2_info(ctx.state.db, 1980)
        .await
        .unwrap();
    assert_eq!(info.pop_rule, Some(false));
}
