use std::collections::HashMap;

use sonettobuf::{
    CardInfo, Fight, FightRound, FightStatistics, HeroExAttribute, HeroSpAttribute,
    RedealCardInfoPush, UseCardStatistics,
};

use crate::{
    catalog::BattleCatalog,
    engine::{
        fight::versions::AbsorbHurtMapLayout,
        manager::BattleManagers,
        round::{outcome::battle_outcome, state::RoundState},
        skill::effect::SkillEffectCatalog,
    },
};

use self::determinism::RoundDeterminism;

mod advice;
pub use advice::metrics::Metrics as AdviceMetrics;
pub use advice::{AdviceStep, AdviceTuning, RoundAdvice};

pub use crate::engine::round::outcome::BattleOutcome;
pub(crate) use round::selected_enemy_target;

pub(crate) mod change;
pub mod cloth_skill;
pub mod determinism;
pub(crate) mod drain;
pub(crate) mod executor;
mod objective;
mod qte;
pub(crate) mod record;
mod resync;
mod round;
pub(crate) mod schedule;
pub mod skill;
mod start;

pub use self::cloth_skill::ClothSkillType;

/// Owns one authoritative battle simulation and its deterministic round state.
///
/// Durable combat state lives in `managers`; protobuf `Fight` is synchronized
/// only at explicit response boundaries.
#[derive(Debug, Clone, Default)]
pub struct BattleRuntime {
    // Set only for disposable recommendation trials.
    advice_metrics: Option<Box<AdviceMetrics>>,
    catalog_data: Option<BattleCatalog>,
    fight: Fight,
    managers: BattleManagers,
    catalog: SkillEffectCatalog,
    round: Option<FightRound>,
    round_state: RoundState,
    determinism: RoundDeterminism,
    pending_redeal: Option<RedealCardInfoPush>,
    // These owners already ran RoundStartCondition/100 while entering the wave.
    wave_entry_condition_uids: Vec<i64>,
    cloth_skill_uses: HashMap<i32, usize>,
    objectives: objective::ObjectiveProgress,
    absorb_hurt_map_layout: AbsorbHurtMapLayout,
}

impl BattleRuntime {
    pub fn configure_rouge(&mut self, context: crate::rouge::RougeContext) {
        assert!(
            self.round.is_none(),
            "Rouge context must precede battle opening"
        );
        assert!(
            self.managers.rouge.context().is_none(),
            "Rouge context is already configured"
        );
        let mut support_roots = context
            .support_skills
            .iter()
            .flat_map(|support| support.skill_ids.iter().copied())
            .collect::<Vec<_>>();
        support_roots.extend(
            context
                .support_ultimates
                .iter()
                .map(|mapping| mapping.skill_id),
        );
        support_roots.extend(crate::rouge::catalyst::extra_skill_roots(
            context.catalyst.as_ref(),
        ));
        if context
            .artefacts
            .iter()
            .any(|item| matches!(item.item_id, 8110805 | 8310815))
        {
            // Both the electric grenade and the Omega gun invoke this actual
            // AOE Genesis skill; ensure it is available after reconnect too.
            support_roots.push(811080592);
        }
        if let Some(entry) = &context.entry {
            support_roots.extend(crate::rouge::artefact_entry::medication_skill_ids(entry));
        }
        self.catalog_data
            .expect("battle runtime was not constructed with a catalog")
            .extend_skill_roots(&mut self.catalog, support_roots, std::iter::empty());
        crate::rouge::catalyst::configure_catalog(&mut self.catalog, context.catalyst.as_ref());
        for support in &context.support_skills {
            self.managers
                .card
                .register_skill_group(support.owner_uid, &support.skill_ids);
        }
        crate::rouge::configure(&mut self.managers, context);
        self.sync_rouge_skill_infos();
    }

    pub fn rouge_context(&self) -> Option<&crate::rouge::RougeContext> {
        self.managers.rouge.context()
    }
    pub fn rouge_counters(&self) -> crate::rouge::Counters {
        self.managers.rouge.counters()
    }
    pub fn rouge_summary(&self) -> Option<crate::rouge::BattleSummary> {
        self.managers.rouge.summary()
    }
    pub fn rouge_resources(&self) -> Option<crate::rouge::Resources> {
        self.managers.rouge.resources()
    }
    /// Plans client auto-battle operations without mutating authoritative state.
    pub fn plan_auto_round(
        &self,
        request: &sonettobuf::AutoRoundRequest,
    ) -> sonettobuf::AutoRoundReply {
        self.plan_with_mode(request, crate::engine::auto_battle::PlanMode::Auto)
    }

    fn plan_with_mode(
        &self,
        request: &sonettobuf::AutoRoundRequest,
        mode: crate::engine::auto_battle::PlanMode<'_>,
    ) -> sonettobuf::AutoRoundReply {
        if let Some(reply) = self.plan_qte_auto(request) {
            return reply;
        }
        crate::engine::auto_battle::plan(
            request,
            &self.fight,
            &self.managers,
            &self.catalog,
            &self.round_state,
            &self.determinism,
            self.conduit_operations(),
            mode,
        )
    }

    /// Evaluates the current terminal or wave outcome from manager-owned state.
    pub fn outcome(&self) -> BattleOutcome {
        let pool = crate::engine::skill::target::TargetPool::from_fight_with_catalog(
            self.catalog_data
                .expect("battle runtime was not constructed with a catalog"),
            &self.fight,
        );
        battle_outcome(&self.fight, &pool, &self.managers)
    }

    pub fn is_finished(&self) -> bool {
        self.round_state.is_finish
    }

    pub fn current_round(&self) -> i32 {
        self.round_state.cur_round
    }

    pub fn fight_version(&self) -> i32 {
        self.fight.version.unwrap_or_default()
    }

    /// Preserves the absorb-map schema already established by an authoritative opening round.
    pub fn inherit_absorb_hurt_map_layout(&mut self, round: &FightRound) -> Result<(), String> {
        if let Some(layout) = observed_absorb_hurt_map_layout(round)? {
            self.absorb_hurt_map_layout = layout;
        }
        Ok(())
    }

    /// Returns the synchronized fight state and most recently committed round for reconnect.
    pub fn reconnect_state(&self) -> (Fight, Option<FightRound>) {
        let mut fight = self.fight.clone();
        // Opening playback needs the pre-effect Fight. A reconnect builds the UI
        // from the settled snapshot, including nonlethal HP costs and team gauges.
        if self.round.is_some() || self.round_state.is_finish {
            self.managers.sync_entities(&mut fight);
        }
        if self.round_state.is_finish {
            fight.is_finish = Some(true);
        }
        // Field updates are emitted as round effects, but a reconnect starts
        // from Fight. Project the current field instead of the opening field.
        fight.magic_circle = self
            .managers
            .field
            .get(1)
            .or_else(|| self.managers.field.get(2))
            .map(|state| sonettobuf::MagicCircleInfo {
                magic_circle_id: Some(state.definition.field_id),
                round: Some(state.definition.duration),
                create_uid: Some(state.create_uid),
                electric_level: Some(state.level),
                electric_progress: Some(state.progress),
                max_electric_progress: Some(state.next_upgrade_progress),
            });
        if let Some(team) = fight.attacker.as_mut() {
            team.indicators = self.managers.indicator.snapshot();
            if let Some((entity, energy)) = self.emitter_snapshot() {
                team.emitter = Some(entity);
                team.emitter_info = Some(sonettobuf::EmitterInfo {
                    energy: Some(energy),
                });
            }
        }
        (fight, self.round.clone())
    }

    pub fn dead_attacker_count(&self) -> usize {
        self.fight
            .attacker
            .iter()
            .flat_map(|team| team.entitys.iter())
            .filter_map(|entity| entity.uid)
            .filter(|uid| self.managers.hp.current(*uid) <= 0)
            .count()
    }

    pub fn defeated_defender_count(&self) -> usize {
        self.managers
            .entity
            .defeated_combatant_count(2, &self.managers.hp)
    }

    pub fn battle_seed(&self) -> u64 {
        self.fight.battle_id.unwrap_or_default().max(0) as u64
    }

    pub fn card_hand(&self) -> &[CardInfo] {
        self.managers.card.hand()
    }

    pub fn card_deck(&self, team_type: i32) -> Option<&[CardInfo]> {
        match team_type {
            0 => Some(self.managers.card.draw_pile()),
            1 => Some(self.managers.card.ai_queue()),
            _ => None,
        }
    }

    /// Seeds externally observed random draws without bypassing legal draw candidates.
    /// Each round's seeds replace any the previous round left unused.
    pub fn seed_card_draws(&mut self, cards: Vec<CardInfo>) {
        self.determinism.clear_card_draws();
        self.determinism.enqueue_card_draws(cards);
    }

    pub(crate) fn seed_observed_redeal(&mut self, hand: &[CardInfo]) -> Result<(), String> {
        let draws = self
            .managers
            .card
            .observed_redeal_draws(hand)
            .ok_or_else(|| "captured redeal is not reachable from the current hand".to_owned())?;
        self.seed_card_draws(draws);
        Ok(())
    }

    pub fn seed_next_ai_cards(&mut self, cards: Vec<CardInfo>) {
        self.determinism.enqueue_next_ai_card_snapshot(cards);
    }

    pub fn seed_crystal_cards(&mut self, cards: impl IntoIterator<Item = CardInfo>) {
        self.determinism.enqueue_crystal_cards(cards);
    }

    pub fn seed_skill_targets(
        &mut self,
        choices: impl IntoIterator<Item = determinism::SkillTargetChoice>,
    ) {
        self.determinism.enqueue_skill_target_choices(choices);
    }

    pub fn seed_hidden_crits(
        &mut self,
        skill_id: i32,
        source_uid: i64,
        choices: impl IntoIterator<Item = bool>,
    ) {
        self.determinism
            .enqueue_hidden_crits(skill_id, source_uid, choices);
    }

    /// Seeds observed crit outcomes per rolling skill or buff and source, in roll order.
    /// Each round's seeds replace any the previous round left unused.
    pub fn seed_crits(
        &mut self,
        hidden: impl IntoIterator<Item = ((i32, i64), bool)>,
        additional: impl IntoIterator<Item = ((i32, i64, i64), bool)>,
        indirect_heals: impl IntoIterator<Item = ((i32, i64, i64), bool)>,
    ) {
        self.determinism.clear_crit_choices();
        for ((skill_id, source_uid), crit) in hidden {
            self.determinism
                .enqueue_hidden_crits(skill_id, source_uid, [crit]);
        }
        for ((skill_id, source_uid, target_uid), crit) in additional {
            self.determinism
                .enqueue_additional_crits(skill_id, source_uid, target_uid, [crit]);
        }
        self.determinism.enqueue_indirect_heal_crits(indirect_heals);
    }

    pub fn seed_random_skills(&mut self, skills: impl IntoIterator<Item = i32>) {
        self.determinism.enqueue_random_skills(skills);
    }

    pub fn seed_shell_moxie_choices(&mut self, choices: impl IntoIterator<Item = bool>) {
        self.determinism.replace_shell_moxie_choices(choices);
    }

    pub fn seed_crystal_reuse_choices(
        &mut self,
        choices: impl IntoIterator<Item = determinism::CrystalReuseChoice>,
    ) {
        self.determinism.replace_crystal_reuse_choices(choices);
    }

    pub fn seed_moxie_reduction_resistance_choices(
        &mut self,
        choices: impl IntoIterator<Item = determinism::MoxieReductionResistanceChoice>,
    ) {
        self.determinism
            .replace_moxie_reduction_resistance_choices(choices);
    }

    pub fn conduit_operations(&self) -> Vec<sonettobuf::FightDeviceOper> {
        self.managers
            .conduit
            .selections()
            .into_iter()
            .map(|(uid, index)| sonettobuf::FightDeviceOper {
                uid: Some(uid),
                index: Some(index),
            })
            .collect()
    }

    fn emitter_snapshot(&self) -> Option<(sonettobuf::FightEntityInfo, i32)> {
        use crate::engine::{manager::emitter, mechanic::impromptu::inspiration_key};
        let energy = self
            .managers
            .gauge
            .get(inspiration_key(emitter::UID))?
            .current;
        let mut entity = self
            .fight
            .attacker
            .as_ref()?
            .emitter
            .clone()
            .unwrap_or_else(emitter::activation_entity);
        self.managers.buff.sync_entity(&mut entity);
        Some((entity, energy))
    }

    pub fn entity_info(&self, uid: i64) -> Option<sonettobuf::FightEntityInfo> {
        if uid == crate::engine::manager::emitter::UID {
            return self.emitter_snapshot().map(|(entity, _)| entity);
        }
        self.managers.entity_snapshot(uid)
    }

    pub fn indicator_total(
        &self,
        indicator_id: crate::engine::manager::indicator::IndicatorId,
    ) -> i32 {
        self.managers.indicator.total(indicator_id)
    }

    pub fn activity_score(&self) -> i32 {
        self.managers.indicator.activity_score()
    }

    pub fn attack_statistics(&self) -> Vec<FightStatistics> {
        let Some(team) = &self.fight.attacker else {
            return Vec::new();
        };
        let mut sources: Vec<_> = team
            .entitys
            .iter()
            .chain(&team.sub_entitys)
            .filter_map(|entity| entity.uid)
            .collect();
        // Impromptu can be activated after the opening roster was built.
        let emitter_uid = team
            .emitter
            .as_ref()
            .and_then(|entity| entity.uid)
            .or_else(|| {
                self.managers
                    .emitter
                    .is_enabled()
                    .then_some(crate::engine::manager::emitter::UID)
            });
        if let Some(uid) = emitter_uid
            && !sources.contains(&uid)
        {
            sources.push(uid);
        }

        sources
            .into_iter()
            .map(|hero_uid| FightStatistics {
                hero_uid: Some(hero_uid),
                harm: Some(self.managers.hp.resolved_damage_dealt(hero_uid)),
                hurt: Some(self.managers.hp.total_damage_taken(hero_uid)),
                heal: Some(self.managers.hp.total_healing_done(hero_uid)),
                cards: self
                    .managers
                    .card
                    .played_skill_counts(hero_uid)
                    .into_iter()
                    .map(|(skill_id, use_count)| UseCardStatistics {
                        skill_id: Some(skill_id),
                        use_count: Some(use_count),
                    })
                    .collect(),
                get_buffs: self
                    .managers
                    .buff
                    .added_history_for_owner(hero_uid)
                    .to_vec(),
                qte_skill_use_count: Some(self.managers.qte.use_count(hero_uid)),
            })
            .collect()
    }

    pub fn weekwalk_statistics(&self) -> Vec<sonettobuf::WeekwalkVer2SettleHeroInfo> {
        self.attack_statistics()
            .into_iter()
            .filter_map(|stats| {
                let uid = stats.hero_uid?;
                let hero_id = self.managers.entity.snapshot(uid)?.model_id?;
                if !self.catalog_data?.contains_character(hero_id) {
                    return None;
                }
                Some(sonettobuf::WeekwalkVer2SettleHeroInfo {
                    hero_id: Some(hero_id),
                    all_harm: stats.harm,
                    all_hurt: stats.hurt,
                    all_heal: stats.heal,
                    single_high_harm: Some(self.managers.hp.peak_resolved_damage(uid)),
                    all_healed: Some(self.managers.hp.total_healing_received(uid)),
                    battle_num: Some(1),
                })
            })
            .collect()
    }

    pub fn extend_battle_rule_skills(
        &mut self,
        skills: impl IntoIterator<Item = crate::engine::fight::rules::OwnedBattleSkill>,
    ) {
        let skills = skills.into_iter().collect::<Vec<_>>();
        self.catalog_data
            .expect("battle runtime was not constructed with a catalog")
            .extend_skill_roots(
                &mut self.catalog,
                skills.iter().map(|skill| skill.skill_id),
                std::iter::empty(),
            );
        self.managers.battle_rule.extend_owned_skills(skills);
    }

    /// Builds a runtime by seeding every manager and exact skill catalog from a fight.
    pub fn new(catalog: BattleCatalog, fight: Fight) -> Result<Self, String> {
        Self::new_with_ex_attributes(catalog, fight, std::iter::empty())
    }

    pub fn new_with_ex_attributes(
        catalog: BattleCatalog,
        fight: Fight,
        ex_attributes: impl IntoIterator<Item = (i64, HeroExAttribute)>,
    ) -> Result<Self, String> {
        Self::new_with_attributes(catalog, fight, ex_attributes, std::iter::empty())
    }

    /// Builds a runtime and applies persisted extended and special attributes.
    pub fn new_with_attributes(
        catalog: BattleCatalog,
        fight: Fight,
        ex_attributes: impl IntoIterator<Item = (i64, HeroExAttribute)>,
        sp_attributes: impl IntoIterator<Item = (i64, HeroSpAttribute)>,
    ) -> Result<Self, String> {
        Self::new_with_player_level(catalog, fight, ex_attributes, sp_attributes, 0)
    }

    pub(crate) fn new_with_player_level(
        catalog: BattleCatalog,
        fight: Fight,
        ex_attributes: impl IntoIterator<Item = (i64, HeroExAttribute)>,
        sp_attributes: impl IntoIterator<Item = (i64, HeroSpAttribute)>,
        player_level: i32,
    ) -> Result<Self, String> {
        let mut managers = BattleManagers::seeded_with_catalog(catalog, &fight)
            .map_err(|error| error.to_string())?;
        managers.player = crate::engine::manager::player::BattlePlayerManager::new(player_level);
        if let Some(target_model_ids) = catalog.boss_rush_target_models(
            fight.episode_id.unwrap_or_default(),
            fight.battle_id.unwrap_or_default(),
        ) && let Some(target_uid) = fight.defender.as_ref().and_then(|team| {
            team.entitys
                .iter()
                .chain(&team.sub_entitys)
                .find(|entity| {
                    entity
                        .model_id
                        .is_some_and(|model_id| target_model_ids.contains(&model_id))
                })
                .and_then(|entity| entity.uid)
        }) {
            managers.indicator.track_damage(
                crate::engine::manager::indicator::IndicatorId::BossRushScore,
                target_uid,
            );
        }
        for (uid, attributes) in ex_attributes {
            managers.attribute.override_ex(uid, &attributes);
        }
        for (uid, attributes) in sp_attributes {
            managers.attribute.override_sp(uid, &attributes);
        }
        managers.attribute.sync_emitter_average(&fight);
        let round_state = RoundState::seeded(catalog, &fight);
        let determinism =
            RoundDeterminism::with_seed(fight.battle_id.unwrap_or_default().max(0) as u64);
        let skill_catalog = catalog.skill_effects_for_fight(&fight);
        let absorb_hurt_map_layout = crate::engine::fight::versions::absorb_hurt_map_layout(
            fight.version.unwrap_or_default(),
        );
        let track_regular_mane =
            catalog.is_regular_mane_episode(fight.episode_id.unwrap_or_default());

        Ok(Self {
            advice_metrics: None,
            catalog_data: Some(catalog),
            fight,
            managers,
            catalog: skill_catalog,
            round: None,
            round_state,
            determinism,
            pending_redeal: None,
            wave_entry_condition_uids: Vec::new(),
            cloth_skill_uses: HashMap::new(),
            objectives: objective::ObjectiveProgress::new(track_regular_mane),
            absorb_hurt_map_layout,
        })
    }
}

fn project_result(
    result: drain::DrainResult,
    fight_version: i32,
    absorb_hurt_map_layout: AbsorbHurtMapLayout,
) -> Result<Vec<sonettobuf::FightStep>, String> {
    let projected = if absorb_hurt_map_layout == AbsorbHurtMapLayout::default() {
        crate::engine::packet::timeline::project_for_version(&result.frames, fight_version)
    } else {
        crate::engine::packet::timeline::project_for_version_with_absorb_map_layout(
            &result.frames,
            fight_version,
            absorb_hurt_map_layout,
        )
    };
    projected.map_err(|error| format!("{error:?}"))
}

fn observed_absorb_hurt_map_layout(
    round: &FightRound,
) -> Result<Option<AbsorbHurtMapLayout>, String> {
    fn visit(
        steps: &[sonettobuf::FightStep],
        observed: &mut Option<AbsorbHurtMapLayout>,
    ) -> Result<(), String> {
        for step in steps {
            for effect in &step.act_effect {
                if let Some(param) = effect
                    .hurt_info
                    .as_ref()
                    .and_then(|hurt| hurt.absorb_hurt_param.as_deref())
                {
                    let map =
                        serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(param)
                            .map_err(|error| format!("invalid absorbHurtParam: {error}"))?;
                    let has_string =
                        |key| matches!(map.get(key), Some(serde_json::Value::String(_)));
                    let layout = match map.len() {
                        2 if has_string("reduceTeamShareShieldBuffMap")
                            && has_string("reduceShieldBuffMap") =>
                        {
                            AbsorbHurtMapLayout::TwoMaps
                        }
                        3 if has_string("reduceTeamShareShieldBuffMap")
                            && has_string("reduceShieldBuffMap")
                            && map.get("consumeFakeHpBuffMap")
                                == Some(&serde_json::Value::String(String::new())) =>
                        {
                            AbsorbHurtMapLayout::ThreeMaps
                        }
                        _ => return Err("absorbHurtParam has an unsupported map layout".into()),
                    };
                    if observed.is_some_and(|current| current != layout) {
                        return Err("opening round mixes absorbHurtParam layouts".into());
                    }
                    *observed = Some(layout);
                }
                if let Some(child) = effect.fight_step.as_ref() {
                    visit(std::slice::from_ref(child), observed)?;
                }
            }
        }
        Ok(())
    }

    let mut observed = None;
    visit(&round.fight_step, &mut observed)?;
    Ok(observed)
}

#[cfg(test)]
mod tests;
