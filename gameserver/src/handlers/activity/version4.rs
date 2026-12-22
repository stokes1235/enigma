use crate::{
    error::AppError,
    net::{context::ConnectionContext, packet::ClientPacket},
    types::material_get_approach::MaterialGetApproach,
    util::push,
};
use logic::activity::{act244, act245, act246};
use prost::Message;
use sonettobuf::*;

#[cfg(test)]
mod tests;

async fn updated(
    ctx: &mut ConnectionContext,
    result: act244::Update,
) -> Result<GetAct244InfoReply, AppError> {
    let user = ctx.player()?.id;
    push::send_applied_reward_pushes(
        ctx,
        user,
        result.rewards,
        result.material_changes,
        Some(MaterialGetApproach::Activity),
    )
    .await?;
    let info = result.info;
    ctx.notify(
        CmdId::Act244EpisodePushCmd,
        Act244EpisodePush {
            activity_id: info.activity_id,
            update_episodes: info.episodes.clone(),
            update_challenge: info.challenge.clone(),
            update_heros: info.heros.clone(),
        },
    )
    .await?;
    ctx.notify(
        CmdId::Act244ItemPushCmd,
        Act244ItemPush {
            activity_id: info.activity_id,
            update_items: info.items.clone(),
        },
    )
    .await?;
    Ok(info)
}

pub async fn on_get_act244_info(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = GetAct244InfoRequest::decode(&req.data[..])?;
    let reply = act244::info(
        ctx.state.db,
        ctx.player()?.id,
        msg.activity_id.ok_or(AppError::InvalidRequest)?,
    )
    .await?;
    ctx.send_reply(CmdId::GetAct244InfoCmd, reply, 0, req.up_tag)
        .await
}

pub async fn on_act244_start_episode(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = Act244StartEpisodeRequest::decode(&req.data[..])?;
    let activity = msg.activity_id.ok_or(AppError::InvalidRequest)?;
    let result = act244::update(
        ctx.state.db,
        ctx.player()?.id,
        activity,
        act244::Operation::Start(msg.episode_id.ok_or(AppError::InvalidRequest)?),
    )
    .await?;
    let info = updated(ctx, result).await?;
    let _ = &info;
    ctx.send_reply(
        CmdId::Act244StartEpisodeCmd,
        Act244StartEpisodeReply {
            activity_id: Some(activity),
            episode_id: msg.episode_id,
        },
        0,
        req.up_tag,
    )
    .await
}

pub async fn on_act244_settle_episode(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = Act244SettleEpisodeRequest::decode(&req.data[..])?;
    let activity = msg.activity_id.ok_or(AppError::InvalidRequest)?;
    let result = act244::update(
        ctx.state.db,
        ctx.player()?.id,
        activity,
        act244::Operation::Settle(msg.clone()),
    )
    .await?;
    let info = updated(ctx, result).await?;
    let _ = &info;
    if msg.is_pass == Some(true) {
        let user = ctx.player()?.id;
        crate::util::task_events::notify(
            ctx,
            user,
            logic::task::TaskEvent::Act244 {
                activity_id: activity,
                episode_id: msg.episode_id.unwrap_or_default(),
            },
        )
        .await?;
    }
    ctx.send_reply(
        CmdId::Act244SettleEpisodeCmd,
        Act244SettleEpisodeReply {
            activity_id: Some(activity),
            episode_id: msg.episode_id,
        },
        0,
        req.up_tag,
    )
    .await
}

pub async fn on_act244_modify_team(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = Act244ModifyTeamRequest::decode(&req.data[..])?;
    let activity = msg.activity_id.ok_or(AppError::InvalidRequest)?;
    let result = act244::update(
        ctx.state.db,
        ctx.player()?.id,
        activity,
        act244::Operation::Team(
            msg.team_index.ok_or(AppError::InvalidRequest)?,
            msg.hero_ids.clone(),
        ),
    )
    .await?;
    let info = updated(ctx, result).await?;
    let _ = &info;
    ctx.send_reply(
        CmdId::Act244ModifyTeamCmd,
        Act244ModifyTeamReply {
            activity_id: Some(activity),
            team_index: msg.team_index,
            team: Some(Act244TeamNo {
                index: msg.team_index,
                hero_id: msg.hero_ids,
            }),
        },
        0,
        req.up_tag,
    )
    .await
}

pub async fn on_act244_modify_team_index(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = Act244ModifyTeamIndexRequest::decode(&req.data[..])?;
    let activity = msg.activity_id.ok_or(AppError::InvalidRequest)?;
    let result = act244::update(
        ctx.state.db,
        ctx.player()?.id,
        activity,
        act244::Operation::TeamIndex(msg.team_index.ok_or(AppError::InvalidRequest)?),
    )
    .await?;
    let info = updated(ctx, result).await?;
    let _ = &info;
    ctx.send_reply(
        CmdId::Act244ModifyTeamIndexCmd,
        Act244ModifyTeamIndexReply {
            activity_id: Some(activity),
            team_index: info.team_index,
        },
        0,
        req.up_tag,
    )
    .await
}

pub async fn on_act244_upgrade_hero(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = Act244UpgradeHeroRequest::decode(&req.data[..])?;
    let activity = msg.activity_id.ok_or(AppError::InvalidRequest)?;
    let result = act244::update(
        ctx.state.db,
        ctx.player()?.id,
        activity,
        act244::Operation::Upgrade(msg.hero_id.ok_or(AppError::InvalidRequest)?),
    )
    .await?;
    let info = updated(ctx, result).await?;
    let _ = &info;
    ctx.send_reply(
        CmdId::Act244UpgradeHeroCmd,
        Act244UpgradeHeroReply {
            activity_id: Some(activity),
            hero: info.heros.into_iter().find(|h| h.hero_id == msg.hero_id),
        },
        0,
        req.up_tag,
    )
    .await
}

pub async fn on_act244_active_talent(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = Act244ActiveTalentRequest::decode(&req.data[..])?;
    let activity = msg.activity_id.ok_or(AppError::InvalidRequest)?;
    let result = act244::update(
        ctx.state.db,
        ctx.player()?.id,
        activity,
        act244::Operation::Talent(msg.talent_id.ok_or(AppError::InvalidRequest)?),
    )
    .await?;
    let info = updated(ctx, result).await?;
    let _ = &info;
    ctx.send_reply(
        CmdId::Act244ActiveTalentCmd,
        Act244ActiveTalentReply {
            activity_id: Some(activity),
            talent: Some(Act244TalentNo {
                talent_id: msg.talent_id,
            }),
        },
        0,
        req.up_tag,
    )
    .await
}

pub async fn on_act244_reset_talent(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = Act244ResetTalentRequest::decode(&req.data[..])?;
    let activity = msg.activity_id.ok_or(AppError::InvalidRequest)?;
    let result = act244::update(
        ctx.state.db,
        ctx.player()?.id,
        activity,
        act244::Operation::Reset(msg.talent_branch.ok_or(AppError::InvalidRequest)?),
    )
    .await?;
    let info = updated(ctx, result).await?;
    let _ = &info;
    ctx.send_reply(
        CmdId::Act244ResetTalentCmd,
        Act244ResetTalentReply {
            activity_id: Some(activity),
            talent_branch: msg.talent_branch,
            talents: info.talents,
        },
        0,
        req.up_tag,
    )
    .await
}

pub async fn on_act244_receive_star_bonus(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = Act244ReceiveStarBonusRequest::decode(&req.data[..])?;
    let activity = msg.activity_id.ok_or(AppError::InvalidRequest)?;
    let result = act244::update(
        ctx.state.db,
        ctx.player()?.id,
        activity,
        act244::Operation::StarBonus,
    )
    .await?;
    let info = updated(ctx, result).await?;
    let _ = &info;
    ctx.send_reply(
        CmdId::Act244ReceiveStarBonusCmd,
        Act244ReceiveStarBonusReply {
            activity_id: Some(activity),
            received_bonus_id: info.received_bonus_id,
        },
        0,
        req.up_tag,
    )
    .await
}

pub async fn on_act244_receive_challenge_bonus(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = Act244ReceiveChallengeBonusRequest::decode(&req.data[..])?;
    let activity = msg.activity_id.ok_or(AppError::InvalidRequest)?;
    let result = act244::update(
        ctx.state.db,
        ctx.player()?.id,
        activity,
        act244::Operation::ChallengeBonus,
    )
    .await?;
    let info = updated(ctx, result).await?;
    let _ = &info;
    ctx.send_reply(
        CmdId::Act244ReceiveChallengeBonusCmd,
        Act244ReceiveChallengeBonusReply {
            activity_id: Some(activity),
            received_bonus_id: info.challenge.and_then(|c| c.received_bonus_id),
        },
        0,
        req.up_tag,
    )
    .await
}

pub async fn on_act245_get_info(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = Act245GetInfoRequest::decode(&req.data[..])?;
    let user = ctx.player()?.id;
    let (reply, rewards, _) = act245::info(
        ctx.state.db,
        user,
        msg.activity_id.ok_or(AppError::InvalidRequest)?,
    )
    .await?;
    push::send_applied_reward_pushes(
        ctx,
        user,
        rewards,
        Vec::new(),
        Some(MaterialGetApproach::Activity),
    )
    .await?;
    ctx.send_reply(CmdId::Act245GetInfoCmd, reply, 0, req.up_tag)
        .await
}
pub async fn on_act245_summon(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = Act245SummonRequest::decode(&req.data[..])?;
    let user = ctx.player()?.id;
    let result = act245::summon(
        ctx.state.db,
        user,
        msg.activity_id.ok_or(AppError::InvalidRequest)?,
        msg.count.ok_or(AppError::InvalidRequest)?,
    )
    .await?;
    push::send_cost_pushes(
        ctx,
        user,
        result.consumed.item_ids,
        result.consumed.currency_ids,
    )
    .await?;
    push::send_applied_reward_pushes(
        ctx,
        user,
        result.rewards,
        // CandyRoom owns its reward reveal after the wheel animation. A
        // MaterialChangePush would open the generic reward popup immediately.
        Vec::new(),
        Some(MaterialGetApproach::Activity),
    )
    .await?;
    ctx.send_reply(CmdId::Act245SummonCmd, result.reply, 0, req.up_tag)
        .await
}
pub async fn on_get_act246_info(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = GetAct246InfoRequest::decode(&req.data[..])?;
    let reply = act246::info(
        ctx.state.db,
        ctx.player()?.id,
        msg.activity_id.ok_or(AppError::InvalidRequest)?,
    )
    .await?;
    ctx.send_reply(CmdId::GetAct246InfoCmd, reply, 0, req.up_tag)
        .await
}
pub async fn on_act246_scratch(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let msg = Act246ScratchRequest::decode(&req.data[..])?;
    let user = ctx.player()?.id;
    let result = act246::scratch(
        ctx.state.db,
        user,
        msg.activity_id.ok_or(AppError::InvalidRequest)?,
        msg.card_id.ok_or(AppError::InvalidRequest)?,
        msg.index.ok_or(AppError::InvalidRequest)?,
    )
    .await?;
    push::send_cost_pushes(
        ctx,
        user,
        result.consumed.item_ids,
        result.consumed.currency_ids,
    )
    .await?;
    push::send_applied_reward_pushes(
        ctx,
        user,
        result.rewards,
        result.material_changes,
        Some(MaterialGetApproach::Activity),
    )
    .await?;
    ctx.send_reply(CmdId::Act246ScratchCmd, result.reply, 0, req.up_tag)
        .await
}
