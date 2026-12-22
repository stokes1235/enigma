use crate::{
    error::AppError,
    net::{context::ConnectionContext, packet::ClientPacket},
};
use prost::Message;
use sonettobuf::*;

pub async fn on_main_scene_load_complete(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    MainSceneLoadCompleteRequest::decode(&req.data[..])?;
    ctx.player()?;
    ctx.send_reply(
        CmdId::MainSceneLoadCompleteCmd,
        MainSceneLoadCompleteReply {},
        0,
        req.up_tag,
    )
    .await
}
pub async fn on_get_pay_diamond_info(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    GetPayDiamondInfoRequest::decode(&req.data[..])?;
    ctx.player()?;
    // The private server's sandbox purchases do not create real paid diamonds.
    ctx.send_reply(
        CmdId::GetPayDiamondInfoCmd,
        GetPayDiamondInfoReply {
            pay_diamond: Some(0),
        },
        0,
        req.up_tag,
    )
    .await
}
pub async fn on_role_badge_get_info(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    RoleBadgeGetInfoRequest::decode(&req.data[..])?;
    let reply = logic::version4::badges(ctx.state.db, ctx.player()?.id).await?;
    ctx.send_reply(CmdId::RoleBadgeGetInfoCmd, reply, 0, req.up_tag)
        .await
}
pub async fn on_role_badge_wear(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = RoleBadgeWearRequest::decode(&req.data[..])?;
    let reply = logic::version4::wear_badge(ctx.state.db, ctx.player()?.id, msg).await?;
    ctx.send_reply(CmdId::RoleBadgeWearCmd, reply, 0, req.up_tag)
        .await
}
pub async fn on_college_scene_info(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    CollegeSceneInfoRequest::decode(&req.data[..])?;
    let reply = logic::version4::college_scene(ctx.state.db, ctx.player()?.id).await?;
    ctx.send_reply(CmdId::CollegeSceneInfoCmd, reply, 0, req.up_tag)
        .await
}

pub async fn on_sonnet_get_info(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    SonnetGetInfoRequest::decode(&req.data[..])?;
    let reply = logic::sonnet::info(ctx.state.db, ctx.player()?.id).await?;
    ctx.send_reply(CmdId::SonnetGetInfoCmd, reply, 0, req.up_tag)
        .await
}
pub async fn on_sonnet_use_word(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = SonnetUseWordRequest::decode(&req.data[..])?;
    let reply = logic::sonnet::use_word(
        ctx.state.db,
        ctx.player()?.id,
        msg.id.ok_or(AppError::InvalidRequest)?,
    )
    .await?;
    ctx.send_reply(CmdId::SonnetUseWordCmd, reply, 0, req.up_tag)
        .await
}
pub async fn on_sonnet_consume_word(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    SonnetConsumeWordRequest::decode(&req.data[..])?;
    let reply = logic::sonnet::consume_words(ctx.state.db, ctx.player()?.id).await?;
    ctx.send_reply(CmdId::SonnetConsumeWordCmd, reply, 0, req.up_tag)
        .await
}
