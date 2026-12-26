use crate::{
    error::AppError,
    net::{context::ConnectionContext, packet::ClientPacket},
    types::red_dot_id::RedDotId,
    util::push,
};
use prost::Message;
use sonettobuf::{
    ActivityNewStageReadRequest, CmdId, GetActivityInfosRequest, GetActivityInfosWithParamRequest,
    MarkUnlockNewPhotoRedDotRequest, UnlockPermanentRequest,
};

pub async fn on_get_activity_infos(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    GetActivityInfosRequest::decode(&req.data[..])?;
    let db = ctx.state.db;
    let reply = ctx.player_mut()?.activity.infos(db).await?;

    ctx.send_reply(CmdId::GetActivityInfosCmd, reply, 0, req.up_tag)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        net::{app::AppState, outbound::CommandPacket},
        player::{Player, PlayerState},
    };
    use sonettobuf::{GetActivityInfosReply, GetActivityInfosWithParamReply};

    #[tokio::test]
    async fn permanent_archive_packets_include_all_entries_and_restore_unlocks() {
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
            "INSERT INTO users (id,username,created_at,updated_at) VALUES (1,'permanent-test',0,0)",
        )
        .execute(&db)
        .await
        .unwrap();
        let state = Box::leak(Box::new(AppState::new(db, config::get())));
        let (outbound, mut packets) = tokio::sync::mpsc::channel(8);
        let mut ctx = ConnectionContext::new(outbound, state);
        ctx.player = Some(Player::new(1, PlayerState::new(1, 0)));
        let request = |cmd: CmdId, data| ClientPacket {
            sequence: 0,
            cmd_id: cmd as i16,
            up_tag: 17,
            data,
        };
        on_get_activity_infos(
            &mut ctx,
            request(
                CmdId::GetActivityInfosCmd,
                GetActivityInfosRequest {}.encode_to_vec(),
            ),
        )
        .await
        .unwrap();
        let CommandPacket::Reply {
            cmd_id: CmdId::GetActivityInfosCmd,
            result_code: 0,
            body,
            ..
        } = packets.try_recv().unwrap()
        else {
            panic!("activity catalog reply")
        };
        let reply = GetActivityInfosReply::decode(&*body).unwrap();
        let roots: Vec<_> = config::get()
            .activity
            .iter()
            .filter(|row| row.type_id == 105 && row.is_retro_acitivity == 2)
            .collect();
        assert_eq!(roots.len(), 21);
        for root in roots {
            let entry = reply
                .activity_infos
                .iter()
                .find(|row| row.id == Some(root.id as u32))
                .unwrap();
            assert_eq!(entry.online, Some(true), "archive {}", root.id);
        }
        for id in [11608, 11609, 13103, 13117, 13118, 13223, 13229, 13231] {
            assert_eq!(
                reply
                    .activity_infos
                    .iter()
                    .find(|row| row.id == Some(id))
                    .unwrap()
                    .online,
                Some(true)
            );
        }
        if let Some(dir) = std::env::var_os("ENIGMA_SUMMON_NATIVE_AUDIT") {
            std::fs::write(
                std::path::PathBuf::from(dir).join("permanent-activities.json"),
                serde_json::to_vec_pretty(&reply).unwrap(),
            )
            .unwrap();
        }
        on_unlock_permanent(
            &mut ctx,
            request(
                CmdId::UnlockPermanentCmd,
                UnlockPermanentRequest { id: Some(13222) }.encode_to_vec(),
            ),
        )
        .await
        .unwrap();
        assert!(matches!(
            packets.try_recv().unwrap(),
            CommandPacket::Reply {
                cmd_id: CmdId::UnlockPermanentCmd,
                result_code: 0,
                ..
            }
        ));
        ctx.player = Some(Player::new(1, PlayerState::new(1, 0)));
        on_get_activity_infos_with_param(
            &mut ctx,
            request(
                CmdId::GetActivityInfosWithParamCmd,
                GetActivityInfosWithParamRequest {
                    activity_ids: vec![13222, 13223, 13229, 13231],
                }
                .encode_to_vec(),
            ),
        )
        .await
        .unwrap();
        let CommandPacket::Reply {
            cmd_id: CmdId::GetActivityInfosWithParamCmd,
            result_code: 0,
            body,
            ..
        } = packets.try_recv().unwrap()
        else {
            panic!("restored archive reply")
        };
        let restored = GetActivityInfosWithParamReply::decode(&*body).unwrap();
        assert_eq!(restored.activity_infos.len(), 4);
        assert!(
            restored
                .activity_infos
                .iter()
                .all(|row| row.online == Some(true))
        );
        assert_eq!(
            restored
                .activity_infos
                .iter()
                .find(|row| row.id == Some(13222))
                .unwrap()
                .is_unlock,
            Some(true)
        );
    }
}

pub async fn on_get_activity_infos_with_param(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = GetActivityInfosWithParamRequest::decode(&req.data[..])?;
    let db = ctx.state.db;
    let reply = ctx
        .player_mut()?
        .activity
        .infos_with_param(db, &msg.activity_ids)
        .await?;

    ctx.send_reply(CmdId::GetActivityInfosWithParamCmd, reply, 0, req.up_tag)
        .await
}

pub async fn on_activity_new_stage_read(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = ActivityNewStageReadRequest::decode(&req.data[..])?;
    let db = ctx.state.db;
    let reply = ctx
        .player_mut()?
        .activity
        .mark_new_stages_read(db, msg.id)
        .await?;

    ctx.send_reply(CmdId::ActivityNewStageReadCmd, reply, 0, req.up_tag)
        .await
}

pub async fn on_unlock_permanent(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = UnlockPermanentRequest::decode(&req.data[..])?;
    let db = ctx.state.db;
    let reply = ctx
        .player_mut()?
        .activity
        .unlock_permanent(db, msg.id)
        .await?;

    ctx.send_reply(CmdId::UnlockPermanentCmd, reply, 0, req.up_tag)
        .await
}

pub async fn on_mark_unlock_new_photo_red_dot(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = MarkUnlockNewPhotoRedDotRequest::decode(&req.data[..])?;
    let db = ctx.state.db;
    let (_, changed_info_ids) = ctx
        .player()?
        .red_dot
        .show(db, RedDotId::ActivityJieXiKaPhoto.id(), false)
        .await?;
    push::send_red_dot_push(
        ctx,
        RedDotId::ActivityJieXiKaPhoto.id(),
        changed_info_ids.clone(),
        true,
    )
    .await?;

    ctx.send_reply(
        CmdId::MarkUnlockNewPhotoRedDotCmd,
        sonettobuf::MarkUnlockNewPhotoRedDotReply {
            activity_id: msg.activity_id,
        },
        0,
        req.up_tag,
    )
    .await?;

    Ok(())
}
