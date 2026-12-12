use crate::engine::{
    event::{kind::EventKind, payload::BattleEvent},
    manager::{
        BattleManagers,
        buff::{BuffChangeDuration, BuffCommand, BuffRemove, BuffRemoveSelector, BuffSelector},
    },
    skill::{
        action::{SkillInvocation, SkillRequest, SkillTarget},
        rule::{
            CommandOrigin,
            output::{BattleCommand, RuleOp},
        },
        subscriber::BuffActSubscriber,
        target::TargetPool,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtectionRoundEnd {
    origin: CommandOrigin,
    source: i64,
    holder: i64,
    buff_uid: i64,
    skill_id: i32,
    remaining_casts: i32,
}

impl ProtectionRoundEnd {
    pub(crate) fn next_cast(self, managers: &BattleManagers, pool: &TargetPool) -> Vec<RuleOp> {
        if managers.terminal_outcome().is_some()
            || managers.hp.current(self.source) <= 0
            || managers.hp.current(self.holder) <= 0
        {
            return Vec::new();
        }
        let duration = managers
            .buff
            .snapshot(self.holder, self.buff_uid)
            .and_then(|buff| buff.duration)
            .unwrap_or_default();
        if duration <= 0 || self.remaining_casts <= 0 {
            return Vec::new();
        }
        let Some(target) = pool
            .enemies(self.holder, true)
            .iter()
            .filter(|enemy| managers.hp.current(enemy.uid) > 0)
            .min_by_key(|enemy| (managers.hp.current(enemy.uid), enemy.position))
            .map(|enemy| enemy.uid)
        else {
            return Vec::new();
        };
        let mut ops = protection_cast(
            self.origin,
            self.source,
            self.holder,
            self.buff_uid,
            self.skill_id,
            target,
            duration,
        );
        if self.remaining_casts > 1 && duration > 1 {
            ops.push(RuleOp::ProtectionRoundEnd(Self {
                remaining_casts: self.remaining_casts - 1,
                ..self
            }));
        }
        ops
    }
}

pub fn rule_ops(
    managers: &BattleManagers,
    pool: &TargetPool,
    subscriber: &BuffActSubscriber,
    event: &BattleEvent,
) -> Option<Vec<RuleOp>> {
    let [skill_id] = subscriber.args.as_slice() else {
        return None;
    };
    let source = subscriber.source_uid;
    let holder = subscriber.owner_uid;
    if source == 0 || managers.hp.current(source) <= 0 || managers.hp.current(holder) <= 0 {
        return Some(Vec::new());
    }
    let duration = managers
        .buff
        .snapshot(holder, subscriber.buff_uid)?
        .duration
        .unwrap_or_default();
    if duration <= 0 {
        return Some(Vec::new());
    }
    let origin = super::command_origin(subscriber)?;
    if matches!(
        event,
        BattleEvent::Kind(EventKind::RoundEndEntitySettlement)
    ) {
        return Some(vec![RuleOp::ProtectionRoundEnd(ProtectionRoundEnd {
            origin,
            source,
            holder,
            buff_uid: subscriber.buff_uid,
            skill_id: *skill_id,
            remaining_casts: managers
                .buff
                .protection_round_end_casts(subscriber.buff_uid),
        })]);
    }
    let target = match event {
        BattleEvent::SkillAction(action) if action.is_attack => {
            // A triggered Liang attack cannot recursively trigger its own protection.
            if action.source_uid == source && action.card_index == 0 {
                return Some(Vec::new());
            }
            if action.source_uid == holder {
                action
                    .attacked_target_uids
                    .iter()
                    .copied()
                    .find(|uid| managers.hp.current(*uid) > 0)
            } else if action.attacked_target_uids.contains(&holder) {
                Some(action.source_uid)
            } else {
                None
            }
        }
        _ => None,
    };
    let Some(target) = target.filter(|uid| {
        managers.hp.current(*uid) > 0 && pool.team_type(*uid) != pool.team_type(holder)
    }) else {
        return Some(Vec::new());
    };
    Some(protection_cast(
        origin,
        source,
        holder,
        subscriber.buff_uid,
        *skill_id,
        target,
        duration,
    ))
}

fn protection_cast(
    origin: CommandOrigin,
    source: i64,
    holder: i64,
    buff_uid: i64,
    skill_id: i32,
    target: i64,
    duration: i32,
) -> Vec<RuleOp> {
    let mut invocation = SkillInvocation::from(SkillRequest {
        source_uid: source,
        skill_id,
    });
    invocation.target = SkillTarget::Explicit(target);
    let consume = if duration == 1 {
        BuffCommand::Remove(BuffRemove {
            origin,
            target_uid: holder,
            selector: BuffRemoveSelector::Uid(buff_uid),
        })
    } else {
        BuffCommand::ChangeDuration(BuffChangeDuration {
            origin,
            target_uid: holder,
            selector: BuffSelector::Uid(buff_uid),
            delta: -1,
        })
    };
    vec![
        RuleOp::Skill(invocation),
        RuleOp::Command(BattleCommand::Buff(consume)),
    ]
}
