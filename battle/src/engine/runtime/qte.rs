use sonettobuf::{
    AutoRoundReply, AutoRoundRequest, ClothSkillInfo, EnterQteRoundReply, FightRound, FightStep,
    UseQteSkillReply, UseQteSkillRequest,
};

use super::{BattleOutcome, BattleRuntime, drain, project_result};
use crate::engine::{
    event::{kind::EventKind, payload::BattleEvent},
    manager::qte::QteChange,
    round::state::continuation_round_shell,
    skill::{
        action::{SkillExecutionMode, SkillInvocation, SkillModifiers, SkillRequest, SkillTarget},
        target::{TargetContext, TargetPool},
    },
};

const PLAYER_SIDE: i32 = 1;
const AUTO_USE_QTE: i32 = 11;
const AUTO_ENTER_QTE: i32 = 12;

fn change_step(change: QteChange) -> FightStep {
    FightStep {
        act_type: Some(3),
        from_id: Some(0),
        to_id: Some(0),
        act_id: Some(0),
        act_effect: vec![sonettobuf::ActEffect {
            effect_type: Some(change.effect_type),
            target_id: Some(0),
            team_type: Some(change.team_type),
            qte_info: Some(change.info),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn total_damage_step(damage: i64) -> FightStep {
    FightStep {
        act_type: Some(3),
        from_id: Some(0),
        to_id: Some(0),
        act_id: Some(0),
        act_effect: vec![sonettobuf::ActEffect {
            effect_type: Some(388),
            target_id: Some(0),
            team_type: Some(PLAYER_SIDE),
            effect_num: Some(damage.clamp(0, i64::from(i32::MAX)) as i32),
            ..Default::default()
        }],
        ..Default::default()
    }
}

impl BattleRuntime {
    fn qte_damage_taken(&self) -> i64 {
        self.managers
            .entity
            .registration_ordered_uids()
            .filter(|uid| self.managers.entity.team_type(*uid) == Some(2))
            .map(|uid| self.managers.hp.total_damage_taken(uid))
            .sum()
    }

    fn qte_resolved_damage(&self) -> i64 {
        // Include stable Genesis damage credited to 37 and the trial boss's
        // own break damage, as in the native QTE total, not only the caster.
        self.managers
            .entity
            .registration_ordered_uids()
            .filter(|uid| self.managers.entity.team_type(*uid) == Some(2))
            .map(|uid| self.managers.hp.resolved_damage_taken(uid))
            .sum()
    }

    fn qte_owners(&self) -> Vec<(i64, i32)> {
        self.fight
            .attacker
            .iter()
            .flat_map(|team| &team.entitys)
            .filter_map(|entity| Some((entity.uid?, entity.qte_skill_group?)))
            .filter(|(uid, group)| *group > 0 && self.managers.hp.current(*uid) > 0)
            .collect()
    }

    fn qte_has_free_cast(&self) -> bool {
        let Some(catalog) = self.catalog_data else {
            return false;
        };
        self.qte_owners().into_iter().any(|(uid, group)| {
            let Some((active, _)) = catalog.qte_skills(group) else {
                return false;
            };
            let skill = self.managers.qte.replacement(uid).unwrap_or(active);
            let Some((_, configured)) = catalog.qte_skill_cost(skill) else {
                return false;
            };
            crate::engine::skill::buff_act::qte::cost(&self.managers, uid, configured).0 == 0
        })
    }

    fn qte_field_cleared(&self) -> bool {
        let mut found = false;
        for uid in self.managers.entity.registration_ordered_uids().filter(|uid| {
            self.managers.entity.team_type(*uid) == Some(2)
                && self.managers.entity.roster_lane(*uid)
                    == Some(crate::engine::manager::entity::RosterLane::Main)
        }) {
            found = true;
            // current() intentionally keeps QTE corpses targetable until the
            // finisher. The phase transition needs their actual HP instead.
            if self.managers.hp.get(uid).current > 0 {
                return false;
            }
        }
        found
    }

    fn qte_target(&self, requested: Option<i64>) -> Option<i64> {
        let valid = |uid| {
            self.managers.entity.team_type(uid) == Some(2) && self.managers.hp.current(uid) > 0
        };
        requested.filter(|uid| valid(*uid)).or_else(|| {
            self.fight
                .defender
                .as_ref()?
                .entitys
                .iter()
                .filter_map(|entity| entity.uid)
                .filter(|uid| valid(*uid))
                .max_by_key(|uid| {
                    (
                        self.managers.hp.max(*uid),
                        self.managers.hp.current(*uid),
                        std::cmp::Reverse(*uid),
                    )
                })
        })
    }

    fn qte_context(&self, target_uid: i64) -> TargetContext {
        TargetContext {
            battle_id: self.fight.battle_id.unwrap_or_default(),
            current_round: self.round_state.cur_round,
            runtime_target_uid: target_uid,
            ..Default::default()
        }
    }

    fn qte_event(&mut self, event: EventKind) -> Option<Vec<FightStep>> {
        if event == EventKind::QteSkillStart {
            self.managers.qte.clear_replacements();
        }
        let pool = TargetPool::from_fight_with_catalog(self.catalog_data?, &self.fight)
            .runtime_view(&self.managers);
        let context = self.qte_context(0);
        let result = drain::run_event(
            &mut self.managers,
            &pool,
            &self.catalog,
            &mut self.determinism,
            context,
            BattleEvent::Kind(event),
        )
        .inspect_err(|error| tracing::warn!(?error, "QTE phase rule failed"))
        .ok()?;
        project_result(result, self.fight_version(), self.absorb_hurt_map_layout).ok()
    }

    fn qte_cast(
        &mut self,
        source_uid: i64,
        target_uid: i64,
        skill_id: i32,
    ) -> Option<Vec<FightStep>> {
        let pool = TargetPool::from_fight_with_catalog(self.catalog_data?, &self.fight)
            .runtime_view(&self.managers);
        let context = self.qte_context(target_uid);
        let mut invocation = SkillInvocation::from(SkillRequest {
            source_uid,
            skill_id,
        });
        invocation.mode = SkillExecutionMode::Qte;
        invocation.target = SkillTarget::Explicit(target_uid);
        let result = drain::run_skill(
            &mut self.managers,
            &pool,
            &self.catalog,
            &mut self.determinism,
            context,
            invocation,
            SkillModifiers::default(),
        )
        .inspect_err(|error| tracing::warn!(?error, source_uid, skill_id, "QTE skill failed"))
        .ok()?;
        project_result(result, self.fight_version(), self.absorb_hurt_map_layout).ok()
    }

    fn qte_round(&mut self, steps: Vec<FightStep>) -> FightRound {
        self.managers.sync_entities(&mut self.fight);
        self.round_state.is_finish = self.outcome() != BattleOutcome::Unfinished;
        let mut round = continuation_round_shell(
            &self.fight,
            &self.round_state,
            self.managers.card.ai_queue(),
        );
        round.qte_total_hurt = Some(
            self.managers
                .qte
                .damage(PLAYER_SIDE)
                .clamp(0, i64::from(i32::MAX)) as i32,
        );
        round.fight_step = steps;
        self.round = Some(round.clone());
        round
    }

    pub fn enter_qte_round(&mut self) -> Option<EnterQteRoundReply> {
        let mut next = self.clone();
        if next.outcome() != BattleOutcome::Unfinished || next.qte_owners().is_empty() {
            return None;
        }
        let change = next.managers.qte.enter(PLAYER_SIDE)?;
        let targets = next
            .managers
            .entity
            .registration_ordered_uids()
            .filter(|uid| next.managers.entity.team_type(*uid) == Some(2))
            .collect::<Vec<_>>();
        next.managers.hp.defer_deaths(targets);
        let mut steps = vec![change_step(change)];
        steps.extend(next.qte_event(EventKind::QteRoundStart)?);
        let reply = EnterQteRoundReply {
            round: Some(next.qte_round(steps)),
        };
        *self = next;
        Some(reply)
    }

    pub fn use_qte_skill(&mut self, request: UseQteSkillRequest) -> Option<UseQteSkillReply> {
        let mut next = self.clone();
        let reply = next.use_qte_skill_inner(request)?;
        *self = next;
        Some(reply)
    }

    fn use_qte_skill_inner(&mut self, request: UseQteSkillRequest) -> Option<UseQteSkillReply> {
        let source_uid = request.from_id?;
        let group_id = self
            .qte_owners()
            .into_iter()
            .find(|(uid, _)| *uid == source_uid)?
            .1;
        let catalog = self.catalog_data?;
        let (active_id, _) = catalog.qte_skills(group_id)?;
        let target_uid = self.qte_target(request.to_id)?;
        let phase = self
            .managers
            .qte
            .info(PLAYER_SIDE)?
            .status
            .unwrap_or_default();
        if !matches!(phase, 1 | 2) || self.outcome() != BattleOutcome::Unfinished {
            return None;
        }
        let mut steps = Vec::new();
        if phase == 1 {
            steps.extend(self.qte_event(EventKind::QteSkillStart)?);
            let skill_id = self
                .managers
                .qte
                .replacement(source_uid)
                .unwrap_or(active_id);
            let (kind, configured) = catalog.qte_skill_cost(skill_id)?;
            let (amount, free_carriers) =
                crate::engine::skill::buff_act::qte::cost(&self.managers, source_uid, configured);
            let change = self.managers.qte.spend(PLAYER_SIDE, kind, amount)?;
            steps.push(change_step(change));
            let before = self.qte_resolved_damage();
            // The waiver belongs to this cast. Consume before the action's
            // reactions can award another waiver for a later cast.
            if !free_carriers.is_empty() {
                use crate::engine::{
                    manager::buff::{BuffCommand, BuffConsume, BuffSelector, DepletedBuff},
                    skill::rule::{
                        CommandOrigin, DefinitionKey, RuleDomain,
                        output::{BattleCommand, RuleOp},
                    },
                };
                let pool = TargetPool::from_fight_with_catalog(self.catalog_data?, &self.fight)
                    .runtime_view(&self.managers);
                let context = self.qte_context(target_uid);
                let ops = free_carriers.into_iter().map(|buff_uid| {
                    RuleOp::Command(BattleCommand::Buff(BuffCommand::Consume(BuffConsume {
                        origin: CommandOrigin {
                            domain: RuleDomain::BuffAct,
                            key: DefinitionKey::new(1176, "QTECostModify"),
                        },
                        target_uid: source_uid,
                        selector: BuffSelector::Uid(buff_uid),
                        amount: 1,
                        depleted: DepletedBuff::Remove,
                    })))
                });
                let result = drain::run(
                    &mut self.managers,
                    &pool,
                    &self.catalog,
                    &mut self.determinism,
                    context,
                    ops,
                )
                .ok()?;
                steps.extend(
                    project_result(result, self.fight_version(), self.absorb_hurt_map_layout)
                        .ok()?,
                );
            }
            steps.extend(self.qte_cast(source_uid, target_uid, skill_id)?);
            let damage = self.qte_resolved_damage().saturating_sub(before);
            self.managers
                .qte
                .record_action(PLAYER_SIDE, source_uid, damage);
            steps.push(total_damage_step(self.managers.qte.damage(PLAYER_SIDE)));
            // Native footage keeps 37's final zero-cost cast playable after
            // the last point is spent. Its Paradox must reach the finisher.
            if self.qte_field_cleared()
                || self.managers.qte.info(PLAYER_SIDE)?.r#type.is_empty()
                    && !self.qte_has_free_cast()
            {
                steps.push(change_step(self.managers.qte.phase(PLAYER_SIDE, 2)?));
            }
        } else {
            // Every surviving character owns its configured finisher. A side with
            // only 37 still exits the phase even though her endId is zero.
            for (uid, id) in self.qte_owners() {
                let Some(target_uid) = self.qte_target(Some(target_uid)) else {
                    break;
                };
                let (_, end_id) = catalog.qte_skills(id)?;
                if end_id > 0 {
                    let before = self.qte_resolved_damage();
                    steps.extend(self.qte_cast(uid, target_uid, end_id)?);
                    let damage = self.qte_resolved_damage().saturating_sub(before);
                    self.managers.qte.record_action(PLAYER_SIDE, uid, damage);
                }
            }
            // The client animates effect 388. Its final value must precede the
            // exit/reset, whose round metadata correctly reports zero again.
            steps.push(total_damage_step(self.managers.qte.damage(PLAYER_SIDE)));
            steps.extend(self.qte_event(EventKind::QteRoundEnd)?);
            steps.push(change_step(self.managers.qte.phase(PLAYER_SIDE, 0)?));
            let deaths = self.managers.hp.finish_deferred_deaths();
            if !deaths.is_empty() {
                use crate::engine::{
                    manager::hp::HpCommand,
                    skill::rule::{
                        CommandOrigin, DefinitionKey, RuleDomain,
                        output::{BattleCommand, RuleOp},
                    },
                };
                let pool = TargetPool::from_fight_with_catalog(self.catalog_data?, &self.fight)
                    .runtime_view(&self.managers);
                let context = self.qte_context(target_uid);
                let origin = CommandOrigin {
                    domain: RuleDomain::Lifecycle,
                    key: DefinitionKey::new(0, "QteDeathSettlement"),
                };
                let result = drain::run_command_group(
                    &mut self.managers,
                    &pool,
                    &self.catalog,
                    &mut self.determinism,
                    context,
                    deaths.into_iter().map(|death| {
                        RuleOp::Command(BattleCommand::Hp(HpCommand::SettleDeferredDeath {
                            origin,
                            death,
                        }))
                    }),
                )
                .inspect_err(|error| tracing::warn!(?error, "QTE death settlement failed"))
                .ok()?;
                steps.extend(
                    project_result(result, self.fight_version(), self.absorb_hurt_map_layout)
                        .ok()?,
                );
            }
        }
        Some(UseQteSkillReply {
            round: Some(self.qte_round(steps)),
        })
    }

    /// Plan the dedicated QTE request understood by the 4.0 client. Candidate
    /// skills run on clones, so target selection includes their real follow-ups,
    /// combo substitutions and current buffs without consuming the live RNG.
    pub(super) fn plan_qte_auto(&self, request: &AutoRoundRequest) -> Option<AutoRoundReply> {
        let state = self.managers.qte.info(PLAYER_SIDE)?;
        if self.outcome() != BattleOutcome::Unfinished {
            return Some(AutoRoundReply::default());
        }
        let owners = self.qte_owners();
        if state.status.unwrap_or_default() == 0 {
            return (self.managers.qte.can_enter(PLAYER_SIDE) && !owners.is_empty()).then_some(
                AutoRoundReply {
                    cloth_skill: Some(ClothSkillInfo {
                        r#type: Some(AUTO_ENTER_QTE),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            );
        }
        let targets = if request
            .to_id
            .is_some_and(|uid| self.qte_target(Some(uid)) == Some(uid))
        {
            request.to_id.into_iter().collect::<Vec<_>>()
        } else {
            self.fight
                .defender
                .iter()
                .flat_map(|t| &t.entitys)
                .filter_map(|e| e.uid)
                .filter(|uid| self.managers.hp.current(*uid) > 0)
                .collect()
        };
        let mut best = None;
        for (uid, _) in owners {
            for &to_id in &targets {
                let mut candidate = self.clone();
                let before = candidate.qte_damage_taken();
                let before_resolved = candidate.qte_resolved_damage();
                if candidate
                    .use_qte_skill(UseQteSkillRequest {
                        from_id: Some(uid),
                        to_id: Some(to_id),
                    })
                    .is_none()
                {
                    continue;
                }
                let after = candidate.qte_damage_taken();
                let score = after.saturating_sub(before);
                let resolved = candidate
                    .qte_resolved_damage()
                    .saturating_sub(before_resolved);
                let free = state.status == Some(1)
                    && candidate
                        .managers
                        .qte
                        .info(PLAYER_SIDE)
                        .is_some_and(|next| next.r#type.len() >= state.r#type.len());
                // Prioritize awarded free casts, including at zero shared energy.
                if best.is_none_or(|(previous, _, _)| (free, score, resolved) > previous) {
                    best = Some(((free, score, resolved), uid, to_id));
                }
            }
        }
        Some(
            best.map(|(_, uid, target)| AutoRoundReply {
                cloth_skill: Some(ClothSkillInfo {
                    from_id: Some(uid),
                    to_id: Some(target),
                    r#type: Some(AUTO_USE_QTE),
                    skill_id: None,
                }),
                ..Default::default()
            })
            .unwrap_or_default(),
        )
    }
}
