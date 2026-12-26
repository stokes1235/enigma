//! Bounded recommendation search. All action selection, hand transitions and
//! predictions are run on disposable copies, never on the committed battle.
use super::{BattleOutcome, BattleRuntime};
use crate::{
    Battle,
    dungeon::begin_round_candidate,
    engine::{
        auto_battle::{
            PlanMode, advice_links, advice_order, advice_presets, advice_steps, move_sequences,
            universal_opening,
        },
        mechanic::card::CardMechanic,
        runtime::schedule::card_skill_is_blocked,
        skill::target::TargetPool,
    },
};
use sonettobuf::{AutoRoundRequest, BeginRoundOper, BeginRoundRequest, card_info::CardType};
use std::{
    cmp::Reverse,
    collections::HashSet,
    time::{Duration, Instant},
};

pub(crate) mod metrics;
mod tuning;
pub use tuning::AdviceTuning;

/// One-based indices are relative to the hand at this step, after merges.
/// A move has a destination slot, not a skill target. Printing also records
/// the owner of the spell, since different heroes can share a display name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdviceStep {
    pub index: usize,
    pub move_to: Option<usize>,
    pub uid: i64,
    pub skill_id: i32,
    pub target: i64,
    pub cost: i32,
    pub choice: Option<i32>,
    pub choice_uid: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoundAdvice {
    pub steps: Vec<AdviceStep>,
    pub tuning: Vec<AdviceTuning>,
    pub hand_size: usize,
    pub power_after: i32,
    pub preset: i32,
    pub metrics: metrics::Metrics,
    pub link: Option<(usize, usize, &'static str)>,
    pub resources: Vec<(i32, usize, i32)>,
    /// Flat continuation. Each item is one validated turn, never an extrapolation.
    pub cycle: Vec<RoundAdvice>,
    /// Includes absorbed damage, not overkill.
    pub damage: i64,
    pub incoming: i64,
    pub survivors: usize,
    pub defeated: usize,
    pub score: i64,
    pub won: bool,
    /// Observed at the next decision point, after enemy actions and the deal.
    pub next_ultimates: Vec<i64>,
    pub next_moxie: Vec<(i64, i32, i32)>,
    pub next_precasts: usize,
    /// Optional one-turn continuation; not extrapolated from projected stats.
    pub next_damage: Option<i64>,
    /// One continuation in cast order. No next-hand positions are actionable.
    pub next_sequence: Vec<(i64, i32)>,
}

struct Trial {
    plan: RoundAdvice,
    next: Option<Battle>,
    reserve: i64,
    terminal_reserve: i64,
}

#[derive(Default)]
struct Proposal {
    prefix: Vec<BeginRoundOper>,
    target: Option<i64>,
    bank: bool,
    print: usize,
    tuning: tuning::Tactic,
    move_after_tuning: bool,
    preset: i32,
}

fn proposals(
    b: &BattleRuntime,
    openings: Vec<BeginRoundOper>,
    base: Option<&RoundAdvice>,
    allow_tuning: bool,
) -> Vec<Proposal> {
    let mut moves = move_sequences(&b.managers, b.round_state.act_point).into_iter();
    let mut out = vec![];
    let print = base.is_some_and(|p| p.steps.iter().any(|s| s.choice_uid.is_some()));
    let paid_burst = base.is_some_and(|p| {
        p.steps.iter().any(|s| {
            s.cost > 0
                && s.move_to.is_none()
                && s.choice_uid.is_none()
                && b.managers.catalog().skill_is_big(s.skill_id)
        })
    });
    let opening = moves.next();
    let mut tunes = if allow_tuning {
        tuning::choices(b)
    } else {
        vec![]
    }
    .into_iter();
    if let Some(upgrade) = universal_opening(&b.managers) {
        out.push(Proposal {
            prefix: vec![upgrade],
            ..Default::default()
        });
    }
    if print && paid_burst {
        let budget = b.round_state.act_point.saturating_sub(1) as usize;
        out.push(Proposal {
            prefix: opening
                .clone()
                .unwrap_or_default()
                .into_iter()
                .take(budget.min(1))
                .collect(),
            bank: true,
            ..Default::default()
        });
    }
    if print && !paid_burst {
        out.push(Proposal {
            print: 1,
            ..Default::default()
        });
    }
    let profiles = profiles(b);
    use advice_presets as preset;
    let main = profiles.first().map(|x| x.0);
    let mut variants = vec![];
    if base.is_some_and(|r| r.metrics.liang.is_some()) {
        variants.extend([
            preset::LIANG_RED,
            preset::LIANG_GREEN,
            preset::LIANG_BALANCE,
        ]);
    }
    match main {
        Some(preset::INSPIRE) => {
            variants.extend([preset::INSPIRE, preset::INSPIRE_HITS, preset::INSPIRE_RATE])
        }
        Some(preset::DEVICE) => variants.extend([preset::DEVICE_EXACT, preset::DEVICE]),
        Some(preset::ELECTRIC) => variants.push(preset::ELECTRIC_FIELD),
        _ => {}
    }
    out.extend(variants.into_iter().map(|preset| Proposal {
        preset,
        ..Default::default()
    }));
    // Reuse the same bounded trial slots for the two sides of the decision.
    // In a hybrid keep an option that protects the setup on the burst turn.
    let has = |tag| profiles.iter().take(2).any(|p| p.0 == tag);
    let counter = has(preset::COUNTER);
    let ritual = has(preset::RITUAL);
    let threatened = counter && preset::incoming(&b.managers) > 0;
    if ritual && threatened {
        out.push(Proposal {
            preset: preset::COUNTER_RITUAL,
            ..Default::default()
        });
    }
    if ritual {
        out.push(Proposal {
            preset: preset::RITUAL_BURST,
            ..Default::default()
        });
    }
    if counter {
        if threatened {
            out.push(Proposal {
                preset: preset::COUNTER_COVER,
                ..Default::default()
            });
        }
        if !ritual || !threatened {
            out.push(Proposal {
                preset: preset::COUNTER_ATTACK,
                ..Default::default()
            });
        }
    }
    if ritual {
        out.push(Proposal {
            prefix: opening
                .clone()
                .unwrap_or_default()
                .into_iter()
                .take(b.round_state.act_point.saturating_sub(1).max(0) as usize)
                .collect(),
            preset: preset::RITUAL_SAVE,
            ..Default::default()
        });
    }
    if let Some(prefix) =
        advice_links::opening(&b.managers, &b.catalog, &openings, b.round_state.act_point)
    {
        out.push(Proposal {
            prefix,
            ..Default::default()
        });
    }
    // The reference poison team has three poison owners plus Marsha's
    // defensive slot. Ezio is optional. Never assume an absent hero has a card.
    if profiles.iter().any(|p| p.0 == preset::POISON) {
        let alive = |model| {
            b.fight.attacker.iter().flat_map(|t| &t.entitys).any(|h| {
                h.model_id == Some(model) && h.uid.is_some_and(|uid| b.managers.hp.current(uid) > 0)
            })
        };
        if alive(3142) && alive(3098) && alive(3104) && (alive(3127) || alive(3123)) {
            out.push(Proposal {
                preset: preset::POISON_CORE,
                ..Default::default()
            });
            if alive(3123) {
                out.push(Proposal {
                    preset: preset::ASSASSIN,
                    ..Default::default()
                })
            }
        }
    }
    for &(tag, _, _) in profiles.iter().take(2) {
        match tag {
            advice_presets::RANK if opening.is_some() => {
                out.push(Proposal {
                    prefix: opening.clone().unwrap(),
                    preset: tag,
                    ..Default::default()
                });
            }
            advice_presets::GLOW
                if print
                    || b.managers.card.hand().iter().any(|c| {
                        c.temp_card == Some(true)
                            && c.uid.is_some_and(|u| {
                                b.managers
                                    .entity
                                    .identity(u)
                                    .is_some_and(|e| e.model_id == Some(3139))
                            })
                    }) => {}
            _ => out.push(Proposal {
                preset: tag,
                ..Default::default()
            }),
        }
    }
    let active = tunes.next();
    if let Some(tuning) = active.clone() {
        out.push(Proposal {
            tuning,
            ..Default::default()
        });
    }
    let had_move = opening.is_some();
    if let Some(prefix) = opening {
        out.push(Proposal {
            prefix,
            ..Default::default()
        });
    }
    if let Some(tuning) = active
        && b.round_state.act_point >= 2
    {
        out.push(Proposal {
            tuning,
            move_after_tuning: true,
            ..Default::default()
        });
    }
    if print && paid_burst {
        out.push(Proposal {
            print: 1,
            ..Default::default()
        });
    }
    if paid_burst || had_move {
        out.push(Proposal {
            bank: true,
            ..Default::default()
        });
    }
    out.extend(tunes.map(|tuning| Proposal {
        tuning,
        ..Default::default()
    }));
    let mut seen = HashSet::new();
    let mut alternatives = Vec::new();
    for op in openings {
        let Some(card) = op
            .param1
            .and_then(|i| b.managers.card.visible_card((i - 1) as usize))
        else {
            continue;
        };
        if !seen.insert((card.uid, card.skill_id, card.temp_card, op.to_id)) {
            continue;
        }
        let used = base.and_then(|p| {
            p.steps.iter().position(|s| {
                s.move_to.is_none()
                    && Some(s.uid) == card.uid
                    && Some(s.skill_id) == card.skill_id
                    && Some(s.target) == op.to_id
            })
        });
        if used == Some(0) {
            continue;
        }
        alternatives.push((
            used.is_some(),
            Proposal {
                prefix: vec![op],
                ..Default::default()
            },
        ));
    }
    alternatives.sort_by_key(|(used, _)| *used);
    let mut alternatives = alternatives.into_iter().map(|(_, p)| p);
    out.extend(alternatives.next());
    let mut targets = b
        .fight
        .defender
        .iter()
        .flat_map(|s| &s.entitys)
        .filter_map(|e| e.uid)
        .filter(|id| {
            b.managers.hp.current(*id) > 0
                && !base.is_some_and(|p| p.steps.iter().any(|s| s.target == *id))
        })
        .collect::<Vec<_>>();
    targets.sort_by_key(|id| Reverse(b.managers.hp.current(*id)));
    out.extend(targets.into_iter().take(2).map(|uid| Proposal {
        target: Some(uid),
        ..Default::default()
    }));
    out.extend(moves.map(|prefix| Proposal {
        prefix,
        ..Default::default()
    }));
    out.extend(alternatives);
    out
}

/// Reserve is a bounded tie-breaker in units of one typical turn. Only count
/// cards actually dealt. Extra AP and common moxie are not interchangeable.
fn future(before: &BattleRuntime, after: &BattleRuntime, plan: &mut RoundAdvice) -> i64 {
    let m = &after.managers;
    let pool = TargetPool::from_fight_with_catalog(m.catalog(), &after.fight);
    plan.resources = advice_presets::profiles(m, &pool);
    let mut reserve = advice_presets::reserve(m, &plan.resources);
    for actor in &pool.attacker_main {
        let uid = actor.uid;
        if m.hp.current(uid) <= 0 {
            continue;
        }
        let from = before.managers.ex_point.get(uid);
        let to = m.ex_point.get(uid);
        if from != to {
            plan.next_moxie.push((uid, from, to))
        }
        if m.ex_point.kind(uid) == 0 && actor.ex_skill > 0 {
            let cost = CardMechanic.required_ultimate_cost(m, actor).max(1);
            reserve += i64::from(to.clamp(0, cost)) * 90 / i64::from(cost);
        }
    }
    for card in m.card.hand().iter().chain(m.card.team_cards()) {
        let (Some(uid), Some(id)) = (card.uid, card.skill_id) else {
            continue;
        };
        let Some(actor) = pool.entity(uid) else {
            continue;
        };
        if m.hp.current(uid) <= 0
            || m.entity.team_type(uid) != Some(1)
            || !m.card.can_use_card(card)
            || card_skill_is_blocked(m, &after.catalog, uid, id)
        {
            continue;
        }
        if card.temp_card == Some(true) && card.card_type == Some(CardType::Skill3 as i32) {
            plan.next_precasts += 1;
        }
        if CardMechanic.is_ultimate(m, card, actor)
            && CardMechanic.ultimate_ready(m, actor)
            && !plan.next_ultimates.contains(&uid)
            && (after.round_state.act_point > 0
                || !CardMechanic.uses_action_point(card, uid, id, m, &after.catalog))
        {
            plan.next_ultimates.push(uid);
        } else if !card.temp_card.unwrap_or_default() {
            reserve += i64::from((m.catalog().card_skill_rank(card) - 1).clamp(0, 2)) * 35;
        }
    }
    // A banked ultimate together with a wave of printed cards can fund the
    // next burst. Resource values never supersede winning or keeping a team alive.
    let ults = plan.next_ultimates.len() as i64;
    let copies = plan.next_precasts.min(8) as i64;
    reserve + ults * 230 + copies * 60 + ults.min(2) * copies * 18
}

fn profiles(b: &BattleRuntime) -> Vec<(i32, usize, i32)> {
    let m = &b.managers;
    advice_presets::profiles(
        m,
        &TargetPool::from_fight_with_catalog(m.catalog(), &b.fight),
    )
}

impl Battle {
    pub fn advice_profiles(&self) -> Vec<(i32, usize, i32)> {
        profiles(self.runtime())
    }
    pub fn advice_qte(&self) -> Option<sonettobuf::ClothSkillInfo> {
        self.runtime()
            .plan_qte_auto(&AutoRoundRequest::default())?
            .cloth_skill
    }
    pub fn advise_round(&self) -> Vec<RoundAdvice> {
        self.advise_round_stream(|| false, |_| {})
    }

    pub fn advise_round_stream(
        &self,
        cancelled: impl Fn() -> bool,
        first: impl FnOnce(&RoundAdvice),
    ) -> Vec<RoundAdvice> {
        self.advise_cycle_stream(true, cancelled, first, |_| {})
    }

    /// One fast actionable line, the candidate set, then the deeper ranking.
    /// The caller can invalidate any phase without waiting for the whole search.
    pub fn advise_cycle_stream(
        &self,
        allow_tuning: bool,
        cancelled: impl Fn() -> bool,
        first: impl FnOnce(&RoundAdvice),
        comparing: impl FnOnce(Vec<RoundAdvice>),
    ) -> Vec<RoundAdvice> {
        let b = self.runtime();
        if cancelled()
            || b.is_finished()
            || b.outcome() != BattleOutcome::Unfinished
            || b.plan_qte_auto(&AutoRoundRequest::default()).is_some()
        {
            return vec![];
        }
        let start = Instant::now();
        let mut openings = vec![];
        let default = b.plan_with_mode(
            &AutoRoundRequest::default(),
            PlanMode::Advice(Some(&mut openings)),
        );
        if cancelled() {
            return vec![];
        }
        let mut options = Vec::new();
        let mut seen = vec![];
        let mut notify = Some(first);
        let mut add = |trial: Option<Trial>, options: &mut Vec<Trial>| {
            if let Some(trial) = trial {
                if (trial.plan.won || trial.plan.survivors > 0)
                    && !cancelled()
                    && let Some(send) = notify.take()
                {
                    send(&trial.plan);
                }
                options.push(trial);
            }
        };
        add(
            self.trial(b, default.opers.clone(), 0, vec![], &cancelled, &mut seen),
            &mut options,
        );
        if cancelled() {
            return vec![];
        }
        let requests = proposals(b, openings, options.first().map(|t| &t.plan), allow_tuning);
        for p in requests.into_iter().take(10) {
            if cancelled() {
                return vec![];
            }
            if options.len() >= 4
                || (options.len() >= 3 && start.elapsed() >= Duration::from_millis(680))
                || (options.len() >= 2 && start.elapsed() >= Duration::from_millis(1550))
                || (!options.is_empty() && start.elapsed() >= Duration::from_millis(2050))
            {
                break;
            }
            let trial = if p.print > 0 {
                self.trial(
                    b,
                    default.opers.clone(),
                    p.print,
                    vec![],
                    &cancelled,
                    &mut seen,
                )
            } else {
                self.try_line(p, &cancelled, &mut seen)
            };
            add(trial, &mut options);
        }
        if cancelled() {
            return vec![];
        }
        shortlist(options, start, allow_tuning, &cancelled, comparing)
    }

    fn try_line(
        &self,
        p: Proposal,
        cancelled: &dyn Fn() -> bool,
        seen: &mut Vec<(Vec<AdviceTuning>, Vec<BeginRoundOper>)>,
    ) -> Option<Trial> {
        let tuned;
        let mut actions = vec![];
        let mut prefix = p.prefix;
        let board = if p.tuning.is_empty() {
            self
        } else {
            (tuned, actions) = tuning::apply(self, &p.tuning, cancelled)?;
            let b = tuned.runtime();
            // Always regenerate indices from the actual post-tuning hand.
            if let Some(op) = universal_opening(&b.managers) {
                prefix = vec![op];
            } else if actions.iter().any(|s| s.skill_id == 30010201) {
                return None;
            } else if p.move_after_tuning {
                let ap = b.round_state.act_point;
                prefix = move_sequences(&b.managers, ap.saturating_sub(1).min(2))
                    .into_iter()
                    .next()?;
            }
            &tuned
        };
        let state = board.runtime();
        let req = AutoRoundRequest {
            opers: prefix,
            to_id: p.target,
        };
        let mode = if p.bank {
            PlanMode::Bank
        } else if p.preset != 0 {
            PlanMode::Preset(p.preset)
        } else {
            PlanMode::Advice(None)
        };
        let tail = state.plan_with_mode(&req, mode);
        let mut ops = req.opers;
        ops.extend(tail.opers);
        let mut result = board.trial(self.runtime(), ops, p.print, actions, cancelled, seen)?;
        result.plan.preset = p.preset;
        Some(result)
    }

    fn trial(
        &self,
        initial: &BattleRuntime,
        mut opers: Vec<BeginRoundOper>,
        print: usize,
        tuning: Vec<AdviceTuning>,
        cancelled: &dyn Fn() -> bool,
        seen: &mut Vec<(Vec<AdviceTuning>, Vec<BeginRoundOper>)>,
    ) -> Option<Trial> {
        if opers.is_empty() || cancelled() {
            return None;
        }
        let before = self.runtime();
        let mut candidate = self.clone();
        let state = candidate.runtime_mut();
        let m = &before.managers;
        m.catalog().extend_skill_roots(
            &mut state.catalog,
            m.card
                .hand()
                .iter()
                .chain(m.card.team_cards())
                .filter_map(|c| c.skill_id)
                .chain(opers.iter().filter_map(|op| op.param3)),
            std::iter::empty(),
        );
        advice_order::order_operations(m, &state.catalog, &mut opers);
        let steps = advice_steps(
            m,
            &state.catalog,
            before.round_state.act_point,
            &mut opers,
            print,
        )?;
        if !advice_order::order_valid(&steps, m, &state.catalog)
            || seen.iter().any(|(t, o)| *o == opers && *t == tuning)
            || cancelled()
        {
            return None;
        }
        let link = advice_links::explain(&steps, m, &state.catalog);
        state.advice_metrics = Some(Box::new(metrics::Metrics::start(initial)));
        seen.push((tuning.clone(), opers.clone()));
        let req = BeginRoundRequest {
            opers,
            devices_opers: before.conduit_operations(),
            auto_oper: Some(false),
        };
        begin_round_candidate(&mut candidate, req).ok()?;
        if cancelled() {
            return None;
        }
        let mut metrics = *candidate.runtime_mut().advice_metrics.take()?;
        let after = candidate.runtime();
        metrics.finish(&after.managers);
        let damage = |side| {
            after
                .managers
                .entity
                .registration_ordered_uids()
                .filter(|uid| after.managers.entity.team_type(*uid) == Some(side))
                .map(|uid| {
                    (after.managers.hp.total_damage_taken(uid)
                        - before.managers.hp.total_damage_taken(uid))
                    .max(0)
                })
                .sum()
        };
        let outcome = after.outcome();
        let mut plan = RoundAdvice {
            link,
            metrics,
            steps,
            tuning,
            cycle: vec![],
            hand_size: m.card.hand().len() + m.card.team_cards().len(),
            power_after: after.round_state.power,
            preset: 0,
            resources: vec![],
            damage: damage(2),
            incoming: damage(1),
            survivors: after
                .fight
                .attacker
                .iter()
                .flat_map(|s| &s.entitys)
                .filter_map(|e| e.uid)
                .filter(|uid| after.managers.hp.current(*uid) > 0)
                .count(),
            defeated: after
                .defeated_defender_count()
                .saturating_sub(before.defeated_defender_count()),
            score: i64::from(after.activity_score()) - i64::from(before.activity_score()),
            won: outcome == BattleOutcome::Victory,
            next_ultimates: vec![],
            next_moxie: vec![],
            next_precasts: 0,
            next_damage: None,
            next_sequence: vec![],
        };
        let more = outcome == BattleOutcome::Unfinished && !after.is_finished();
        let reserve = if more {
            future(initial, after, &mut plan) + i64::from(after.round_state.power.clamp(0, 99))
        } else {
            0
        };
        if let Some(r) = &mut plan.metrics.ritual {
            r.ready = plan.next_ultimates.len();
        }
        Some(Trial {
            plan,
            reserve,
            next: more.then_some(candidate),
            terminal_reserve: reserve,
        })
    }
}

impl Trial {
    fn forecast(&mut self, allow_tuning: bool, cancelled: &dyn Fn() -> bool) -> bool {
        let Some(board) = self.next.take() else {
            return false;
        };
        let b = board.runtime();
        if cancelled() || b.plan_qte_auto(&AutoRoundRequest::default()).is_some() {
            return false;
        }
        let previous = self.plan.cycle.last().unwrap_or(&self.plan);
        // Switch between preparation and burst according to the dealt hand.
        // Preserve rituals on the printing turn, then release them alongside
        // the volley. While rebuilding, consider enough moves to reach a ritual.
        use crate::engine::skill::behavior::classify::BehaviorKind;
        let print = previous.next_ultimates.iter().any(|&uid| {
            b.managers
                .entity
                .identity(uid)
                .and_then(|u| u.ex_skill)
                .and_then(|id| b.catalog.get(id))
                .is_some_and(|e| {
                    e.slots
                        .iter()
                        .any(|s| s.behavior.spec.kind == BehaviorKind::BufferflyRecordSkill)
                })
        });
        let burst = previous.next_precasts >= 4;
        let tag = previous.resources.first().map(|v| v.0).unwrap_or_default();
        let mut p = Proposal {
            // The generic print/volley branch already models the special
            // timing of natural and copied Butterfly spells.
            preset: if tag == advice_presets::GLOW && (burst || print) {
                0
            } else {
                tag
            },
            bank: print && !burst && previous.next_ultimates.len() > 1,
            ..Default::default()
        };
        if allow_tuning && (burst || print || previous.next_ultimates.is_empty()) {
            p.tuning = tuning::choices(b)
                .into_iter()
                .find(|v| {
                    v.iter()
                        .any(|(id, _)| matches!(id, 30010501 | 30010401 | 30010201 | 30010702))
                })
                .unwrap_or_default();
        }
        if tag == advice_presets::RITUAL && !previous.next_ultimates.is_empty() {
            p.preset = advice_presets::RITUAL_BURST;
        }
        if tag == advice_presets::COUNTER && advice_presets::incoming(&b.managers) > 0 {
            p.preset = if previous
                .resources
                .get(1)
                .is_some_and(|v| v.0 == advice_presets::RITUAL)
                && !previous.next_ultimates.is_empty()
            {
                advice_presets::COUNTER_RITUAL
            } else {
                advice_presets::COUNTER_COVER
            };
        }
        if tag == advice_presets::ELECTRIC
            && b.managers
                .field
                .get(1)
                .is_some_and(|f| f.next_upgrade_progress > f.progress)
        {
            p.preset = advice_presets::ELECTRIC_FIELD;
        }
        if tag == advice_presets::DEVICE {
            p.preset = advice_presets::DEVICE_EXACT
        }
        if p.tuning.is_empty() {
            if let Some(upgrade) = universal_opening(&b.managers) {
                p.prefix.push(upgrade);
            } else if !burst
                && !print
                && previous.next_ultimates.is_empty()
                && p.preset != advice_presets::COUNTER_COVER
            {
                p.prefix = move_sequences(
                    &b.managers,
                    b.round_state.act_point.saturating_sub(1).min(2),
                )
                .into_iter()
                .next()
                .unwrap_or_default();
            }
        }
        let fallback = !p.prefix.is_empty() || !p.tuning.is_empty() || p.bank || p.preset != 0;
        let mut seen = vec![];
        let Some(follow) = board.try_line(p, cancelled, &mut seen).or_else(|| {
            if !fallback || cancelled() {
                return None;
            }
            board.try_line(Proposal::default(), cancelled, &mut seen)
        }) else {
            return false;
        };
        if self.plan.cycle.is_empty() {
            self.plan.next_damage = Some(follow.plan.damage);
            self.plan.next_sequence = follow
                .plan
                .steps
                .iter()
                .filter(|s| s.move_to.is_none())
                .map(|s| (s.uid, s.skill_id))
                .collect();
        }
        self.terminal_reserve = follow.reserve;
        self.next = follow.next;
        self.plan.cycle.push(follow.plan);
        true
    }
}

fn payoff(plan: &RoundAdvice, score_stage: bool) -> i64 {
    if score_stage { plan.score } else { plan.damage }
}

// Rank alternatives on observed results. A clean device spend is useful only
// alongside genuine output. A zero-cost activation is never a perfect spend.
fn efficiency(plan: &RoundAdvice) -> i64 {
    let mut value = 0;
    // Damage is already in payoff. Credit only actual protection from hits,
    // never a number of assumed counters for a forecast enemy attack.
    if let Some(c) = plan.metrics.counter {
        let total = c.lost + c.absorbed;
        if total > 0 {
            value += 85 * c.absorbed / total;
        } else if c.attacks > 0 && c.during > 0 {
            // A mitigated hit can still trigger a real shield-backed response.
            value += 85;
        }
    }
    if let Some(d) = &plan.metrics.device {
        if d.exact && d.damage > 0 {
            value += 95
        }
        value += i64::from(d.paid.min(6)) * 6;
    }
    if let Some([_, after, next]) = plan.metrics.blood {
        value += i64::from(after.min(next).clamp(0, 40)) * 2;
    }
    if let Some([_, _, f]) = plan.metrics.electric {
        value += i64::from(f.level.clamp(0, 8)) * 12;
        if f.threshold > 0 {
            value += i64::from(f.progress.clamp(0, f.threshold)) * 35 / i64::from(f.threshold);
        }
    }
    value
}

fn shortlist(
    mut options: Vec<Trial>,
    start: Instant,
    allow_tuning: bool,
    cancelled: &dyn Fn() -> bool,
    comparing: impl FnOnce(Vec<RoundAdvice>),
) -> Vec<RoundAdvice> {
    // Compare resource gains on the scale of this very encounter. An increase
    // in ready ultimates can outweigh a small immediate damage difference.
    let score_stage = options.iter().any(|t| t.plan.score > 0);
    let impromptu = |p: &RoundAdvice| p.metrics.impromptu.as_ref().map_or(0, |v| v.total);
    let scale = options
        .iter()
        .map(|t| payoff(&t.plan, score_stage))
        .max()
        .unwrap_or(0)
        .max(1);
    options.sort_by_key(|t| {
        let p = &t.plan;
        let value = i128::from(payoff(p, score_stage)) * 1000
            + i128::from(scale) * i128::from(t.reserve + efficiency(p));
        Reverse((
            p.won,
            p.survivors,
            impromptu(p),
            value,
            p.defeated,
            p.damage,
            Reverse(p.incoming),
        ))
    });
    let Some(best) = options.first() else {
        return vec![];
    };
    let won = best.plan.won;
    let alive = best.plan.survivors > 0;
    options.retain(|t| (!won || t.plan.won) && (!alive || t.plan.survivors > 0));
    // Preserve order-sensitive outcomes while collapsing equivalent slots.
    let mut seen = HashSet::new();
    options.retain(|t| {
        let p = &t.plan;
        let mut shape = p
            .steps
            .iter()
            .map(|s| {
                (
                    s.uid,
                    s.skill_id,
                    s.target,
                    s.choice,
                    s.choice_uid,
                    s.move_to.is_some(),
                )
            })
            .collect::<Vec<_>>();
        shape.sort_unstable();
        seen.insert((
            shape,
            p.tuning
                .iter()
                .map(|s| (s.skill_id, s.target))
                .collect::<Vec<_>>(),
            p.damage,
            p.score,
            p.incoming,
            (
                t.reserve,
                impromptu(p),
                p.metrics.ritual,
                p.metrics.counter,
                p.metrics
                    .liang
                    .as_ref()
                    .map(|v| (v.claws.clone(), v.remaining, v.claw_damage)),
                p.metrics
                    .device
                    .as_ref()
                    .map(|v| (v.spent, v.left, v.casts)),
            ),
            p.next_moxie.clone(),
            p.next_ultimates.clone(),
        ))
    });
    // Keep both a no-tuning route and a meaningful alternative when possible.
    if options.len() > 2 {
        // The leading two go on to the deep search. Preserve a direct
        // alternative even if several tuned hands have attractive reserves.
        if options.iter().take(2).all(|t| !t.plan.tuning.is_empty())
            && let Some(i) = (2..options.len()).find(|&i| options[i].plan.tuning.is_empty())
        {
            options.swap(1, i);
        }
        if options[..2].iter().all(|t| t.plan.tuning.is_empty())
            && let Some(i) = (2..options.len()).find(|&i| !options[i].plan.tuning.is_empty())
        {
            options.swap(2, i);
        } else if let Some(i) = (2..options.len()).find(|&i| {
            // Keep a distinct follow-up as an alternative without displacing
            // the highest-ranked pair or running another trial.
            let trial = &options[i].plan;
            trial.survivors == options[0].plan.survivors
                && trial.metrics.liang.as_ref().is_some_and(|v| {
                    !v.claws.is_empty()
                        && options[..2].iter().all(|t| {
                            t.plan
                                .metrics
                                .liang
                                .as_ref()
                                .is_none_or(|l| l.claws != v.claws)
                        })
                })
        }) {
            options.swap(2, i);
        } else if let Some(i) = (2..options.len()).find(|&i| {
            options[i]
                .plan
                .steps
                .iter()
                .filter(|s| s.move_to.is_some())
                .count()
                > 1
        }) {
            options.swap(2, i);
        }
        options.truncate(3);
    }
    if !won && !cancelled() {
        comparing(options.iter().map(|t| t.plan.clone()).collect());
        // Iterative deepening: only publish a new order after a comparable
        // horizon. A terminal victory/defeat never requires synthetic turns.
        for depth in 1..=3 {
            let deadline = Duration::from_millis(match depth {
                1 => 3250,
                2 => 4550,
                _ => 5500,
            });
            let count = if depth == 1 && start.elapsed() < Duration::from_millis(1100) {
                options.len()
            } else {
                options.len().min(2)
            };
            let mut complete = true;
            for t in options.iter_mut().take(count) {
                if cancelled() {
                    return vec![];
                }
                if t.next.is_none() {
                    continue;
                }
                if start.elapsed() >= deadline || !t.forecast(allow_tuning, cancelled) {
                    complete = false;
                    break;
                }
            }
            if !complete {
                break;
            }
            options[..count].sort_by_key(|t| {
                let p = &t.plan;
                let end = p.cycle.last().unwrap_or(p);
                let mut total = i128::from(payoff(p, score_stage)) * 1000
                    + i128::from(scale) * i128::from(efficiency(p));
                for (q, w) in p.cycle.iter().zip([850, 720, 610]) {
                    total += i128::from(payoff(q, score_stage)) * w
                }
                total += i128::from(scale) * i128::from((t.terminal_reserve / 10).clamp(0, 100));
                Reverse((
                    p.survivors,
                    end.won,
                    end.survivors,
                    impromptu(p),
                    total,
                    p.defeated,
                    t.reserve,
                ))
            });
            if options
                .first()
                .is_some_and(|t| t.plan.cycle.last().is_some_and(|q| q.won))
            {
                break;
            }
        }
    }
    if cancelled() {
        return vec![];
    }
    options.into_iter().map(|t| t.plan).collect()
}
