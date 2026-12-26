use crate::{
    error::AppError,
    net::{context::ConnectionContext, packet::ClientPacket},
    types::material_get_approach::MaterialGetApproach,
    util::push,
};
use prost::Message;
use sonettobuf::{Act221SelectRequest, Act221SummonRequest, CmdId};

pub async fn on_get_221_info(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = sonettobuf::Get221InfoRequest::decode(&req.data[..])?;
    let db = ctx.state.db;
    let reply = ctx
        .player_mut()?
        .activity
        .act221_info(db, msg.activity_id)
        .await?;

    ctx.send_reply(CmdId::Get221InfoCmd, reply, 0, req.up_tag)
        .await
}

pub async fn on_act221_summon(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = Act221SummonRequest::decode(&req.data[..])?;
    let db = ctx.state.db;
    let reply = ctx
        .player_mut()?
        .activity
        .act221_summon(db, msg.activity_id)
        .await?;

    ctx.send_reply(CmdId::Act221SummonCmd, reply, 0, req.up_tag)
        .await
}

pub async fn on_act221_select(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    let msg = Act221SelectRequest::decode(&req.data[..])?;
    let db = ctx.state.db;
    let claim = ctx
        .player_mut()?
        .activity
        .act221_select(db, msg.activity_id, msg.select)
        .await?;

    push::send_cost_pushes(
        ctx,
        player_id,
        claim.consumed.item_ids,
        claim.consumed.currency_ids,
    )
    .await?;
    push::send_applied_reward_pushes(
        ctx,
        player_id,
        claim.rewards,
        claim.material_changes,
        Some(MaterialGetApproach::Activity),
    )
    .await?;

    ctx.send_reply(CmdId::Act221SelectCmd, claim.reply, 0, req.up_tag)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        net::{app::AppState, outbound::CommandPacket},
        player::{Player, PlayerState},
    };
    use sonettobuf::*;
    use tokio::sync::mpsc;

    #[tokio::test]
    async fn golden_wheel_packets_restore_previews_and_consume_only_the_chosen_group() {
        run_simulation_cycle(false).await;
    }

    #[tokio::test]
    async fn golden_wheel_packets_resume_a_legacy_completed_save() {
        run_simulation_cycle(true).await;
    }

    async fn run_simulation_cycle(legacy_completed: bool) {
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
        sqlx::query("INSERT INTO users (id,username,created_at,updated_at) VALUES (1,'simulation-test',0,0)").execute(&db).await.unwrap();
        database::db::game::items::add_item_quantity(&db, 1, 540003, 1)
            .await
            .unwrap();
        let state = Box::leak(Box::new(AppState::new(db, config::configs::get())));
        let (outbound, mut packets) = mpsc::channel(256);
        let mut ctx = ConnectionContext::new(outbound, state);
        ctx.player = Some(Player::new(1, PlayerState::new(1, 0)));
        let request = |cmd: CmdId, data: Vec<u8>| ClientPacket {
            sequence: 0,
            cmd_id: cmd as i16,
            up_tag: 27,
            data,
        };
        if legacy_completed {
            let legacy = serde_json::json!({
                "saved_hero_ids": vec![vec![3003; 10]; 3],
                "select_index": 3,
            });
            sqlx::query("INSERT INTO user_activity_state (user_id, activity_id, kind, entry_id, state, progress, ext, updated_at) VALUES (1, 14040, 29, 0, 3, 3, ?, 0)")
                .bind(legacy.to_string()).execute(state.db).await.unwrap();
            on_get_221_info(
                &mut ctx,
                request(
                    CmdId::Get221InfoCmd,
                    Get221InfoRequest {
                        activity_id: Some(14040),
                    }
                    .encode_to_vec(),
                ),
            )
            .await
            .unwrap();
            let CommandPacket::Reply {
                cmd_id: CmdId::Get221InfoCmd,
                body,
                result_code: 0,
                ..
            } = packets.try_recv().unwrap()
            else {
                panic!("legacy info reply")
            };
            let old = Get221InfoReply::decode(&*body).unwrap().info.unwrap();
            assert_eq!(old.select_index, Some(3));
            assert_eq!(old.left_times, Some(0));
            if let Some(dir) = std::env::var_os("ENIGMA_SUMMON_NATIVE_AUDIT") {
                std::fs::write(
                    std::path::PathBuf::from(dir).join("legacy-simulation-info.json"),
                    serde_json::to_vec_pretty(&serde_json::json!({"info": old})).unwrap(),
                )
                .unwrap();
            }
        }
        let mut previews = Vec::new();
        for _ in 0..3 {
            on_act221_summon(
                &mut ctx,
                request(
                    CmdId::Act221SummonCmd,
                    Act221SummonRequest {
                        activity_id: Some(14040),
                    }
                    .encode_to_vec(),
                ),
            )
            .await
            .unwrap();
            let CommandPacket::Reply {
                cmd_id: CmdId::Act221SummonCmd,
                body,
                result_code: 0,
                ..
            } = packets.try_recv().unwrap()
            else {
                panic!("simulation reply")
            };
            previews.push(Act221SummonReply::decode(&*body).unwrap());
            assert!(
                packets.try_recv().is_err(),
                "simulation previews cannot grant real heroes"
            );
        }
        let last = previews.last().unwrap().info.as_ref().unwrap();
        assert_eq!(last.saved_hero_ids.len(), 3);
        on_get_221_info(
            &mut ctx,
            request(
                CmdId::Get221InfoCmd,
                Get221InfoRequest {
                    activity_id: Some(14040),
                }
                .encode_to_vec(),
            ),
        )
        .await
        .unwrap();
        let CommandPacket::Reply { body, .. } = packets.try_recv().unwrap() else {
            panic!("info reply")
        };
        assert_eq!(
            Get221InfoReply::decode(&*body).unwrap().info.as_ref(),
            Some(last)
        );
        on_act221_select(
            &mut ctx,
            request(
                CmdId::Act221SelectCmd,
                Act221SelectRequest {
                    activity_id: Some(14040),
                    select: Some(2),
                }
                .encode_to_vec(),
            ),
        )
        .await
        .unwrap();
        let mut notified = false;
        let mut reply = None;
        while let Ok(packet) = packets.try_recv() {
            match packet {
                CommandPacket::Push {
                    cmd_id: CmdId::ItemChangePushCmd,
                    ..
                } => notified = true,
                CommandPacket::Reply {
                    cmd_id: CmdId::Act221SelectCmd,
                    body,
                    result_code: 0,
                    ..
                } => {
                    assert!(notified);
                    reply = Some(Act221SelectReply::decode(&*body).unwrap());
                }
                _ => {}
            }
        }
        assert_eq!(
            reply.as_ref().unwrap().info.as_ref().unwrap().select_index,
            Some(2)
        );
        assert_eq!(
            database::db::game::items::get_item(state.db, 1, 540003)
                .await
                .unwrap()
                .unwrap()
                .quantity,
            0
        );
        assert!(
            on_act221_select(
                &mut ctx,
                request(
                    CmdId::Act221SelectCmd,
                    Act221SelectRequest {
                        activity_id: Some(14040),
                        select: Some(2)
                    }
                    .encode_to_vec()
                )
            )
            .await
            .is_err()
        );
        if let Some(dir) = std::env::var_os("ENIGMA_SUMMON_NATIVE_AUDIT") {
            let dir = std::path::PathBuf::from(dir);
            std::fs::write(
                dir.join("simulation-previews.json"),
                serde_json::to_vec_pretty(&previews).unwrap(),
            )
            .unwrap();
            std::fs::write(
                dir.join("simulation-selected.json"),
                serde_json::to_vec_pretty(&reply.unwrap()).unwrap(),
            )
            .unwrap();
        }
    }
}
