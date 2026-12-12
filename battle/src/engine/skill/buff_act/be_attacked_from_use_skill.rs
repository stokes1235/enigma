use crate::engine::{
    event::payload::BattleEvent,
    manager::BattleManagers,
    skill::{
        action::{SkillInvocation, SkillRequest, SkillTarget},
        rule::output::RuleOp,
        subscriber::BuffActSubscriber,
        target::TargetPool,
    },
};

pub fn rule_ops(
    managers: &BattleManagers,
    pool: &TargetPool,
    subscriber: &BuffActSubscriber,
    event: &BattleEvent,
) -> Option<Vec<RuleOp>> {
    let BattleEvent::Hit(hit) = event else {
        return None;
    };
    let &[threshold, skill_id, limit] = subscriber.args.as_slice() else {
        return None;
    };
    let source_uid = subscriber.source_uid;
    let target_uid = subscriber.owner_uid;
    let current = managers.hp.current(target_uid);
    let key = subscriber.key.definition;
    // Each ally has a separate halo child. All children spend the applier's
    // common quota, even if a new ally enters mid-round.
    if hit.target_uid != target_uid
        || current <= 0
        || managers.hp.current(source_uid) <= 0
        || pool.team_type(hit.source_uid) == pool.team_type(target_uid)
        || i64::from(current) * 1000
            >= i64::from(managers.hp.max(target_uid)) * i64::from(threshold)
        || !managers.can_fire_buff_act(source_uid, 0, key, limit)
    {
        return Some(Vec::new());
    }
    let mut invocation = SkillInvocation::from(SkillRequest {
        source_uid,
        skill_id,
    });
    invocation.target = SkillTarget::Explicit(target_uid);
    Some(vec![
        RuleOp::MarkBuffActFired {
            owner_uid: source_uid,
            buff_uid: 0,
            key,
        },
        RuleOp::Skill(invocation),
    ])
}
