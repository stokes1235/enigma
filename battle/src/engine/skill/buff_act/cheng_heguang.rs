use crate::engine::{
    event::payload::BattleEvent,
    manager::{BattleManagers, buff::ActiveBuffFeature},
    skill::{
        action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
        condition::extra::ExtraSkillKind,
        rule::output::RuleOp,
        subscriber::BuffActSubscriber,
        target::TargetPool,
    },
};

use super::{BuffActRuleOp, registry::BuffActKind};

pub(super) fn ally_attack(
    managers: &BattleManagers,
    pool: &TargetPool,
    subscriber: &BuffActSubscriber,
    event: &BattleEvent,
) -> Option<Vec<BuffActRuleOp>> {
    let BattleEvent::AllyAction(action) = event else {
        return None;
    };
    let [3, skill_id, limit] = subscriber.args.as_slice() else {
        return None;
    };
    let owner_uid = subscriber.owner_uid;
    let key = subscriber.key.definition;
    if !action.is_attack
        || action.source_uid == owner_uid
        || pool.team_type(action.source_uid) != Some(subscriber.team_type)
        || pool.team_type(action.target_uid).is_none_or(|team| team == subscriber.team_type)
        || !can_cast(managers, pool, subscriber)
        || !managers.buff.has_buff_act_kind(owner_uid, BuffActKind::AttrAsHalo)
        || !managers.can_fire_buff_act(owner_uid, subscriber.buff_uid, key, *limit)
    {
        return Some(Vec::new());
    }
    Some(vec![
        BuffActRuleOp::causing(RuleOp::MarkBuffActFired {
            owner_uid,
            buff_uid: subscriber.buff_uid,
            key,
        }),
        BuffActRuleOp::subscriber_from_owner(follow_up(
            owner_uid,
            *skill_id,
            SkillTarget::Explicit(action.target_uid),
        )),
    ])
}

pub(super) fn round_start(
    managers: &BattleManagers,
    pool: &TargetPool,
    subscriber: &BuffActSubscriber,
    event: &BattleEvent,
) -> Option<Vec<RuleOp>> {
    let [skill_id, 2, target_rule, 0, 0] = subscriber.args.as_slice() else {
        return None;
    };
    if !matches!(event, BattleEvent::RoundStart) || !can_cast(managers, pool, subscriber) {
        return Some(Vec::new());
    }
    Some(vec![follow_up(
        subscriber.owner_uid,
        *skill_id,
        SkillTarget::LogicRule(*target_rule),
    )])
}

fn can_cast(
    managers: &BattleManagers,
    pool: &TargetPool,
    subscriber: &BuffActSubscriber,
) -> bool {
    subscriber.owner_alive
        && !pool.is_reserve(subscriber.owner_uid)
        && pool.enemies(subscriber.owner_uid, false).iter().any(|enemy| {
            managers.hp.current(enemy.uid) > 0
        })
}

fn follow_up(owner_uid: i64, skill_id: i32, target: SkillTarget) -> RuleOp {
    let mut invocation = SkillInvocation::from(SkillRequest {
        source_uid: owner_uid,
        skill_id,
    });
    invocation.target = target;
    invocation.mode = SkillExecutionMode::Active;
    invocation.extra_skill_kind = Some(ExtraSkillKind::FollowUp);
    RuleOp::Skill(invocation)
}

pub(crate) fn extra_action_damage_bonus(
    features: &[ActiveBuffFeature],
    pool: &TargetPool,
    uid: i64,
) -> i32 {
    let Some(team) = pool.team_type(uid) else {
        return 0;
    };
    features
        .iter()
        .filter(|feature| {
            feature.team_type == team
                && feature.owner_alive
                && !pool.is_reserve(feature.owner_uid)
                && super::is_kind(feature, BuffActKind::AttrAsHalo)
        })
        .filter_map(|feature| {
            let [_, 219, rate] = feature.values.as_slice() else {
                return None;
            };
            Some(rate.saturating_mul(feature.amount.max(1)))
        })
        .sum()
}
