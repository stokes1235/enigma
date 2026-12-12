//! Stress occupies power lane 3 in the Dusks rules. Ordinary fights do not
//! seed that lane, so equipping a psychube alone must not start a stress cycle.
use crate::engine::{
    event::payload::BattleEvent,
    manager::{
        BattleManagers,
        entity::RosterLane,
        eureka::{EurekaChange, EurekaChanges, PowerType},
    },
    runtime::determinism::RoundDeterminism,
    skill::{
        action::{SkillInvocation, SkillRequest, SkillTarget},
        buff_act::registry::BuffActKind,
        effect::{SkillEffectCatalog, SkillEffectSlot},
        rule::output::RuleOp,
        subscriber::{BuffActSubscriber, SkillSubscriber},
    },
};

// stress_const 1 and 3, stress_rule 100131. The 638xxx arguments use
// 3 for meltdown and 4 for focus.
pub(crate) const STRESS_THRESHOLD: i32 = 50;
const BASE_MELTDOWN: i32 = 800;
const BASE_FOCUS: i32 = 200;
pub(crate) const FOCUS_SKILL: i32 = 38100131;
const MELTDOWN: i32 = 3;
const FOCUS: i32 = 4;

pub(crate) fn recipient(managers: &BattleManagers, uid: i64) -> Option<i64> {
    if managers.hp.current(uid) <= 0 || managers.entity.roster_lane(uid) != Some(RosterLane::Main) {
        return None;
    }
    let team = managers.entity.team_type(uid)?;
    let absorbs = |other| {
        managers.entity.team_type(other) == Some(team)
            && managers.entity.roster_lane(other) == Some(RosterLane::Main)
            && managers.hp.current(other) > 0
            && managers
                .buff
                .has_buff_act_kind(other, BuffActKind::AbsorbTeammateAddStress)
    };
    std::iter::once(uid)
        .chain(managers.entity.ordered_uids())
        .find(|&other| absorbs(other))
}

pub(crate) fn redirect(managers: &mut BattleManagers, change: &mut EurekaChange) {
    let power_id = PowerType::Stress.id();
    if change.power_id != power_id || change.delta <= 0 {
        return;
    }
    let uid = change.target_uid;
    let Some(wearer) = recipient(managers, uid) else {
        return;
    };
    let team = managers.entity.team_type(uid);
    // Some encounters introduce stress with a 60077 skill instead of
    // seeding a bar on each character. Never infer it from an enemy's bar.
    if change.origin.key.opcode != 60077
        && managers.eureka.get(uid, power_id).max <= 0
        && managers.eureka.get(wearer, power_id).max <= 0
    {
        return;
    }
    for actor in managers.entity.ordered_uids() {
        if managers.entity.team_type(actor) == team
            && managers.entity.roster_lane(actor) == Some(RosterLane::Main)
            && managers.eureka.get(actor, power_id).max <= 0
        {
            managers.eureka.add_max(actor, power_id, STRESS_THRESHOLD);
        }
    }
    change.target_uid = wearer;
}

pub(crate) fn resolution(
    managers: &BattleManagers,
    changes: &EurekaChanges,
    random: &mut RoundDeterminism,
) -> Option<BattleEvent> {
    let EurekaChanges::Changed { change, .. } = changes else {
        return None;
    };
    if change.power_id != PowerType::Stress.id()
        || change.before >= STRESS_THRESHOLD
        || change.after < STRESS_THRESHOLD
        || managers.hp.current(change.target_uid) <= 0
    {
        return None;
    }
    let target_uid = change.target_uid;
    let weight = |base: i32, index| {
        (base
            + managers.buff.buff_act_argument_scalar(
                target_uid,
                BuffActKind::MeltdownResoluteChange,
                index,
            ))
        .clamp(0, 1000)
    };
    let focus = weight(BASE_FOCUS, 1);
    let meltdown = weight(BASE_MELTDOWN, 0);
    let focused =
        focus > 0 && (meltdown == 0 || random.roll_permille(focus * 1000 / (focus + meltdown)));
    Some(BattleEvent::StressResolved {
        target_uid,
        outcome: if focused { FOCUS } else { MELTDOWN },
    })
}

// Tables use parallel 214/215 slots for the same effect. The simulation
// publishes one committed resolution, so retain one copy of each such pair.
pub(crate) fn retain_unique(slots: &mut Vec<SkillSubscriber>, catalog: &SkillEffectCatalog) {
    let mut seen: Vec<((i64, i32), i32, &SkillEffectSlot)> = Vec::new();
    slots.retain(|sub| {
        let Some(slot) = sub
            .slot_index
            .and_then(|index| catalog.get(sub.skill_id)?.slots.get(index))
        else {
            return true;
        };
        let key = (sub.owner_uid, sub.skill_id);
        let opcode = sub.key.definition.opcode;
        let duplicate = seen.iter().any(|&(other, trigger, candidate)| {
            other == key
                && trigger != opcode
                && slot.behavior.spec == candidate.behavior.spec
                && slot.behavior.raw_args == candidate.behavior.raw_args
                && slot.target == candidate.target
                && slot.condition_target == candidate.condition_target
                && slot.conditions.len() == candidate.conditions.len()
                && slot
                    .conditions
                    .iter()
                    .zip(&candidate.conditions)
                    .all(|(a, b)| a.type_name == b.type_name && a.raw_args == b.raw_args)
        });
        if !duplicate {
            seen.push((key, opcode, slot));
        }
        !duplicate
    });
}

pub(crate) fn focus_action(sub: &BuffActSubscriber, event: &BattleEvent) -> Option<Vec<RuleOp>> {
    let BattleEvent::StressResolved {
        target_uid,
        outcome: FOCUS,
    } = event
    else {
        return Some(Vec::new());
    };
    if *target_uid != sub.owner_uid || !sub.owner_alive {
        return Some(Vec::new());
    }
    let mut cast = SkillInvocation::from(SkillRequest {
        source_uid: *target_uid,
        skill_id: FOCUS_SKILL,
    });
    cast.target = SkillTarget::Explicit(*target_uid);
    Some(vec![RuleOp::Skill(cast)])
}
