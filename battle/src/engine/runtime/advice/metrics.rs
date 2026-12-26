//! Only installed on a disposable recommendation trial. Measurements are
//! taken at phase boundaries, before end-of-turn cleanup can erase them.
use super::*;
use crate::engine::{
    event::payload::BattleEvent,
    manager::{BattleManagers, conduit::ConduitChange},
    mechanic::bloodtithe,
    runtime::{drain::DrainResult, executor::RuleOutcome},
    skill::{
        action::{SkillExecutionMode, SkillPhase},
        buff_act::{self, red_or_blue_count, registry::BuffActKind},
    },
};
use serde::Serialize;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metrics {
    /// Before the decision, immediately after our plays, next decision.
    pub blood: Option<[i32; 3]>,
    pub electric: Option<[Field; 3]>,
    pub device: Option<Device>,
    pub impromptu: Option<Impromptu>,
    pub liang: Option<Liang>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ritual: Option<Ritual>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counter: Option<Counter>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize)]
pub struct Ritual {
    pub casts: i32,
    pub spent: i32,
    pub damage: i64,
    pub ready: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize)]
pub struct Counter {
    pub forecast: usize,
    pub attacks: i32,
    /// Non-hand ripostes, including team mechanics that can fire at settlement.
    pub triggered: i32,
    /// Subset resolved while the enemy action queue was executing.
    pub during: i32,
    pub proactive: i32,
    pub damage: i64,
    pub absorbed: i64,
    pub lost: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Field {
    pub level: i32,
    pub progress: i32,
    pub threshold: i32,
    pub duration: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Device {
    pub energy: i32,
    pub spent: i32,
    pub left: i32,
    pub casts: i32,
    pub paid: i32,
    pub damage: i64,
    pub exact: bool,
    /// One entry per skill activation, including reductions and free casts.
    pub costs: Vec<i32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Impromptu {
    pub points: i32,
    pub hits: i32,
    pub rate: i32,
    pub total: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Liang {
    #[serde(skip)]
    uid: i64,
    #[serde(skip)]
    skills: [i32; 3],
    /// Positions in consumption order. 1 peace, 2 justice, 3 overlap.
    pub colors: Vec<i32>,
    pub initial: [i32; 2],
    pub remaining: [i32; 2],
    /// Ordered follow-ups. 0 justice, 1 peace, 2 balance.
    pub claws: Vec<usize>,
    /// One-based positions in the played-card stream, excluding moves.
    pub triggers: Vec<usize>,
    /// Direct hits from the configured follow-up skills, including shields.
    pub claw_damage: i64,
    pub threshold: i32,
}

fn field(m: &BattleManagers) -> Field {
    m.field
        .get(1)
        .filter(|f| f.terminal_progress > 0 || f.next_upgrade_progress > 0)
        .map(|f| Field {
            level: f.level,
            progress: f.progress,
            threshold: f.next_upgrade_progress,
            duration: f.definition.duration,
        })
        .unwrap_or_default()
}
fn blood(m: &BattleManagers) -> Option<i32> {
    m.gauge.get(bloodtithe::rule::key(1)).map(|s| s.current)
}
fn damage(m: &BattleManagers) -> i64 {
    m.entity
        .registration_ordered_uids()
        .filter(|id| m.entity.team_type(*id) == Some(2))
        .map(|id| m.hp.total_damage_taken(id))
        .sum()
}
fn points(m: &BattleManagers, uid: i64) -> [i32; 2] {
    [
        red_or_blue_count::points_twice(m, uid, 2),
        red_or_blue_count::points_twice(m, uid, 1),
    ]
}

impl Metrics {
    pub(super) fn start(b: &BattleRuntime) -> Self {
        let m = &b.managers;
        let liang = b
            .fight
            .attacker
            .iter()
            .flat_map(|t| &t.entitys)
            .find(|e| e.model_id == Some(3110) && e.uid.is_some_and(|u| m.hp.current(u) > 0))
            .and_then(|e| {
                let uid = e.uid?;
                let f = m
                    .buff
                    .active_features_for_owner(&m.hp, uid)
                    .into_iter()
                    .find(|v| buff_act::is_kind(v, BuffActKind::RedOrBlueCount))?;
                let [_, base, red, green, tie, ..] = f.values.as_slice() else {
                    return None;
                };
                let threshold = base
                    .saturating_add(
                        m.buff
                            .buff_act_scalar(uid, BuffActKind::RedOrBlueChangeTrigger),
                    )
                    .max(1);
                Some(Liang {
                    uid,
                    skills: [*red, *green, *tie],
                    threshold,
                    initial: points(m, uid),
                    ..Default::default()
                })
            });
        let start = field(m);
        Self {
            blood: blood(m).map(|v| [v; 3]),
            electric: (start != Field::default()).then_some([start; 3]),
            liang,
            ..Default::default()
        }
    }
    pub(crate) fn before_actions(&mut self, m: &BattleManagers, pool: &TargetPool) {
        use advice_presets::{COUNTER, RITUAL, incoming, track_role};
        if track_role(m, pool, RITUAL) {
            self.ritual = Some(Ritual::default());
        }
        if track_role(m, pool, COUNTER) {
            self.counter = Some(Counter {
                forecast: incoming(m),
                ..Default::default()
            });
        }
    }

    // Count completed actions once. A multi-target hit is one cast, and
    // spending an AP on a counter-class attack is distinct from a reaction.
    pub(crate) fn actions(&mut self, m: &BattleManagers, drain: &DrainResult, enemy_queue: bool) {
        use crate::engine::skill::condition::extra::ExtraSkillKind;
        if self.counter.is_none() && self.ritual.is_none() {
            return;
        }
        for event in &drain.events {
            match event {
                BattleEvent::UltimateMoxiePaid(p) if p.team == 1 => {
                    if let Some(r) = &mut self.ritual {
                        r.spent = r.spent.saturating_add(p.amount.max(0));
                    }
                }
                BattleEvent::AllyAction(a) if m.entity.team_type(a.source_uid) == Some(1) => {
                    if let Some(r) = &mut self.ritual
                        && m.catalog().skill_is_big(a.skill_id)
                    {
                        r.casts += 1;
                        r.damage += i64::from(a.damage_amount.max(0));
                    }
                    if let Some(c) = &mut self.counter
                        && a.extra_skill_kind == ExtraSkillKind::Riposte.id()
                    {
                        if a.card_index > 0 && a.mode == SkillExecutionMode::Active {
                            c.proactive += 1;
                        } else {
                            c.triggered += 1;
                            c.during += i32::from(enemy_queue);
                            c.damage += i64::from(a.damage_amount.max(0));
                        }
                    }
                }
                BattleEvent::AllyAction(a)
                    if a.is_attack && m.entity.team_type(a.source_uid) == Some(2) =>
                {
                    if let Some(c) = &mut self.counter {
                        c.attacks += 1;
                    }
                }
                BattleEvent::Hit(h)
                    if self.counter.is_some()
                        && m.entity.team_type(h.source_uid) == Some(2)
                        && m.entity.team_type(h.target_uid) == Some(1) =>
                {
                    if let Some(c) = &mut self.counter {
                        c.absorbed += i64::from(h.shield_absorbed.max(0));
                        c.lost += i64::from(h.amount.max(0));
                    }
                }
                _ => {}
            }
        }
    }
    pub(crate) fn after_cards(
        &mut self,
        m: &BattleManagers,
        player: &DrainResult,
        imp: Option<(i32, i32, i32)>,
    ) {
        if let Some(v) = blood(m) {
            self.blood.get_or_insert([0; 3])[1] = v
        }
        let f = field(m);
        if f != Field::default() || self.electric.is_some() {
            self.electric.get_or_insert([Field::default(); 3])[1] = f;
        }
        self.impromptu = imp.map(|(points, hits, rate)| Impromptu {
            points,
            hits,
            rate,
            total: i64::from(hits) * i64::from(rate),
        });
        if m.conduit
            .devices()
            .any(|d| m.entity.team_type(d.uid) == Some(1))
        {
            self.device = Some(Device {
                energy: m.conduit.remaining(1),
                damage: damage(m),
                ..Default::default()
            });
        }
        if let Some(l) = self.liang.as_mut() {
            for event in &player.events {
                match event {
                    BattleEvent::SkillAction(a)
                        if a.phase == SkillPhase::Immediate && a.source_uid == l.uid =>
                    {
                        if let Some(i) = l.skills.iter().position(|id| *id == a.skill_id) {
                            l.claws.push(i);
                            l.triggers.push(l.colors.len());
                        }
                    }
                    BattleEvent::Hit(h)
                        if h.source_uid == l.uid
                            && l.skills.contains(&h.skill_id)
                            && m.entity.team_type(h.target_uid) == Some(2) =>
                    {
                        l.claw_damage += i64::from(h.amount) + i64::from(h.shield_absorbed);
                    }
                    BattleEvent::AllyAction(a)
                        if a.card_index > 0 && a.mode == SkillExecutionMode::Active =>
                    {
                        if let Some(c) =
                            m.card.played().iter().find(|c| {
                                c.card_index == a.card_index && c.caster_uid == a.source_uid
                            })
                        {
                            l.colors.push(c.card.area_red_or_blue.unwrap_or_default());
                        }
                    }
                    _ => {}
                }
            }
            l.remaining = points(m, l.uid);
        }
    }
    pub(crate) fn after_devices(&mut self, m: &BattleManagers, conduit: &DrainResult) {
        let Some(d) = self.device.as_mut() else {
            return;
        };
        d.damage = damage(m).saturating_sub(d.damage).max(0);
        d.left = m.conduit.remaining(1);
        for outcome in &conduit.outcomes {
            if let RuleOutcome::Conduit(ConduitChange::SkillBegan {
                team: 1,
                power_id,
                spent,
                ..
            }) = outcome
            {
                let cost = if *power_id == 999 { 0 } else { (*spent).max(0) };
                d.casts += 1;
                d.paid += i32::from(cost > 0);
                d.spent = d.spent.saturating_add(cost);
                d.costs.push(cost);
            }
        }
        d.exact = d.paid > 0 && d.left == 0 && d.spent >= d.energy;
    }
    pub(super) fn finish(&mut self, m: &BattleManagers) {
        if let Some(v) = &mut self.blood {
            v[2] = blood(m).unwrap_or_default()
        }
        let f = field(m);
        if f != Field::default() || self.electric.is_some() {
            self.electric.get_or_insert([Field::default(); 3])[2] = f;
        }
    }
}
