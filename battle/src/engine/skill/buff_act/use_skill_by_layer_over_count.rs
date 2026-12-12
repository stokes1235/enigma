use crate::engine::{
    event::payload::BattleEvent,
    skill::{
        action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
        condition::extra::ExtraSkillKind,
        rule::output::RuleOp,
        subscriber::BuffActSubscriber,
    },
};

// The two comma-separated lists are parallel. Keep their boundaries intact
// so a malformed threshold list cannot shift an ID into the wrong tier.
pub fn parse(cells: &[String]) -> Option<Vec<i32>> {
    let [buff_type, thresholds, casts, target] = cells else {
        return None;
    };
    if thresholds != "1,2,3,4" || casts.split(',').count() != 4 {
        return None;
    }
    let mut args = vec![buff_type.parse().ok()?, 1, 2, 3, 4];
    for cast in casts.split(',') {
        args.push(cast.parse().ok()?);
    }
    args.push(target.parse().ok()?);
    Some(args)
}

pub fn skills(args: &[i32]) -> Option<&[i32]> {
    let [buff_type, 1, 2, 3, 4, first, second, third, fourth, 0 | 1] = args else {
        return None;
    };
    (*buff_type > 0 && [first, second, third, fourth].iter().all(|id| **id > 0))
        .then_some(&args[5..9])
}

pub fn supports(args: &[i32]) -> bool {
    skills(args).is_some()
}

pub fn rule_ops(subscriber: &BuffActSubscriber, event: &BattleEvent) -> Option<Vec<RuleOp>> {
    let BattleEvent::AllyAction(action) = event else {
        return None;
    };
    let casts = skills(&subscriber.args)?;
    if !subscriber.owner_alive || action.source_uid != subscriber.owner_uid {
        return Some(Vec::new());
    }
    let removed = action
        .removed_self_buff_types
        .iter()
        .filter(|&&id| id == subscriber.args[0])
        .count();
    if removed == 0 {
        return Some(Vec::new());
    }
    let mut invocation = SkillInvocation::from(SkillRequest {
        source_uid: subscriber.owner_uid,
        skill_id: casts[removed.min(casts.len()) - 1],
    });
    if subscriber.args[9] == 1 {
        invocation.target = SkillTarget::Explicit(subscriber.owner_uid);
    } else {
        invocation.target = SkillTarget::Explicit(action.target_uid);
        invocation.extra_skill_kind = Some(ExtraSkillKind::FollowUp);
        invocation.mode = SkillExecutionMode::Active;
    }
    Some(vec![RuleOp::Skill(invocation)])
}
