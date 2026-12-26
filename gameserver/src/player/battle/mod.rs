use crate::error::AppError;
use crate::logic::reward::{self, ConsumedRewards, RewardSet};
use common::time::ServerTime;
use database::db::game::{battle, dungeons};
use flate2::{Compression, read::GzEncoder};
use prost::Message;
use serde::{Deserialize, Serialize};
use sonettobuf::{
    Act229HeroNo, AutoRoundReply, AutoRoundRequest, BeginRoundReply, BeginRoundRequest, CardInfo,
    CardInfoPush, FightEntityInfo, FightReason, FightRoundOperRecord, ReconnectFightReply,
    RedealCardInfoPush, ResetRoundReply, StartDungeonReply, StartDungeonRequest,
    UseClothSkillOperRecord, UseClothSkillReply, UseClothSkillRequest, fight_reason,
};
use sqlx::SqlitePool;
use std::{io::Read, sync::Arc};

pub(crate) mod advisor;
pub(crate) mod capture;

#[derive(Clone, Debug, Default)]
pub struct BattleState {
    // Share the immutable committed position with the advisor. Only a new
    // gameplay candidate needs an independent, mutable simulation.
    active: Option<Arc<ActiveBattle>>,
    pending_record: Option<PendingDungeonRecord>,
}

impl BattleState {
    pub fn has_active(&self) -> bool {
        self.active.is_some()
    }

    pub fn saved_start_matches(&self, request: &StartDungeonRequest) -> Option<bool> {
        self.active
            .as_ref()
            .map(|active| crate::dungeon::matches_saved_dungeon_start(active, request))
    }

    pub fn finished_boss_rush(&self) -> Option<&ActiveBattle> {
        self.active.as_deref().filter(|active| {
            active.runtime.is_finished()
                && active.fight_id.is_some()
                && !active.is_replay.unwrap_or(false)
                && config::configs::get()
                    .activity128_battle(active.episode_id, active.battle_id)
                    .is_some()
        })
    }

    pub fn active_snapshot(&self) -> Option<ActiveBattle> {
        self.active.as_deref().cloned()
    }

    pub fn refresh_advisor(&self) {
        if let Some(active) = &self.active {
            advisor::observe(active);
        }
    }

    pub fn restore_active(&mut self, active: ActiveBattle) {
        self.active = Some(Arc::new(active));
        self.refresh_advisor();
    }

    pub async fn commit_active(
        &mut self,
        pool: &SqlitePool,
        player_id: i64,
        active: ActiveBattle,
    ) -> Result<(), AppError> {
        let fight_id = active.fight_id.ok_or(AppError::InvalidRequest)?;
        let checkpoint = active.checkpoint_json()?;
        battle::update_fight_checkpoint(pool, player_id, fight_id, &checkpoint).await?;
        self.restore_active(active);
        Ok(())
    }

    pub fn start_active(&mut self, active: ActiveBattle) {
        self.pending_record = None;
        self.restore_active(active);
    }

    pub fn detach_advisor(&self) {
        advisor::end(self.active.as_ref().and_then(|active| active.fight_id));
    }

    pub fn clear_active(&mut self) {
        self.detach_advisor();
        self.active = None;
    }

    pub async fn discard_retired_rouge(
        &mut self,
        pool: &SqlitePool,
        player_id: i64,
    ) -> Result<(), AppError> {
        let Some(fight_id) = self
            .active
            .as_ref()
            .filter(|active| crate::rouge::fight::matches_battle(active))
            .and_then(|active| active.fight_id)
        else {
            return Ok(());
        };
        if !battle::load_active_fight(pool, player_id)
            .await?
            .is_some_and(|row| row.id == fight_id)
        {
            self.clear_active();
        }
        Ok(())
    }

    pub fn complete_active(&mut self, pending_record: Option<PendingDungeonRecord>) {
        self.pending_record = pending_record;
        self.clear_active();
    }

    pub fn clear_pending_record(&mut self) {
        self.pending_record = None;
    }

    pub fn take_pending_record(&mut self) -> Option<PendingDungeonRecord> {
        self.pending_record.take()
    }

    pub async fn ensure_can_start(
        &self,
        pool: &SqlitePool,
        player_id: i64,
    ) -> Result<(), AppError> {
        if self.active.is_some() || battle::load_active_fight(pool, player_id).await?.is_some() {
            return Err(AppError::InvalidRequest);
        }
        Ok(())
    }

    pub fn entity_info(&self, uid: i64) -> Result<FightEntityInfo, AppError> {
        self.active
            .as_ref()
            .and_then(|active| active.runtime.entity_info(uid))
            .ok_or(AppError::InvalidRequest)
    }

    pub fn card_deck(&self, team_type: i32) -> Result<Vec<CardInfo>, AppError> {
        self.active
            .as_ref()
            .and_then(|active| active.runtime.card_deck(team_type))
            .map(<[_]>::to_vec)
            .ok_or(AppError::InvalidRequest)
    }

    pub fn reset_round(&self) -> Result<ResetRoundReply, AppError> {
        self.active
            .as_ref()
            .map(|_| ResetRoundReply::default())
            .ok_or(AppError::InvalidRequest)
    }

    pub fn start_payload(&self) -> Result<(StartDungeonReply, CardInfoPush), AppError> {
        self.active
            .as_ref()
            .map(|active| (active.start_reply(), active.card_info_push()))
            .ok_or(AppError::InvalidRequest)
    }

    pub fn reconnect_reply(&self) -> ReconnectFightReply {
        self.active
            .as_deref()
            .map(ActiveBattle::reconnect_reply)
            .unwrap_or_default()
    }

    pub fn reconnect_cards(&self) -> Option<CardInfoPush> {
        let active = self.active.as_ref()?;
        let mut cards = active.card_info_push();
        // Opening deal cards can predate several plays and cloth operations.
        cards.deal_card_group.clone_from(&cards.card_group);
        Some(cards)
    }

    pub fn replay_episode_id(&self) -> Result<i32, AppError> {
        self.active
            .as_ref()
            .filter(|active| active.is_replay.unwrap_or(false))
            .map(|active| active.episode_id)
            .ok_or(AppError::InvalidRequest)
    }
}

#[derive(Debug, Clone)]
pub struct PendingDungeonRecord {
    pub episode_id: i32,
    pub round: i32,
    pub record: database::db::game::dungeons::PreparedDungeonRecord,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CommittedRound {
    #[serde(default)]
    tune_after_rituals: bool,
    request: BeginRoundRequest,
    cloth_skill_opers: Vec<UseClothSkillRequest>,
    #[serde(default)]
    merge_generated_cards: Vec<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BattleCheckpoint {
    chapter_id: i32,
    start_request: StartDungeonRequest,
    seed: u64,
    tower_context: Option<crate::logic::battle_setup::tower::BattleContext>,
    act229_context: Option<Act229BattleContext>,
    #[serde(default)]
    weekwalk_context: Option<logic::weekwalk::WeekwalkBattleContext>,
    #[serde(default)]
    weekwalk_v2_context: Option<logic::exploration::weekwalk_v2::BattleContext>,
    #[serde(default)]
    rounds: Vec<CommittedRound>,
    #[serde(default)]
    pending_cloth_skill_opers: Vec<UseClothSkillRequest>,
    #[serde(default)]
    pending_merge_generated_cards: Vec<bool>,
    #[serde(default = "legacy_tuning_default")]
    legacy_tuning: bool,
    #[serde(default)]
    rouge_snapshot: Option<RougeBattleSnapshot>,
}

fn legacy_tuning_default() -> bool {
    true
}

/// Freeze both the engine-only context and the protocol attributes/life used
/// at entry. A later bag change must not alter any part of replayed combat.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct RougeBattleSnapshot {
    #[serde(default)]
    player_level: Option<i32>,
    fight: sonettobuf::Fight,
    ex_attributes: Vec<(i64, sonettobuf::HeroExAttribute)>,
    sp_attributes: Vec<(i64, sonettobuf::HeroSpAttribute)>,
    context: Option<::battle::rouge::RougeContext>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Act229BattleContext {
    pub activity_id: i32,
    pub stage_id: i32,
    #[serde(default)]
    pub skill_id: i32,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
/// Session and persistence wrapper around the authoritative battle simulation.
/// Gameplay semantics stay in `battle`; this type supplies inputs and records server metadata.
pub struct ActiveBattle {
    pub tower_type: Option<i32>,
    pub tower_id: Option<i32>,
    pub layer_id: Option<i32>,
    pub episode_id: i32,
    pub chapter_id: i32,
    pub difficulty: Option<i32>,
    pub talent_plan_id: Option<i32>,
    pub team_level: Option<i32>,
    pub assist_boss_level: Option<i32>,
    pub battle_id: i32,
    pub runtime: ::battle::Battle,
    pub fight_group: Option<sonettobuf::FightGroup>,
    pub fight_id: Option<i64>,
    pub is_replay: Option<bool>,
    pub replay_episode_id: Option<i32>,
    pub multiplication: Option<i32>,
    pub params: Option<String>,
    pub ai_deck: Vec<sonettobuf::CardInfo>,
    pub(crate) seed: u64,
    pub(crate) start_request: Option<StartDungeonRequest>,
    pub(crate) tower_context: Option<crate::logic::battle_setup::tower::BattleContext>,
    pub(crate) act229_context: Option<Act229BattleContext>,
    pub(crate) weekwalk_context: Option<logic::weekwalk::WeekwalkBattleContext>,
    pub(crate) weekwalk_v2_context: Option<logic::exploration::weekwalk_v2::BattleContext>,
    pub(crate) rounds: Vec<CommittedRound>,
    pub(crate) pending_cloth_skill_opers: Vec<UseClothSkillRequest>,
    pub(crate) pending_merge_generated_cards: Vec<bool>,
    pub(crate) legacy_tuning: bool,
    pub(crate) rouge_snapshot: Option<RougeBattleSnapshot>,
    /// Speculative entry state: saved together with the fight instance, never
    /// replayed on reconnect. The old state protects against concurrent edits.
    pub(crate) rouge_entry: Option<(
        database::models::game::rouge::RougeRun,
        database::models::game::rouge::RougeRun,
    )>,
}

#[cfg(test)]
impl Default for ActiveBattle {
    fn default() -> Self {
        Self {
            tower_type: None,
            tower_id: None,
            layer_id: None,
            episode_id: 0,
            chapter_id: 0,
            difficulty: None,
            talent_plan_id: None,
            team_level: None,
            assist_boss_level: None,
            battle_id: 0,
            runtime: ::battle::tooling::into_battle(Default::default()),
            fight_group: None,
            fight_id: None,
            is_replay: None,
            replay_episode_id: None,
            multiplication: None,
            params: None,
            ai_deck: Vec::new(),
            seed: 0,
            start_request: None,
            tower_context: None,
            act229_context: None,
            weekwalk_context: None,
            weekwalk_v2_context: None,
            rounds: Vec::new(),
            pending_cloth_skill_opers: Vec::new(),
            pending_merge_generated_cards: Vec::new(),
            legacy_tuning: false,
            rouge_snapshot: None,
            rouge_entry: None,
        }
    }
}

impl ActiveBattle {
    pub fn is_victory(&self) -> bool {
        self.runtime.outcome() == ::battle::BattleOutcome::Victory
    }

    pub fn current_round(&self) -> i32 {
        self.runtime.current_round()
    }

    pub fn star(&self) -> Result<i32, AppError> {
        crate::dungeon::battle_star(&self.runtime, self.battle_id)
    }

    pub fn plan_auto_round(&self, request: &AutoRoundRequest) -> AutoRoundReply {
        self.runtime.plan_auto_round(request)
    }

    pub fn enter_qte_round(&mut self) -> Result<sonettobuf::EnterQteRoundReply, AppError> {
        let reply = self
            .runtime
            .enter_qte_round()
            .ok_or(AppError::InvalidRequest)?;
        // Keep control requests in their original order alongside cloth operations,
        // so checkpoints can replay a phase between two ordinary card rounds.
        self.pending_merge_generated_cards
            .resize(self.pending_cloth_skill_opers.len(), false);
        self.pending_merge_generated_cards.push(false);
        self.pending_cloth_skill_opers.push(UseClothSkillRequest {
            r#type: Some(12),
            ..Default::default()
        });
        Ok(reply)
    }

    pub fn use_qte_skill(
        &mut self,
        request: sonettobuf::UseQteSkillRequest,
    ) -> Result<sonettobuf::UseQteSkillReply, AppError> {
        let reply = self
            .runtime
            .use_qte_skill(request)
            .ok_or(AppError::InvalidRequest)?;
        self.pending_merge_generated_cards
            .resize(self.pending_cloth_skill_opers.len(), false);
        self.pending_merge_generated_cards.push(false);
        self.pending_cloth_skill_opers.push(UseClothSkillRequest {
            r#type: Some(11),
            from_id: request.from_id,
            to_id: request.to_id,
            ..Default::default()
        });
        Ok(reply)
    }

    pub fn use_cloth_skill(
        &mut self,
        request: UseClothSkillRequest,
    ) -> Result<(UseClothSkillReply, Option<RedealCardInfoPush>), AppError> {
        self.use_cloth_skill_for_replay(request, true)
    }

    fn use_cloth_skill_for_replay(
        &mut self,
        request: UseClothSkillRequest,
        merge_generated_cards: bool,
    ) -> Result<(UseClothSkillReply, Option<RedealCardInfoPush>), AppError> {
        let mut next = self.clone();
        let reply = next
            .runtime
            .use_cloth_skill_with_tuning_replay(request, next.legacy_tuning, merge_generated_cards)
            .ok_or(AppError::InvalidRequest)?;
        next.pending_merge_generated_cards
            .resize(next.pending_cloth_skill_opers.len(), false);
        next.pending_merge_generated_cards
            .push(merge_generated_cards);
        next.pending_cloth_skill_opers.push(request);
        let redeal = next.runtime.take_redeal_card_push();
        *self = next;
        Ok((reply, redeal))
    }

    pub async fn prepare(
        pool: &SqlitePool,
        player_id: i64,
        episode_id: i32,
        battle_id: i32,
        request: StartDungeonRequest,
    ) -> Result<Self, AppError> {
        let use_record = request.use_record.unwrap_or(false);
        let fight_group = request
            .fight_group
            .as_ref()
            .ok_or(AppError::InvalidRequest)?;
        let rouge_entry = if config::configs::get()
            .episode
            .get(episode_id)
            .is_some_and(|episode| episode.chapter_id == crate::rouge::fight::ROUGE_CHAPTER_ID)
        {
            let before = database::db::game::rouge::get_run(pool, player_id, 1)
                .await?
                .ok_or(AppError::InvalidRequest)?;
            let after = crate::logic::rouge::project_battle_entry(&before, episode_id)?;
            Some((before, after))
        } else {
            None
        };
        let built = crate::logic::battle_setup::dungeon::build_fight_with_rouge_run(
            pool,
            player_id,
            episode_id,
            battle_id,
            fight_group,
            ::battle::dungeon::FightOptions {
                is_balance: request.is_balance.unwrap_or(false),
                use_record,
            },
            request.params.as_deref(),
            rouge_entry.as_ref().map(|(_, after)| after),
        )
        .await?;
        let seed = initial_battle_seed(pool, player_id, episode_id, use_record).await?;
        let mut active = Self::prepare_from_built(request, built, None, None, Some(seed))?;
        active.rouge_entry = rouge_entry;
        Ok(active)
    }

    pub async fn from_built(
        pool: &SqlitePool,
        player_id: i64,
        request: StartDungeonRequest,
        built: ::battle::dungeon::BuiltFight,
        tower_context: Option<crate::logic::battle_setup::tower::BattleContext>,
    ) -> Result<Self, AppError> {
        let episode_id = request.episode_id.ok_or(AppError::InvalidRequest)?;
        let seed = initial_battle_seed(
            pool,
            player_id,
            episode_id,
            request.use_record.unwrap_or(false),
        )
        .await?;
        Self::persist_built(
            pool,
            player_id,
            request,
            built,
            tower_context,
            None,
            Some(seed),
        )
        .await
    }

    pub fn prepare_act229(
        request: StartDungeonRequest,
        built: ::battle::dungeon::BuiltFight,
        context: Act229BattleContext,
    ) -> Result<Self, AppError> {
        Self::prepare_from_built(request, built, None, Some(context), None)
    }

    async fn persist_built(
        pool: &SqlitePool,
        player_id: i64,
        request: StartDungeonRequest,
        built: ::battle::dungeon::BuiltFight,
        tower_context: Option<crate::logic::battle_setup::tower::BattleContext>,
        act229_context: Option<Act229BattleContext>,
        seed: Option<u64>,
    ) -> Result<Self, AppError> {
        let mut active =
            Self::prepare_from_built(request, built, tower_context, act229_context, seed)?;
        let checkpoint = active.checkpoint_json()?;
        active.fight_id = Some(
            battle::create_fight_instance(
                pool,
                battle::NewFightInstance {
                    user_id: player_id,
                    episode_id: active.episode_id,
                    battle_id: active.battle_id,
                    multiplication: active.multiplication.unwrap_or(1).max(1),
                    entry_cost: "{}",
                    checkpoint: &checkpoint,
                    created_at: ServerTime::now_ms(),
                },
            )
            .await?,
        );
        capture::start(&active, pool, player_id, false).await;
        Ok(active)
    }

    fn prepare_from_built(
        request: StartDungeonRequest,
        built: ::battle::dungeon::BuiltFight,
        tower_context: Option<crate::logic::battle_setup::tower::BattleContext>,
        act229_context: Option<Act229BattleContext>,
        seed: Option<u64>,
    ) -> Result<Self, AppError> {
        let episode_id = request.episode_id.ok_or(AppError::InvalidRequest)?;
        let battle_id = built
            .fight
            .battle_id
            .filter(|battle_id| *battle_id > 0)
            .ok_or(AppError::InvalidRequest)?;
        let seed = seed.unwrap_or_else(rand::random);
        Self::from_built_with_seed(
            episode_id,
            battle_id,
            request,
            built,
            tower_context,
            act229_context,
            seed,
        )
    }

    pub async fn activate(
        &mut self,
        pool: &SqlitePool,
        player_id: i64,
        costs: &RewardSet,
    ) -> Result<ConsumedRewards, AppError> {
        if self.fight_id.is_some() {
            return Err(AppError::InvalidRequest);
        }

        let checkpoint = self.checkpoint_json()?;
        let entry_cost = serde_json::to_string(costs)?;
        let rouge_entry = if self.chapter_id == crate::rouge::fight::ROUGE_CHAPTER_ID {
            Some(self.rouge_entry.as_ref().ok_or(AppError::InvalidRequest)?)
        } else {
            None
        };
        let mut tx = pool.begin().await?;
        if let Some((before, after)) = &rouge_entry {
            crate::logic::rouge::flow::save(&mut *tx, before, after).await?;
        }
        let consumed = reward::RewardManager::new(player_id)
            .consume(&mut tx, costs)
            .await?;
        let fight_id = battle::create_fight_instance_in_transaction(
            &mut tx,
            battle::NewFightInstance {
                user_id: player_id,
                episode_id: self.episode_id,
                battle_id: self.battle_id,
                multiplication: self.multiplication.unwrap_or(1).max(1),
                entry_cost: &entry_cost,
                checkpoint: &checkpoint,
                created_at: ServerTime::now_ms(),
            },
        )
        .await?;
        tx.commit().await?;
        self.fight_id = Some(fight_id);
        self.rouge_entry = None;
        capture::start(self, pool, player_id, false).await;
        Ok(consumed)
    }

    fn from_built_with_seed(
        episode_id: i32,
        battle_id: i32,
        request: StartDungeonRequest,
        mut built: ::battle::dungeon::BuiltFight,
        tower_context: Option<crate::logic::battle_setup::tower::BattleContext>,
        act229_context: Option<Act229BattleContext>,
        seed: u64,
    ) -> Result<Self, AppError> {
        if let Some(context) = act229_context {
            crate::logic::activity::configure_act229_fight(
                &mut built,
                context.activity_id,
                context.stage_id,
                context.skill_id,
            )?;
        }
        if let Some(entry) = built
            .rouge
            .as_mut()
            .and_then(|context| context.entry.as_mut())
        {
            // Both initial start and checkpoint replay pass the same seed.
            entry.seed = seed;
        }
        let chapter_id = request.chapter_id.unwrap_or_else(|| {
            config::configs::get()
                .episode
                .get(episode_id)
                .map(|episode| episode.chapter_id)
                .unwrap_or_default()
        });
        let use_record = request.use_record.unwrap_or(false);
        let fight_group = request
            .fight_group
            .clone()
            .ok_or(AppError::InvalidRequest)?;
        let attacker = built.fight.attacker.as_ref();
        let team_level = attacker.and_then(average_team_level);
        let assist_boss_level = attacker
            .and_then(|team| team.assist_boss.as_ref())
            .and_then(|boss| boss.level);
        let rouge_snapshot =
            (chapter_id == crate::rouge::fight::ROUGE_CHAPTER_ID).then(|| RougeBattleSnapshot {
                player_level: Some(built.player_level),
                fight: built.fight.clone(),
                ex_attributes: built.ex_attributes.clone(),
                sp_attributes: built.sp_attributes.clone(),
                context: built.rouge.clone(),
            });
        let runtime = ::battle::Battle::start(
            ::battle::catalog::BattleCatalog::new(config::configs::get()),
            built,
            seed,
        )
        .map_err(AppError::Custom)?;

        Ok(Self {
            tower_type: tower_context.map(|context| context.tower_type),
            tower_id: tower_context.map(|context| context.tower_id),
            layer_id: tower_context.map(|context| context.layer_id),
            difficulty: tower_context.map(|context| context.difficulty),
            talent_plan_id: tower_context.map(|context| context.talent_plan_id),
            episode_id,
            chapter_id,
            battle_id,
            runtime,
            fight_group: Some(fight_group),
            fight_id: None,
            is_replay: Some(use_record),
            replay_episode_id: None,
            multiplication: request.multiplication,
            params: request.params.clone(),
            ai_deck: Vec::new(),
            team_level,
            assist_boss_level,
            seed,
            start_request: Some(request),
            tower_context,
            act229_context,
            weekwalk_context: None,
            weekwalk_v2_context: None,
            rounds: Vec::new(),
            pending_cloth_skill_opers: Vec::new(),
            pending_merge_generated_cards: Vec::new(),
            legacy_tuning: false,
            rouge_snapshot,
            rouge_entry: None,
        })
    }

    pub async fn restore(
        pool: &SqlitePool,
        player_id: i64,
        record: database::db::game::battle::ActiveFightRecord,
    ) -> Result<Self, AppError> {
        let checkpoint: BattleCheckpoint = serde_json::from_str(&record.checkpoint)
            .map_err(|error| AppError::InvalidBattleCheckpoint(error.to_string()))?;
        let episode_id = checkpoint.start_request.episode_id.ok_or_else(|| {
            AppError::InvalidBattleCheckpoint("start request has no episode".into())
        })?;
        if episode_id != record.episode_id {
            return Err(AppError::InvalidBattleCheckpoint(
                "checkpoint episode does not match fight instance".into(),
            ));
        }
        let fight_group = checkpoint
            .start_request
            .fight_group
            .as_ref()
            .ok_or_else(|| {
                AppError::InvalidBattleCheckpoint("start request has no fight group".into())
            })?;
        let use_record = checkpoint.start_request.use_record.unwrap_or(false);
        let built = if let Some(snapshot) = checkpoint.rouge_snapshot {
            if checkpoint.chapter_id != crate::rouge::fight::ROUGE_CHAPTER_ID {
                return Err(AppError::InvalidBattleCheckpoint(
                    "Rouge snapshot on another chapter".into(),
                ));
            }
            let player_level = match snapshot.player_level {
                Some(level) => level,
                None => {
                    database::db::game::player_infos::get_user_basic_info(pool, player_id)
                        .await?
                        .1
                }
            };
            ::battle::dungeon::BuiltFight::from_rouge_snapshot(
                snapshot.fight,
                player_level,
                snapshot.ex_attributes,
                snapshot.sp_attributes,
                snapshot.context,
            )
        } else if let Some(context) = checkpoint.tower_context {
            crate::logic::battle_setup::tower::build_fight(
                pool,
                player_id,
                episode_id,
                record.battle_id,
                fight_group,
                ::battle::dungeon::FightOptions {
                    is_balance: checkpoint.start_request.is_balance.unwrap_or(false),
                    use_record,
                },
                context,
            )
            .await?
        } else {
            crate::logic::battle_setup::dungeon::build_fight(
                pool,
                player_id,
                episode_id,
                record.battle_id,
                fight_group,
                ::battle::dungeon::FightOptions {
                    is_balance: checkpoint.start_request.is_balance.unwrap_or(false),
                    use_record,
                },
                checkpoint.start_request.params.as_deref(),
            )
            .await?
        };
        let mut active = Self::from_built_with_seed(
            episode_id,
            record.battle_id,
            checkpoint.start_request,
            built,
            checkpoint.tower_context,
            checkpoint.act229_context,
            checkpoint.seed,
        )?;
        active.fight_id = Some(record.id);
        active.weekwalk_context = checkpoint.weekwalk_context;
        active.weekwalk_v2_context = checkpoint.weekwalk_v2_context;
        active.legacy_tuning = checkpoint.legacy_tuning;
        active.replay_committed_progress(
            &checkpoint.rounds,
            &checkpoint.pending_cloth_skill_opers,
            &checkpoint.pending_merge_generated_cards,
        )?;
        capture::start(&active, pool, player_id, true).await;
        Ok(active)
    }

    pub fn checkpoint_json(&self) -> Result<String, AppError> {
        Ok(serde_json::to_string(&BattleCheckpoint {
            chapter_id: self.chapter_id,
            start_request: self.start_request.clone().ok_or(AppError::InvalidRequest)?,
            seed: self.seed,
            tower_context: self.tower_context,
            act229_context: self.act229_context,
            weekwalk_context: self.weekwalk_context,
            weekwalk_v2_context: self.weekwalk_v2_context.clone(),
            rounds: self.rounds.clone(),
            pending_cloth_skill_opers: self.pending_cloth_skill_opers.clone(),
            pending_merge_generated_cards: self.pending_merge_generated_cards.clone(),
            legacy_tuning: self.legacy_tuning,
            rouge_snapshot: self.rouge_snapshot.clone(),
        })?)
    }

    pub fn reconnect_reply(&self) -> ReconnectFightReply {
        let (mut fight, last_round) = self.runtime.reconnect_state();
        // Fight already contains the committed HP, statuses and indicators.
        // The client plays both step lists on reconnect. Replaying the last
        // turn here applies its score and damage twice. Keep planning state.
        let last_round = last_round.map(|mut round| {
            round.fight_step.clear();
            round.next_round_begin_step.clear();
            round.fight_step_bytes = None;
            round.total_step = Some(0);
            round.use_card_list.clear();
            round
        });
        fight.is_record = self.is_replay;
        let data = self
            .act229_context
            .map(|context| {
                serde_json::json!({
                    "episodeId": self.episode_id,
                    "stageId": context.stage_id,
                })
                .to_string()
            })
            .or_else(|| self.params.clone());
        ReconnectFightReply {
            fight: Some(fight),
            last_round,
            fight_reason: Some(FightReason {
                r#type: Some(if self.is_replay.unwrap_or(false) {
                    fight_reason::FightType::DungeonRecord as i32
                } else {
                    fight_reason::FightType::Dungeon as i32
                }),
                content: Some(self.episode_id.to_string()),
                battle_id: Some(self.battle_id),
                multiplication: self.multiplication,
                data,
            }),
            fight_group: self.fight_group.clone(),
        }
    }

    pub fn act229_heroes(&self) -> Vec<Act229HeroNo> {
        let Some(group) = self.fight_group.as_ref() else {
            return Vec::new();
        };
        group
            .hero_list
            .iter()
            .filter_map(|uid| {
                let hero_id = self.runtime.entity_info(*uid)?.model_id;
                let equip_uids = group
                    .equips
                    .iter()
                    .find(|equip| equip.hero_uid == Some(*uid))
                    .map(|equip| equip.equip_uid.clone())
                    .unwrap_or_default();
                Some(Act229HeroNo {
                    hero_id,
                    equip_uids,
                    // AbyssStageMo uses nonzero skinId as the assist marker,
                    // rather than as the display skin of an owned character.
                    skin_id: if *uid != 0 && group.assist_hero_uid == Some(*uid) {
                        self.runtime.entity_info(*uid)?.skin
                    } else {
                        Some(0)
                    },
                })
            })
            .collect()
    }

    pub fn oper_records(&self) -> Vec<FightRoundOperRecord> {
        let make = |controls: &[UseClothSkillRequest], opers| FightRoundOperRecord {
            cloth_skill_opers: controls
                .iter()
                .filter(|oper| !matches!(oper.r#type, Some(11 | 12)))
                .map(cloth_skill_oper_record)
                .collect(),
            qte_skill_opers: controls
                .iter()
                .filter(|oper| oper.r#type == Some(11))
                .map(|oper| sonettobuf::UseQteSkillOperRecord {
                    from_id: oper.from_id,
                    to_id: oper.to_id,
                })
                .collect(),
            opers,
        };
        let mut records: Vec<_> = self
            .rounds
            .iter()
            .map(|round| make(&round.cloth_skill_opers, round.request.opers.clone()))
            .collect();
        // A QTE finisher can end the battle before the next BeginRound arrives.
        if !self.pending_cloth_skill_opers.is_empty() {
            records.push(make(&self.pending_cloth_skill_opers, Vec::new()));
        }
        records
    }

    pub fn start_reply(&self) -> StartDungeonReply {
        let mut reply = ::battle::dungeon::start_reply(&self.runtime);
        if let Some(fight) = reply.fight.as_mut() {
            fight.is_record = self.is_replay;
            if self.weekwalk_context.is_some() {
                fight.episode_id = Some(0);
            }
        }
        reply
    }

    pub fn card_info_push(&self) -> CardInfoPush {
        self.runtime.card_info_push()
    }

    pub fn begin_round(&mut self, request: BeginRoundRequest) -> Result<BeginRoundReply, AppError> {
        let (next, reply) = self.clone().advance_round_candidate(request)?;
        let reply = compress_round_steps(reply)?;
        *self = next;
        Ok(reply)
    }

    pub fn advance_round_candidate(
        mut self,
        request: BeginRoundRequest,
    ) -> Result<(Self, BeginRoundReply), AppError> {
        let reply = ::battle::dungeon::begin_round_candidate(&mut self.runtime, request.clone())
            .map_err(|error| {
                tracing::warn!(
                    episode_id = self.episode_id,
                    battle_id = self.battle_id,
                    round = self.current_round(),
                    request = ?request,
                    candidate_hand_at_failure = ?self.card_info_push().card_group.iter().enumerate().map(|(index, card)| (
                        index,
                        card.uid,
                        card.skill_id,
                        card.temp_card,
                        card.energy,
                        card.status,
                    )).collect::<Vec<_>>(),
                    error = %error,
                    "begin-round request failed; previous battle state is preserved"
                );
                AppError::Custom(error)
            })?;
        self.record_round(request);
        Ok((self, reply))
    }

    fn record_round(&mut self, request: BeginRoundRequest) {
        self.rounds.push(CommittedRound {
            tune_after_rituals: true,
            request,
            cloth_skill_opers: std::mem::take(&mut self.pending_cloth_skill_opers),
            merge_generated_cards: std::mem::take(&mut self.pending_merge_generated_cards),
        });
    }

    fn replay_committed_progress(
        &mut self,
        rounds: &[CommittedRound],
        pending_cloth_skill_opers: &[UseClothSkillRequest],
        pending_merge_generated_cards: &[bool],
    ) -> Result<(), AppError> {
        let replay_cloth = |active: &mut Self, request: &UseClothSkillRequest, merge: bool| {
            let result = match request.r#type {
                Some(12) => active.enter_qte_round().map(|_| ()),
                Some(11) => active
                    .use_qte_skill(sonettobuf::UseQteSkillRequest {
                        from_id: request.from_id,
                        to_id: request.to_id,
                    })
                    .map(|_| ()),
                _ => active
                    .use_cloth_skill_for_replay(*request, merge)
                    .map(|_| ()),
            };
            result.map_err(|error| {
                AppError::InvalidBattleCheckpoint(format!(
                    "committed cloth-skill replay failed: {error}"
                ))
            })
        };
        for round in rounds {
            for (index, request) in round.cloth_skill_opers.iter().enumerate() {
                replay_cloth(
                    self,
                    request,
                    round
                        .merge_generated_cards
                        .get(index)
                        .copied()
                        .unwrap_or(false),
                )?;
            }
            if !round.tune_after_rituals {
                self.runtime.restore_pre_fix_tuning_order();
            }
            self.begin_round(round.request.clone()).map_err(|error| {
                AppError::InvalidBattleCheckpoint(format!(
                    "committed begin-round replay failed: {error}"
                ))
            })?;
            if let Some(committed) = self.rounds.last_mut() {
                committed.tune_after_rituals = round.tune_after_rituals;
            }
        }
        for (index, request) in pending_cloth_skill_opers.iter().enumerate() {
            replay_cloth(
                self,
                request,
                pending_merge_generated_cards
                    .get(index)
                    .copied()
                    .unwrap_or(false),
            )?;
        }
        Ok(())
    }
}

fn cloth_skill_oper_record(request: &UseClothSkillRequest) -> UseClothSkillOperRecord {
    UseClothSkillOperRecord {
        skill_id: request.skill_id,
        from_id: request.from_id,
        to_id: request.to_id,
        r#type: request.r#type,
    }
}

async fn initial_battle_seed(
    pool: &SqlitePool,
    player_id: i64,
    episode_id: i32,
    use_record: bool,
) -> Result<u64, AppError> {
    if use_record {
        return dungeons::load_dungeon_record_seed(pool, player_id, episode_id)
            .await?
            .ok_or(AppError::InvalidRequest);
    }
    Ok(rand::random())
}

fn average_team_level(team: &sonettobuf::FightTeam) -> Option<i32> {
    let (sum, count) = team
        .entitys
        .iter()
        .filter_map(|entity| entity.level)
        .fold((0, 0), |(sum, count), level| (sum + level, count + 1));
    (count > 0).then(|| sum / count)
}

/// Applies client transport framing after the battle reply is complete.
/// Framing may encode and compress steps but never filter, reorder, or synthesize them.
pub(crate) fn compress_round_steps(
    mut reply: BeginRoundReply,
) -> Result<BeginRoundReply, AppError> {
    let Some(round) = reply.round.as_mut() else {
        return Ok(reply);
    };
    let step_count = i32::try_from(round.fight_step.len())
        .map_err(|_| AppError::Custom("fight step count exceeds i32".to_owned()))?;
    let mut framed = Vec::new();
    framed.extend_from_slice(&step_count.to_be_bytes());
    for step in &round.fight_step {
        let bytes = step.encode_to_vec();
        let len = i32::try_from(bytes.len())
            .map_err(|_| AppError::Custom("encoded fight step exceeds i32".to_owned()))?;
        framed.extend_from_slice(&len.to_be_bytes());
        framed.extend_from_slice(&bytes);
    }

    let mut encoder = GzEncoder::new(framed.as_slice(), Compression::default());
    let mut compressed = Vec::new();
    encoder.read_to_end(&mut compressed)?;
    round.total_step = Some(step_count);
    round.fight_step_bytes = Some(compressed);
    round.fight_step.clear();
    Ok(reply)
}

#[cfg(test)]
mod tests;
