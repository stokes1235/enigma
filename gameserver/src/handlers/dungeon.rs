use crate::{
    dungeon,
    error::AppError,
    net::context::ConnectionContext,
    net::packet::ClientPacket,
    player::battle::{ActiveBattle, capture, compress_round_steps},
    tower, tower_compose,
    util::{push, task_events},
};
use config::configs;
use logic::{task::TaskEvent, types::material_get_approach::MaterialGetApproach};
use prost::Message;
use sonettobuf::{
    AutoRoundRequest, BeginRoundRequest, CmdId, CoverDungeonRecordReply, CoverDungeonRecordRequest,
    DungeonInfosPush, EndDungeonPush, EndDungeonReply, EndDungeonRequest, EndFightReply,
    EndFightRequest, EntityInfoReply, EntityInfoRequest, GetFightCardDeckDetailInfoReply,
    GetFightCardDeckDetailInfoRequest, GetFightCardDeckInfoReply, GetFightCardDeckInfoRequest,
    GetFightOperReply, GetFightOperRequest, GetFightRecordGroupReply, GetFightRecordGroupRequest,
    GetMapElementRecordRequest, GetPointRewardRequest, GetPuzzleProgressRequest,
    InstructionDungeonFinalRewardRequest, InstructionDungeonInfoRequest,
    InstructionDungeonOpenRequest, InstructionDungeonRewardRequest, MapElementRequest,
    PuzzleFinishRequest, ReconnectFightRequest, RefreshAssistRequest, ResetRoundRequest,
    RewardPointUpdatePush, SavePuzzleProgressRequest, StartDungeonReply, StartDungeonRequest,
    TeachingUpdateInfoPush, UpdateOpenPush, UseClothSkillRequest,
};

pub async fn on_refresh_assist(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    let request = RefreshAssistRequest::decode(&req.data[..])?;
    let reply = dungeon::refresh_assist(ctx.state.db, player_id, request).await?;
    ctx.send_reply(CmdId::RefreshAssistCmd, reply, 0, req.up_tag)
        .await
}

pub async fn on_entity_info(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let request = EntityInfoRequest::decode(&req.data[..])?;
    let entity_info = ctx
        .player()?
        .battle
        .entity_info(request.uid.ok_or(AppError::InvalidRequest)?)?;
    ctx.send_reply(
        CmdId::EntityInfoCmd,
        EntityInfoReply {
            entity_info: Some(entity_info),
        },
        0,
        req.up_tag,
    )
    .await
}

pub async fn on_get_fight_card_deck_info(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let request = GetFightCardDeckInfoRequest::decode(&req.data[..])?;
    let deck_infos = ctx
        .player()?
        .battle
        .card_deck(request.r#type.unwrap_or_default())?;
    ctx.send_reply(
        CmdId::GetFightCardDeckInfoCmd,
        GetFightCardDeckInfoReply {
            deck_infos,
            device_infos: Vec::new(),
        },
        0,
        req.up_tag,
    )
    .await
}

pub async fn on_get_fight_card_deck_detail_info(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let request = GetFightCardDeckDetailInfoRequest::decode(&req.data[..])?;
    let deck_infos = ctx
        .player()?
        .battle
        .card_deck(request.r#type.unwrap_or_default())?;
    ctx.send_reply(
        CmdId::GetFightCardDeckDetailInfoCmd,
        GetFightCardDeckDetailInfoReply {
            deck_infos,
            device_infos: Vec::new(),
        },
        0,
        req.up_tag,
    )
    .await
}

pub async fn on_get_puzzle_progress(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    let msg = GetPuzzleProgressRequest::decode(&req.data[..])?;
    let reply = dungeon::get_puzzle_progress(
        ctx.state.db,
        player_id,
        msg.element_id.ok_or(AppError::InvalidRequest)?,
    )
    .await?;
    ctx.send_reply(CmdId::GetPuzzleProgressCmd, reply, 0, req.up_tag)
        .await
}

pub async fn on_save_puzzle_progress(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    let msg = SavePuzzleProgressRequest::decode(&req.data[..])?;
    let reply = dungeon::save_puzzle_progress(
        ctx.state.db,
        player_id,
        msg.element_id.ok_or(AppError::InvalidRequest)?,
        msg.progress.ok_or(AppError::InvalidRequest)?,
    )
    .await?;
    ctx.send_reply(CmdId::SavePuzzleProgressCmd, reply, 0, req.up_tag)
        .await
}

pub async fn on_puzzle_finish(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    let msg = PuzzleFinishRequest::decode(&req.data[..])?;
    let reply = dungeon::finish_puzzle(
        ctx.state.db,
        player_id,
        msg.element_id.ok_or(AppError::InvalidRequest)?,
    )
    .await?;
    ctx.send_reply(CmdId::PuzzleFinishCmd, reply, 0, req.up_tag)
        .await
}

pub async fn on_map_element(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    let request = MapElementRequest::decode(&req.data[..])?;
    let completion = logic::dungeon::DungeonManager::new(player_id)
        .complete_map_element(
            ctx.state.db,
            request.element_id.ok_or(AppError::InvalidRequest)?,
            request.dialog_ids,
            request.record.unwrap_or_default(),
        )
        .await?;

    push::send_applied_reward_pushes(
        ctx,
        player_id,
        completion.rewards,
        completion.material_changes,
        Some(MaterialGetApproach::Explore),
    )
    .await?;
    if let Some((chapter_id, value)) = completion.reward_point {
        ctx.notify(
            CmdId::RewardPointUpdatePushCmd,
            RewardPointUpdatePush {
                chapter_id: Some(chapter_id),
                value: Some(value),
            },
        )
        .await?;
    }
    ctx.send_reply(CmdId::MapElementCmd, completion.reply, 0, req.up_tag)
        .await?;
    if request.element_id.is_some_and(|id| {
        configs::get()
            .sonnet_words
            .iter()
            .any(|w| w.element_id == id)
    }) {
        let info = logic::sonnet::info(ctx.state.db, player_id).await?;
        ctx.notify(
            CmdId::SonnetWordPushCmd,
            sonettobuf::SonnetWordPush {
                words: info.sonnet.unwrap_or_default().words,
            },
        )
        .await?;
    }
    push::send_dungeon_map_progression(ctx, player_id).await
}

pub async fn on_get_map_element_record(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    let request = GetMapElementRecordRequest::decode(&req.data[..])?;
    let reply = logic::dungeon::DungeonManager::new(player_id)
        .map_element_records(ctx.state.db, request.element_ids)
        .await?;
    ctx.send_reply(CmdId::GetMapElementRecordCmd, reply, 0, req.up_tag)
        .await
}

pub async fn on_reset_round(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    ResetRoundRequest::decode(&req.data[..])?;
    let reply = ctx.player()?.battle.reset_round()?;
    ctx.send_reply(CmdId::ResetRoundCmd, reply, 0, req.up_tag)
        .await
}

pub async fn on_use_cloth_skill(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    let request = UseClothSkillRequest::decode(&req.data[..])?;
    let mut active = ctx
        .player()?
        .battle
        .active_snapshot()
        .ok_or(AppError::InvalidRequest)?;
    let (reply, redeal) = active.use_cloth_skill(request)?;
    let replay_record = capture::cloth_skill(&active, &request, reply.round.as_ref());
    let pool = ctx.state.db;
    ctx.player_mut()?
        .battle
        .commit_active(pool, player_id, active)
        .await?;
    capture::write(replay_record);
    if let Some(redeal) = redeal {
        ctx.notify(CmdId::RedealCardInfoPushCmd, redeal).await?;
    }
    ctx.send_reply(CmdId::UseClothSkillCmd, reply, 0, req.up_tag)
        .await
}

pub async fn on_get_dungeon(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    let recovered = logic::dungeon::DungeonManager::new(player_id)
        .recover_story_progress(ctx.state.db)
        .await?;
    if recovered.reopened_puzzles > 0
        || recovered.fairy_tale_count > 0
        || recovered.reward_point.is_some()
    {
        tracing::info!(player_id, reopened_puzzles = recovered.reopened_puzzles,
            fairy_tale_count = recovered.fairy_tale_count, reward_point = ?recovered.reward_point,
            "Reconciled story progress");
    }
    let (reply, dungeons) = dungeon::dungeon_info(ctx.state.db, player_id).await?;

    ctx.send_reply(CmdId::GetDungeonCmd, reply, 0, req.up_tag)
        .await?;

    for chunk in dungeons.chunks(100) {
        ctx.notify(
            CmdId::DungeonInfosPushCmd,
            DungeonInfosPush {
                dungeon_infos: chunk.iter().cloned().map(Into::into).collect(),
            },
        )
        .await?;
    }
    push::send_applied_reward_pushes(
        ctx,
        player_id,
        recovered.rewards,
        recovered.material_changes,
        Some(MaterialGetApproach::Explore),
    )
    .await?;
    Ok(())
}

pub async fn on_get_point_reward(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    let request = GetPointRewardRequest::decode(&req.data[..])?;
    let claim = logic::dungeon::DungeonManager::new(player_id)
        .claim_point_rewards(ctx.state.db, request.id)
        .await?;

    push::send_applied_reward_pushes(
        ctx,
        player_id,
        claim.rewards,
        claim.material_changes,
        Some(MaterialGetApproach::DungeonRewardPoint),
    )
    .await?;
    ctx.send_reply(CmdId::GetPointRewardCmd, claim.reply, 0, req.up_tag)
        .await
}

pub async fn on_start_dungeon(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    let request = StartDungeonRequest::decode(&req.data[..])?;
    let db = ctx.state.db;
    ctx.player_mut()?
        .battle
        .discard_retired_rouge(db, player_id)
        .await?;
    if let Some(matches) = ctx.player()?.battle.saved_start_matches(&request) {
        if !matches {
            return Err(AppError::InvalidRequest);
        }
        if !request.is_restart.unwrap_or(false) {
            return send_active_battle_start(ctx, req.up_tag).await;
        }
    }

    match dungeon::restore_active_fight(ctx.state.db, player_id).await? {
        dungeon::ActiveFightRestore::Missing => {
            if ctx.player()?.battle.has_active() {
                return Err(AppError::InvalidRequest);
            }
        }
        dungeon::ActiveFightRestore::Active(active) => {
            if !dungeon::matches_saved_dungeon_start(&active, &request) {
                return Err(AppError::InvalidRequest);
            }
            ctx.player_mut()?.battle.restore_active(*active);
            return send_active_battle_start(ctx, req.up_tag).await;
        }
        dungeon::ActiveFightRestore::Refunded(refund) => {
            ctx.player_mut()?.battle.clear_active();
            send_refund(ctx, player_id, *refund).await?;
        }
    }

    let episode_id = request.episode_id.unwrap_or(0);
    let multiplier = request.multiplication.unwrap_or(1).max(1);

    let game_data = configs::get();
    let episode_cfg = game_data
        .episode
        .get(episode_id)
        .ok_or(AppError::InvalidRequest)?;
    let chapter_id = request.chapter_id.unwrap_or(episode_cfg.chapter_id);
    if chapter_id == crate::rouge::fight::ROUGE_CHAPTER_ID
        && !crate::rouge::fight::can_start(ctx.state.db, player_id, episode_id).await?
    {
        return Err(AppError::InvalidRequest);
    }
    if !dungeon::can_start_episode(ctx.state.db, player_id, chapter_id, episode_id).await? {
        return Err(AppError::InvalidRequest);
    }

    let weekwalk_context = if logic::weekwalk::is_weekwalk_episode(episode_cfg) {
        Some(ctx.player()?.weekwalk.selected_battle()?)
    } else {
        None
    };
    let mut weekwalk_v2_context = if episode_id == logic::exploration::weekwalk_v2::EPISODE_ID {
        Some(
            logic::exploration::weekwalk_v2::select_battle(
                ctx.state.db,
                player_id,
                request.params.as_deref(),
            )
            .await?,
        )
    } else {
        None
    };
    let battle_id = match (weekwalk_context, weekwalk_v2_context.as_ref()) {
        (Some(context), _) => context.battle_id,
        (_, Some(context)) => context.battle_id,
        (None, None) => dungeon::episode_battle_id(ctx.state.db, player_id, episode_cfg).await?,
    };
    if battle_id == 0 {
        // An exploration episode can contain several encounters. Its zero
        // configured battle ID does not make it a battleless story clear.
        if game_data
            .explore_scene
            .iter()
            .any(|scene| scene.episode_id == episode_id)
        {
            return Err(AppError::InvalidRequest);
        }
        let settlement = dungeon::settle_battleless(
            ctx.state.db,
            player_id,
            chapter_id,
            episode_id,
            dungeon::DungeonCompletion {
                star: 1,
                total_round: 0,
                multiplier,
                fight_group: None,
            },
            &Default::default(),
        )
        .await?;
        push::send_cost_pushes(
            ctx,
            player_id,
            settlement.cost.item_ids,
            settlement.cost.currency_ids,
        )
        .await?;
        ctx.player_mut()?.battle.clear_pending_record();
        send_completed_dungeon(ctx, player_id, chapter_id, episode_id, settlement.dungeon).await?;

        return ctx
            .send_reply(
                CmdId::StartDungeonCmd,
                StartDungeonReply {
                    fight: None,
                    round: None,
                },
                0,
                req.up_tag,
            )
            .await;
    }

    let mut active =
        ActiveBattle::prepare(ctx.state.db, player_id, episode_id, battle_id, request).await?;
    active.weekwalk_context = weekwalk_context;
    if let Some(context) = weekwalk_v2_context.as_mut() {
        let (fight, _) = active.runtime.reconnect_state();
        let heroes = fight
            .attacker
            .iter()
            .flat_map(|team| team.entitys.iter().chain(&team.sub_entitys))
            .filter_map(|entity| entity.model_id)
            .collect();
        logic::exploration::weekwalk_v2::set_heroes(ctx.state.db, player_id, context, heroes)
            .await?;
    }
    active.weekwalk_v2_context = weekwalk_v2_context;
    let cost = active
        .activate(
            ctx.state.db,
            player_id,
            &dungeon::episode_cost(episode_cfg, multiplier),
        )
        .await?;
    ctx.player_mut()?.battle.start_active(active);
    if weekwalk_context.is_some() {
        ctx.player_mut()?.weekwalk.clear_selection();
    }

    push::send_cost_pushes(ctx, player_id, cost.item_ids, cost.currency_ids).await?;
    if chapter_id == crate::rouge::fight::ROUGE_CHAPTER_ID {
        send_rouge_economy(ctx, true).await?;
    }
    send_active_battle_start(ctx, req.up_tag).await
}

pub async fn on_reconnect_fight(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    ReconnectFightRequest::decode(&req.data[..])?;
    let db = ctx.state.db;
    ctx.player_mut()?
        .battle
        .discard_retired_rouge(db, player_id)
        .await?;
    if ctx.player()?.battle.has_active() {
        ctx.player()?.battle.refresh_advisor();
    } else {
        match dungeon::restore_active_fight(ctx.state.db, player_id).await? {
            dungeon::ActiveFightRestore::Missing => {}
            dungeon::ActiveFightRestore::Active(active) => {
                ctx.player_mut()?.battle.restore_active(*active);
            }
            dungeon::ActiveFightRestore::Refunded(refund) => {
                send_refund(ctx, player_id, *refund).await?;
            }
        }
    }
    // At login there is no Boss Rush detail view for a restored result to return to.
    // Settle a committed final round once and let the normal login flow continue.
    if let Some(active) = ctx.player()?.battle.finished_boss_rush().cloned() {
        if active.is_victory() {
            let settlement = settle_dungeon_victory(ctx, player_id, &active).await?;
            notify_completed_dungeon(
                ctx,
                player_id,
                active.chapter_id,
                active.episode_id,
                settlement,
                false,
            )
            .await?;
        } else {
            let refund = dungeon::settle_failed(ctx.state.db, player_id, &active, true).await?;
            ctx.player_mut()?.battle.clear_active();
            send_refund(ctx, player_id, refund).await?;
        }
        capture::finish(&active, false);
        tracing::info!(
            episode_id = active.episode_id,
            score = dungeon::act128_score_for_progress(&active),
            "Settled finished Boss Rush battle on reconnect"
        );
    }
    let reply = ctx.player()?.battle.reconnect_reply();
    // A fresh login enters the battle directly, without the activity view's info request.
    if let Some(route) = reply
        .fight
        .as_ref()
        .and_then(|fight| configs::get().activity128_battle(fight.episode_id?, fight.battle_id?))
        .filter(|route| route.activity_id == 13919)
    {
        let info = ctx
            .player()?
            .activity
            .act128_info(db, Some(route.activity_id))
            .await?;
        ctx.notify(CmdId::Get128InfosCmd, info).await?;
    }
    ctx.send_reply(CmdId::ReconnectFightCmd, reply, 0, req.up_tag)
        .await?;
    if let Some(cards) = ctx.player()?.battle.reconnect_cards() {
        ctx.notify(CmdId::CardInfoPushCmd, cards).await?;
    }
    Ok(())
}

async fn send_active_battle_start(ctx: &mut ConnectionContext, up_tag: u8) -> Result<(), AppError> {
    let (reply, cards) = ctx.player()?.battle.start_payload()?;
    ctx.send_reply(CmdId::StartDungeonCmd, reply, 0, up_tag)
        .await?;
    ctx.notify(CmdId::CardInfoPushCmd, cards).await
}

pub async fn on_instruction_dungeon_info(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    InstructionDungeonInfoRequest::decode(&req.data[..])?;
    let reply = dungeon::instruction_dungeon_info(ctx.state.db, player_id).await?;

    ctx.send_reply(
        CmdId::DungeonInstructionDungeonInfoCmd,
        reply,
        0,
        req.up_tag,
    )
    .await
}

pub async fn on_instruction_dungeon_open(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    let msg = InstructionDungeonOpenRequest::decode(&req.data[..])?;
    let (reply, changed) =
        dungeon::instruction_dungeon_open(ctx.state.db, player_id, msg.open_id).await?;

    if changed {
        push::send_instruction_dungeon_info(ctx, player_id).await?;
    }
    ctx.send_reply(CmdId::InstructionDungeonOpenCmd, reply, 0, req.up_tag)
        .await
}

pub async fn on_instruction_dungeon_reward(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    let msg = InstructionDungeonRewardRequest::decode(&req.data[..])?;
    let claim = dungeon::instruction_dungeon_reward(
        ctx.state.db,
        player_id,
        msg.topic_id.unwrap_or_default(),
    )
    .await?;

    push::send_applied_reward_pushes(ctx, player_id, claim.rewards, claim.material_changes, None)
        .await?;
    push::send_instruction_dungeon_info(ctx, player_id).await?;
    ctx.send_reply(
        CmdId::InstructionDungeonRewardCmd,
        claim.reply,
        0,
        req.up_tag,
    )
    .await
}

pub async fn on_instruction_dungeon_final_reward(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    InstructionDungeonFinalRewardRequest::decode(&req.data[..])?;
    let claim = dungeon::instruction_dungeon_final_reward(ctx.state.db, player_id).await?;

    push::send_applied_reward_pushes(ctx, player_id, claim.rewards, claim.material_changes, None)
        .await?;
    push::send_instruction_dungeon_info(ctx, player_id).await?;
    ctx.send_reply(
        CmdId::InstructionDungeonFinalRewardCmd,
        claim.reply,
        0,
        req.up_tag,
    )
    .await
}

struct RoundTimings {
    queue_ms: u64,
    input_ms: u64,
    simulation_ms: u64,
    replay_ms: u64,
    compression_ms: u64,
    calculation_ms: u64,
}

pub async fn on_begin_round(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    use std::time::Instant;

    let started = Instant::now();
    let player_id = ctx.player()?.id;
    let request = BeginRoundRequest::decode(&req.data[..])?;
    let active = ctx
        .player()?
        .battle
        .active_snapshot()
        .ok_or(AppError::InvalidRequest)?;
    let snapshot_ms = started.elapsed().as_millis() as u64;
    let episode_id = active.episode_id;
    let round = active.current_round();
    let queued = Instant::now();
    // Work on the snapshot only. This session still awaits the same command
    // before publishing its result or dispatching another battle operation.
    let (active, reply, replay_record, timings) = tokio::task::spawn_blocking(move || {
        let input = Instant::now();
        let attempt_id = capture::round_input(&active, &request);
        let simulation = Instant::now();
        let (active, reply) = active.advance_round_candidate(request)?;
        let replay = Instant::now();
        let record = capture::round_result(&active, attempt_id, round, reply.round.as_ref());
        let compression = Instant::now();
        let reply = compress_round_steps(reply)?;
        let finished = Instant::now();
        let timings = RoundTimings {
            queue_ms: input.duration_since(queued).as_millis() as u64,
            input_ms: simulation.duration_since(input).as_millis() as u64,
            simulation_ms: replay.duration_since(simulation).as_millis() as u64,
            replay_ms: compression.duration_since(replay).as_millis() as u64,
            compression_ms: finished.duration_since(compression).as_millis() as u64,
            calculation_ms: finished.duration_since(simulation).as_millis() as u64,
        };
        Ok::<_, AppError>((active, reply, record, timings))
    })
    .await
    .map_err(|error| AppError::Custom(format!("Battle round worker failed: {error}")))??;
    let commit_started = Instant::now();
    let pool = ctx.state.db;
    ctx.player_mut()?
        .battle
        .commit_active(pool, player_id, active)
        .await?;
    capture::write(replay_record);

    tracing::info!(
        episode_id,
        round,
        finished = reply.round.as_ref().and_then(|value| value.is_finish),
        snapshot_ms,
        queue_ms = timings.queue_ms,
        input_ms = timings.input_ms,
        simulation_ms = timings.simulation_ms,
        replay_ms = timings.replay_ms,
        compression_ms = timings.compression_ms,
        calculation_ms = timings.calculation_ms,
        commit_ms = commit_started.elapsed().as_millis() as u64,
        elapsed_ms = started.elapsed().as_millis() as u64,
        step_count = reply.round.as_ref().and_then(|value| value.total_step),
        compressed_bytes = reply
            .round
            .as_ref()
            .and_then(|value| value.fight_step_bytes.as_ref())
            .map(Vec::len),
        "Battle round processing time"
    );

    ctx.send_reply(CmdId::BeginRoundCmd, reply, 0, req.up_tag)
        .await
}

pub async fn on_auto_round(ctx: &mut ConnectionContext, req: ClientPacket) -> Result<(), AppError> {
    let msg = AutoRoundRequest::decode(&req.data[..])?;
    let active = ctx
        .player()?
        .battle
        .active_snapshot()
        .ok_or(AppError::InvalidRequest)?;
    let episode_id = active.episode_id;
    let round = active.current_round();
    let started = std::time::Instant::now();
    let reply = tokio::task::spawn_blocking(move || active.plan_auto_round(&msg))
        .await
        .map_err(|error| AppError::Custom(format!("Auto-round planning failed: {error}")))?;
    tracing::info!(
        episode_id,
        round,
        elapsed_ms = started.elapsed().as_millis() as u64,
        "Auto-round planning time"
    );

    ctx.send_reply(CmdId::AutoRoundCmd, reply, 0, req.up_tag)
        .await
}

pub async fn on_enter_qte_round(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    sonettobuf::EnterQteRoundRequest::decode(&req.data[..])?;
    let player_id = ctx.player()?.id;
    let mut active = ctx
        .player()?
        .battle
        .active_snapshot()
        .ok_or(AppError::InvalidRequest)?;
    let (active, mut reply, replay_record) = tokio::task::spawn_blocking(move || {
        let reply = active.enter_qte_round()?;
        let record = capture::qte_round(&active, None, reply.round.as_ref());
        Ok::<_, AppError>((active, reply, record))
    })
    .await
    .map_err(|error| AppError::Custom(format!("QTE entry worker failed: {error}")))??;
    reply.round = compress_round_steps(sonettobuf::BeginRoundReply { round: reply.round })?.round;
    let pool = ctx.state.db;
    ctx.player_mut()?
        .battle
        .commit_active(pool, player_id, active)
        .await?;
    capture::write(replay_record);
    ctx.send_reply(CmdId::EnterQteRoundCmd, reply, 0, req.up_tag)
        .await
}

pub async fn on_use_qte_skill(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let message = sonettobuf::UseQteSkillRequest::decode(&req.data[..])?;
    let player_id = ctx.player()?.id;
    let mut active = ctx
        .player()?
        .battle
        .active_snapshot()
        .ok_or(AppError::InvalidRequest)?;
    let (active, mut reply, replay_record) = tokio::task::spawn_blocking(move || {
        let reply = active.use_qte_skill(message.clone())?;
        let record = capture::qte_round(&active, Some(&message), reply.round.as_ref());
        Ok::<_, AppError>((active, reply, record))
    })
    .await
    .map_err(|error| AppError::Custom(format!("QTE skill worker failed: {error}")))??;
    reply.round = compress_round_steps(sonettobuf::BeginRoundReply { round: reply.round })?.round;
    let pool = ctx.state.db;
    ctx.player_mut()?
        .battle
        .commit_active(pool, player_id, active)
        .await?;
    capture::write(replay_record);
    ctx.send_reply(CmdId::UseQteSkillCmd, reply, 0, req.up_tag)
        .await
}

pub async fn on_fight_end_fight(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    let msg = EndFightRequest::decode(&req.data[..])?;
    let active = ctx.player()?.battle.active_snapshot();
    let end = active.as_ref().map(|active| {
        if msg.is_abort.unwrap_or(false) {
            dungeon::abort_end_fight(active)
        } else {
            dungeon::completed_end_fight(active)
        }
    });

    let mut compose_push = None;
    let mut tower_settlement = None;
    let mut tower_failed_push = None;
    let mut rouge_push = None;
    let mut rouge_map_push = None;
    let mut rouge_end_dungeon = None;
    let mut rouge_items_before = None;
    let mut dungeon_settlement = None;
    let mut refund_settlement = None;
    let mut act128_score_updates = None;
    let mut act229_finish = None;
    let mut weekwalk_loss = None;
    if let Some(active) = active.as_ref() {
        let is_abort = msg.is_abort.unwrap_or(false);
        let compose_handled = tower_compose::matches_battle(active);
        let rouge_handled = crate::rouge::fight::matches_battle(active);
        let won = active.is_victory();
        let act229_star = if !is_abort && won && active.act229_context.is_some() {
            Some(active.star()?)
        } else {
            None
        };

        if is_abort && rouge_handled {
            crate::rouge::fight::abort_active(ctx.state.db, player_id, active).await?;
        } else if !is_abort && rouge_handled {
            rouge_items_before = Some(super::rouge::snapshot_run_items(ctx, 1).await?);
            let settlement =
                crate::rouge::fight::settle_active(ctx.state.db, player_id, active).await?;
            rouge_end_dungeon = Some(crate::rouge::fight::dungeon_result_metadata(
                active,
                settlement.result.is_win == Some(true),
            ));
            rouge_push = Some(settlement.result);
            rouge_map_push = Some(sonettobuf::RougeLayerMapInfoPush {
                season: Some(1),
                map: Some(settlement.map),
            });
            ctx.player_mut()?.battle.complete_active(None);
        } else if active.weekwalk_v2_context.is_some() {
            settle_weekwalk_v2(ctx, active, is_abort).await?;
        } else if !is_abort && won && active.weekwalk_context.is_some() {
            settle_weekwalk_victory(ctx, active).await?;
        } else if !is_abort && won && tower::is_permanent_battle(active) {
            tower_settlement =
                Some(tower::settle_permanent_victory(ctx.state.db, player_id, active).await?);
        } else if !is_abort && won && tower::is_boss_teach(active) {
            tower_settlement = Some(
                tower::settle_boss_teach(
                    ctx.state.db,
                    player_id,
                    active,
                    active.tower_id.ok_or(AppError::InvalidRequest)?,
                    active.fight_id.ok_or(AppError::InvalidRequest)?,
                )
                .await?,
            );
        } else if !is_abort && won && tower::is_boss_challenge(active) {
            tower_settlement =
                Some(tower::settle_boss_challenge_victory(ctx.state.db, player_id, active).await?);
        } else if !is_abort
            && won
            && (compose_handled || (active.tower_type.is_none() && active.act229_context.is_none()))
        {
            let mut settlement = settle_dungeon_victory(ctx, player_id, active).await?;
            compose_push = settlement.compose_push.take();
            dungeon_settlement = Some((settlement, active.chapter_id, active.episode_id));
        } else if is_abort || !won {
            if !is_abort && active.weekwalk_context.is_some() {
                weekwalk_loss = Some(weekwalk_dungeon_result(active, 0));
            }
            act128_score_updates =
                dungeon::act128_score_dungeon_updates(ctx.state.db, player_id, active).await?;
            let mut settlement = if is_abort {
                dungeon::settle_refund(ctx.state.db, player_id, active, false).await?
            } else {
                dungeon::settle_failed(ctx.state.db, player_id, active, true).await?
            };
            compose_push = settlement.compose_push.take();
            refund_settlement = Some(settlement);
            if tower::is_permanent_battle(active)
                || tower::is_boss_teach(active)
                || tower::is_boss_challenge(active)
            {
                tower_failed_push =
                    tower::abort_finish_push(ctx.state.db, player_id, active).await?;
            }
        } else if let Some(fight_id) = active.fight_id {
            dungeon::finish_fight_instance(ctx.state.db, player_id, fight_id).await?;
        }

        if let (Some(context), Some(star)) = (active.act229_context, act229_star) {
            act229_finish = Some(
                ctx.player()?
                    .activity
                    .finish_act229_battle(
                        ctx.state.db,
                        context.activity_id,
                        context.stage_id,
                        active.current_round(),
                        star,
                        &active.act229_heroes(),
                    )
                    .await?,
            );
        }
        ctx.player_mut()?.battle.clear_active();
        capture::finish(active, is_abort);
    }
    if let Some(settle) = compose_push {
        ctx.notify(CmdId::TowerComposeFightSettlePushCmd, settle)
            .await?;
    }
    if let Some(settlement) = tower_settlement {
        send_tower_settlement(ctx, player_id, settlement).await?;
    }
    if let Some(finish) = tower_failed_push {
        ctx.notify(CmdId::TowerBattleFinishPushCmd, finish).await?;
        if let Some(active) = active
            .as_ref()
            .filter(|active| tower::is_boss_challenge(active))
        {
            ctx.notify(
                CmdId::DungeonEndDungeonPushCmd,
                tower::failed_boss_result(active),
            )
            .await?;
        }
    }
    if let Some(push) = rouge_push {
        let won = push.is_win == Some(true);
        ctx.notify(CmdId::RougeFightResultPushCmd, push).await?;
        if won {
            send_rouge_economy(ctx, false).await?;
            if let Some(before) = &rouge_items_before {
                super::rouge::notify_new_map_items(ctx, 1, before, &[]).await?;
            }
        }
    }
    if let Some(push) = rouge_map_push {
        ctx.notify(CmdId::RougeLayerMapInfoPushCmd, push).await?;
    }
    if let Some(push) = rouge_end_dungeon {
        ctx.notify(CmdId::DungeonEndDungeonPushCmd, push).await?;
    }
    if let Some((settlement, chapter_id, episode_id)) = dungeon_settlement {
        send_completed_dungeon(ctx, player_id, chapter_id, episode_id, settlement).await?;
    }
    if let Some(settlement) = refund_settlement {
        send_refund(ctx, player_id, settlement).await?;
    }
    if let Some((dungeon_update, end_dungeon)) = act128_score_updates {
        ctx.notify(CmdId::DungeonUpdatePushCmd, dungeon_update)
            .await?;
        ctx.notify(CmdId::DungeonEndDungeonPushCmd, end_dungeon)
            .await?;
    }
    if let Some(finish) = act229_finish {
        let db = ctx.state.db;
        let tasks = ctx
            .player_mut()?
            .tasks
            .act229_tasks(db, finish.activity_id.ok_or(AppError::InvalidRequest)?)
            .await?;
        task_events::notify_tasks(ctx, tasks).await?;
        ctx.notify(CmdId::Act229BattleFinishPushCmd, finish).await?;
    }
    if let Some(result) = weekwalk_loss {
        ctx.notify(CmdId::DungeonEndDungeonPushCmd, result).await?;
    }
    if let Some(end) = end {
        push::send_end_fight_push(ctx, end).await?;
    }
    ctx.send_reply(CmdId::FightEndFightCmd, EndFightReply {}, 0, req.up_tag)
        .await
}

pub async fn on_get_fight_record_group(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    let request = GetFightRecordGroupRequest::decode(&req.data[..])?;
    let fight_group = dungeon::load_dungeon_record(
        ctx.state.db,
        player_id,
        request.episode_id.unwrap_or_default(),
    )
    .await?;

    ctx.send_reply(
        CmdId::GetFightRecordGroupCmd,
        GetFightRecordGroupReply { fight_group },
        0,
        req.up_tag,
    )
    .await
}

pub async fn on_get_fight_oper(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    GetFightOperRequest::decode(&req.data[..])?;
    let episode_id = ctx.player()?.battle.replay_episode_id()?;
    let oper_records =
        dungeon::load_dungeon_record_operations(ctx.state.db, player_id, episode_id).await?;

    ctx.send_reply(
        CmdId::GetFightOperCmd,
        GetFightOperReply { oper_records },
        0,
        req.up_tag,
    )
    .await
}

pub async fn on_dungeon_end_dungeon(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    let msg = EndDungeonRequest::decode(&req.data[..])?;
    let active = ctx.player()?.battle.active_snapshot();

    if let Some(active) = active.as_ref() {
        if active.weekwalk_v2_context.is_some() {
            let abort = msg.is_abort.unwrap_or(false);
            settle_weekwalk_v2(ctx, active, abort).await?;
            push::send_end_fight_push(
                ctx,
                if abort {
                    dungeon::abort_end_fight(active)
                } else {
                    dungeon::completed_end_fight(active)
                },
            )
            .await?;
        } else if msg.is_abort.unwrap_or(false) && crate::rouge::fight::matches_battle(active) {
            crate::rouge::fight::abort_active(ctx.state.db, player_id, active).await?;
            ctx.player_mut()?.battle.clear_active();
            push::send_end_fight_push(ctx, dungeon::abort_end_fight(active)).await?;
        } else if msg.is_abort.unwrap_or(false) && active.weekwalk_context.is_some() {
            let refund = dungeon::settle_refund(ctx.state.db, player_id, active, false).await?;
            ctx.player_mut()?.battle.clear_active();
            send_refund(ctx, player_id, refund).await?;
            push::send_end_fight_push(ctx, dungeon::abort_end_fight(active)).await?;
        } else if msg.is_abort.unwrap_or(false) {
            let tower_push = tower::abort_finish_push(ctx.state.db, player_id, active).await?;
            let (dungeon_update, end_dungeon) =
                match dungeon::act128_score_dungeon_updates(ctx.state.db, player_id, active).await?
                {
                    Some(updates) => updates,
                    None => dungeon::abort_dungeon_updates(ctx.state.db, player_id, active).await?,
                };
            let refund = dungeon::settle_refund(ctx.state.db, player_id, active, false).await?;
            ctx.player_mut()?.battle.clear_active();
            send_refund(ctx, player_id, refund).await?;
            if let Some(tower_push) = tower_push {
                ctx.notify(CmdId::TowerBattleFinishPushCmd, tower_push)
                    .await?;
            }
            push::send_instruction_dungeon_info(ctx, player_id).await?;
            ctx.notify(CmdId::DungeonUpdatePushCmd, dungeon_update)
                .await?;
            ctx.notify(CmdId::DungeonEndDungeonPushCmd, end_dungeon)
                .await?;
            push::send_end_fight_push(ctx, dungeon::abort_end_fight(active)).await?;
        } else if crate::rouge::fight::matches_battle(active) {
            let before_items = super::rouge::snapshot_run_items(ctx, 1).await?;
            let settlement =
                crate::rouge::fight::settle_active(ctx.state.db, player_id, active).await?;
            ctx.player_mut()?.battle.complete_active(None);
            let won = settlement.result.is_win == Some(true);
            ctx.notify(CmdId::RougeFightResultPushCmd, settlement.result)
                .await?;
            if won {
                send_rouge_economy(ctx, false).await?;
                super::rouge::notify_new_map_items(ctx, 1, &before_items, &[]).await?;
            }
            ctx.notify(
                CmdId::RougeLayerMapInfoPushCmd,
                sonettobuf::RougeLayerMapInfoPush {
                    season: Some(1),
                    map: Some(settlement.map),
                },
            )
            .await?;
            ctx.notify(
                CmdId::DungeonEndDungeonPushCmd,
                crate::rouge::fight::dungeon_result_metadata(active, won),
            )
            .await?;
        } else if active.is_victory() && tower::is_permanent_battle(active) {
            let settlement =
                tower::settle_permanent_victory(ctx.state.db, player_id, active).await?;
            ctx.player_mut()?.battle.clear_active();
            send_tower_settlement(ctx, player_id, settlement).await?;
            push::send_end_fight_push(ctx, dungeon::completed_end_fight(active)).await?;
        } else if active.is_victory() && tower::is_boss_teach(active) {
            let settlement = tower::settle_boss_teach(
                ctx.state.db,
                player_id,
                active,
                active.tower_id.ok_or(AppError::InvalidRequest)?,
                active.fight_id.ok_or(AppError::InvalidRequest)?,
            )
            .await?;
            ctx.player_mut()?.battle.clear_active();
            send_tower_settlement(ctx, player_id, settlement).await?;
            push::send_end_fight_push(ctx, dungeon::completed_end_fight(active)).await?;
        } else if active.is_victory() && tower::is_boss_challenge(active) {
            let settlement =
                tower::settle_boss_challenge_victory(ctx.state.db, player_id, active).await?;
            ctx.player_mut()?.battle.clear_active();
            send_tower_settlement(ctx, player_id, settlement).await?;
            push::send_end_fight_push(ctx, dungeon::completed_end_fight(active)).await?;
        } else if active.is_victory() && active.weekwalk_context.is_some() {
            settle_weekwalk_victory(ctx, active).await?;
            push::send_end_fight_push(ctx, dungeon::completed_end_fight(active)).await?;
        } else if active.is_victory() {
            let mut settlement = settle_dungeon_victory(ctx, player_id, active).await?;
            if let Some(compose) = settlement.compose_push.take() {
                ctx.notify(CmdId::TowerComposeFightSettlePushCmd, compose)
                    .await?;
            }
            send_completed_dungeon(
                ctx,
                player_id,
                active.chapter_id,
                active.episode_id,
                settlement,
            )
            .await?;
        } else {
            let score_updates =
                dungeon::act128_score_dungeon_updates(ctx.state.db, player_id, active).await?;
            let mut refund = dungeon::settle_failed(ctx.state.db, player_id, active, true).await?;
            ctx.player_mut()?.battle.clear_active();
            if let Some(compose) = refund.compose_push.take() {
                ctx.notify(CmdId::TowerComposeFightSettlePushCmd, compose)
                    .await?;
            }
            send_refund(ctx, player_id, refund).await?;
            if tower::is_boss_challenge(active) {
                if let Some(finish) =
                    tower::abort_finish_push(ctx.state.db, player_id, active).await?
                {
                    ctx.notify(CmdId::TowerBattleFinishPushCmd, finish).await?;
                }
                ctx.notify(
                    CmdId::DungeonEndDungeonPushCmd,
                    tower::failed_boss_result(active),
                )
                .await?;
            }
            if let Some((dungeon_update, end_dungeon)) = score_updates {
                ctx.notify(CmdId::DungeonUpdatePushCmd, dungeon_update)
                    .await?;
                ctx.notify(CmdId::DungeonEndDungeonPushCmd, end_dungeon)
                    .await?;
            } else if active.weekwalk_context.is_some() {
                ctx.notify(
                    CmdId::DungeonEndDungeonPushCmd,
                    weekwalk_dungeon_result(active, 0),
                )
                .await?;
            }
            push::send_end_fight_push(ctx, dungeon::completed_end_fight(active)).await?;
        }
    }

    ctx.send_reply(
        CmdId::DungeonEndDungeonCmd,
        EndDungeonReply {},
        0,
        req.up_tag,
    )
    .await?;
    if let Some(active) = active.as_ref() {
        capture::finish(active, msg.is_abort.unwrap_or(false));
        tracing::info!(
            episode_id = active.episode_id,
            round = active.current_round(),
            aborted = msg.is_abort.unwrap_or(false),
            "Sent dungeon settlement and end reply"
        );
    }
    Ok(())
}

async fn send_tower_settlement(
    ctx: &mut ConnectionContext,
    player_id: i64,
    settlement: tower::TowerSettlement,
) -> Result<(), AppError> {
    push::send_dungeon_completion_reward_pushes(ctx, player_id, settlement.rewards).await?;
    ctx.notify(CmdId::TowerBattleFinishPushCmd, settlement.finish)
        .await?;
    ctx.notify(CmdId::DungeonEndDungeonPushCmd, settlement.end_dungeon)
        .await
}

async fn settle_weekwalk_v2(
    ctx: &mut ConnectionContext,
    active: &ActiveBattle,
    abort: bool,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    let context = active
        .weekwalk_v2_context
        .as_ref()
        .ok_or(AppError::InvalidRequest)?;
    let (fight, _) = active.runtime.reconnect_state();
    let cups = if abort {
        vec![]
    } else {
        logic::exploration::weekwalk_v2::earned_cups(context, fight.fight_task_box.as_ref())
    };
    let won = !abort && active.is_victory();
    let statistics = if abort {
        vec![]
    } else {
        active.runtime.weekwalk_statistics()
    };
    let result = logic::exploration::weekwalk_v2::complete_battle(
        ctx.state.db,
        player_id,
        context,
        active.fight_id.ok_or(AppError::InvalidRequest)?,
        won,
        &cups,
        &statistics,
    )
    .await?;
    let info =
        database::db::game::weekwalk_v2::get_weekwalk_v2_info(ctx.state.db, player_id).await?;
    let tasks = database::db::game::tasks::sync_weekwalk_v2_tasks(ctx.state.db, player_id).await?;
    ctx.player_mut()?.tasks.record_updates(&tasks);
    ctx.player_mut()?.battle.clear_active();
    ctx.notify(
        CmdId::WeekwalkVer2InfoUpdatePushCmd,
        sonettobuf::WeekwalkVer2InfoUpdatePush { info: Some(info) },
    )
    .await?;
    if !abort {
        ctx.notify(CmdId::WeekwalkVer2FightSettlePushCmd, result)
            .await?;
    }
    let summary = logic::exploration::weekwalk_v2::settle_info(ctx.state.db, player_id).await?;
    ctx.notify(
        CmdId::WeekwalkVer2SettleInfoUpdatePushCmd,
        sonettobuf::WeekwalkVer2SettleInfoUpdatePush {
            settle_info: Some(summary),
        },
    )
    .await?;
    task_events::notify_tasks(ctx, tasks).await?;
    ctx.notify(
        CmdId::DungeonEndDungeonPushCmd,
        weekwalk_dungeon_result(active, i32::from(won)),
    )
    .await
}

async fn settle_weekwalk_victory(
    ctx: &mut ConnectionContext,
    active: &ActiveBattle,
) -> Result<(), AppError> {
    let context = active.weekwalk_context.ok_or(AppError::InvalidRequest)?;
    let fight_id = active.fight_id.ok_or(AppError::InvalidRequest)?;
    let star = active.star()?;
    let (update, tasks) = ctx
        .player()?
        .weekwalk
        .complete_battle(ctx.state.db, context, star, fight_id)
        .await?;
    ctx.player_mut()?.tasks.record_updates(&tasks);
    ctx.player_mut()?.battle.clear_active();
    ctx.notify(CmdId::WeekwalkInfoUpdatePushCmd, update).await?;
    task_events::notify_tasks(ctx, tasks).await?;
    ctx.notify(
        CmdId::DungeonEndDungeonPushCmd,
        weekwalk_dungeon_result(active, star),
    )
    .await
}

fn weekwalk_dungeon_result(active: &ActiveBattle, star: i32) -> EndDungeonPush {
    EndDungeonPush {
        chapter_id: Some(active.chapter_id),
        episode_id: Some(active.episode_id),
        player_exp: Some(0),
        star: Some(star),
        update_dungeon_record: Some(false),
        can_update_dungeon_record: Some(false),
        old_record_round: Some(0),
        new_record_round: Some(0),
        first_pass: Some(false),
        extra_str: Some(String::new()),
        assist_user_id: Some(0),
        total_round: Some(active.current_round()),
        ..Default::default()
    }
}

pub async fn on_cover_dungeon_record(
    ctx: &mut ConnectionContext,
    req: ClientPacket,
) -> Result<(), AppError> {
    let player_id = ctx.player()?.id;
    let request = CoverDungeonRecordRequest::decode(&req.data[..])?;
    let pending = ctx.player_mut()?.battle.take_pending_record();
    let is_cover = dungeon::cover_dungeon_record(
        ctx.state.db,
        player_id,
        pending,
        request.is_cover.unwrap_or(false),
    )
    .await?;

    ctx.send_reply(
        CmdId::CoverDungeonRecordCmd,
        CoverDungeonRecordReply {
            is_cover: Some(is_cover),
        },
        0,
        req.up_tag,
    )
    .await
}

async fn send_rouge_economy(
    ctx: &mut ConnectionContext,
    include_map: bool,
) -> Result<(), AppError> {
    let mut info = ctx
        .player()?
        .rouge
        .original_info(ctx.state.db, 1)
        .await?
        .rouge_info
        .ok_or(AppError::InvalidRequest)?;
    // During settlement a separate RougeLayerMapInfoPush carries the map.
    // Sending it here too makes the client process the same interaction twice.
    if !include_map {
        info.map_info = None;
    }
    ctx.notify(
        CmdId::RougeInfoPushCmd,
        sonettobuf::RougeInfoPush {
            rouge_info: Some(info.clone()),
        },
    )
    .await?;
    ctx.notify(
        CmdId::RougeUpdateCoinPushCmd,
        sonettobuf::RougeUpdateCoinPush {
            season: Some(1),
            coin: info.coin,
        },
    )
    .await?;
    ctx.notify(
        CmdId::RougeUpdatePowerPushCmd,
        sonettobuf::RougeUpdatePowerPush {
            season: Some(1),
            power: info.power,
            power_limit: info.power_limit,
        },
    )
    .await?;
    ctx.notify(
        CmdId::RougeUpdateTeamExpAndLevelPushCmd,
        sonettobuf::RougeUpdateTeamExpAndLevelPush {
            season: Some(1),
            team_level: info.team_level,
            team_exp: info.team_exp,
            team_size: info.team_size,
        },
    )
    .await
}

async fn settle_dungeon_victory(
    ctx: &mut ConnectionContext,
    player_id: i64,
    active: &ActiveBattle,
) -> Result<dungeon::DungeonSettlement, AppError> {
    let star = active.star()?;
    let round = active.current_round();
    let record = dungeon::prepare_dungeon_record(ctx.state.db, player_id, active, round).await?;
    let settlement = dungeon::settle_active(
        ctx.state.db,
        player_id,
        active,
        dungeon::DungeonCompletion {
            star,
            total_round: round,
            multiplier: active.multiplication.unwrap_or(1).max(1),
            fight_group: active.fight_group.as_ref(),
        },
        &record,
    )
    .await?;
    ctx.player_mut()?.battle.complete_active(record.pending);
    Ok(settlement)
}

async fn send_dungeon_settlement(
    ctx: &mut ConnectionContext,
    player_id: i64,
    settlement: dungeon::DungeonSettlement,
    show_result: bool,
) -> Result<(), AppError> {
    task_events::notify_tasks(ctx, settlement.tasks).await?;
    push::send_hero_update_push(ctx, player_id, settlement.hero_ids).await?;
    if !settlement.open_infos.is_empty() {
        ctx.notify(
            CmdId::UpdateOpenPushCmd,
            UpdateOpenPush {
                open_infos: settlement.open_infos,
            },
        )
        .await?;
    }
    push::send_dungeon_completion_reward_pushes(ctx, player_id, settlement.rewards).await?;
    if let Some(value) = settlement.reward_point {
        ctx.notify(
            CmdId::RewardPointUpdatePushCmd,
            RewardPointUpdatePush {
                chapter_id: Some(0),
                value: Some(value),
            },
        )
        .await?;
    }
    for update in settlement.fairy_tale_updates {
        ctx.notify(CmdId::DungeonUpdatePushCmd, update).await?;
    }
    push::send_dungeon_map_progression(ctx, player_id).await?;
    push::send_instruction_dungeon_progression(ctx, player_id).await?;
    ctx.notify(CmdId::DungeonUpdatePushCmd, settlement.dungeon_update)
        .await?;
    if show_result {
        ctx.notify(CmdId::DungeonEndDungeonPushCmd, settlement.end_dungeon)
            .await?;
    }
    Ok(())
}

pub(crate) async fn send_completed_dungeon(
    ctx: &mut ConnectionContext,
    player_id: i64,
    chapter_id: i32,
    episode_id: i32,
    settlement: dungeon::DungeonSettlement,
) -> Result<(), AppError> {
    notify_completed_dungeon(ctx, player_id, chapter_id, episode_id, settlement, true).await
}

async fn notify_completed_dungeon(
    ctx: &mut ConnectionContext,
    player_id: i64,
    chapter_id: i32,
    episode_id: i32,
    settlement: dungeon::DungeonSettlement,
    show_result: bool,
) -> Result<(), AppError> {
    if logic::teaching::is_teaching_episode(episode_id) {
        let info = logic::teaching::snapshot(ctx.state.db, player_id).await?;
        ctx.notify(
            CmdId::TeachingUpdateInfoPushCmd,
            TeachingUpdateInfoPush {
                teaching_info: Some(info),
            },
        )
        .await?;
    }
    notify_dungeon_pass_tasks(ctx, player_id, chapter_id, settlement.kill_count).await?;
    send_dungeon_settlement(ctx, player_id, settlement, show_result).await?;
    task_events::notify(ctx, player_id, TaskEvent::EpisodeFinish { episode_id }).await
}

async fn notify_dungeon_pass_tasks(
    ctx: &mut ConnectionContext,
    player_id: i64,
    chapter_id: i32,
    kill_count: i32,
) -> Result<(), AppError> {
    for chapter_type in dungeon::dungeon_pass_types(chapter_id) {
        task_events::notify(
            ctx,
            player_id,
            TaskEvent::DungeonPass {
                chapter_type,
                count: 1,
            },
        )
        .await?;
    }
    task_events::notify(
        ctx,
        player_id,
        TaskEvent::DoneCount {
            name: "DungeonPass",
            count: 1,
        },
    )
    .await?;
    if kill_count > 0 {
        task_events::notify(
            ctx,
            player_id,
            TaskEvent::DoneCount {
                name: "KillEnemy",
                count: kill_count,
            },
        )
        .await?;
    }
    Ok(())
}

async fn send_refund(
    ctx: &mut ConnectionContext,
    player_id: i64,
    settlement: dungeon::RefundSettlement,
) -> Result<(), AppError> {
    task_events::notify_tasks(ctx, settlement.tasks).await?;
    push::send_applied_reward_pushes(ctx, player_id, settlement.rewards, Vec::new(), None).await
}

#[cfg(test)]
mod tests;
