use crate::engine::{
    event::payload::BattleEvent,
    manager::buff::{BuffCommand, BuffGrant},
    runtime::determinism::RoundDeterminism,
    skill::{
        effect::SkillEffectCatalog,
        rule::{
            CommandOrigin,
            output::{BattleCommand, RuleOp},
        },
        subscriber::BuffActSubscriber,
    },
};

pub fn supports(args: &[i32]) -> bool {
    matches!(args, [a, b, c, x, y, z] if [a,b,c,x,y,z].iter().all(|v| **v > 0))
}

pub fn apply_random(
    args: &[i32],
    source: i64,
    target: i64,
    origin: CommandOrigin,
    random: &mut RoundDeterminism,
    count: i32,
) -> Option<Vec<RuleOp>> {
    if !supports(args) || count < 0 {
        return None;
    }
    let mut ops = Vec::new();
    for _ in 0..count {
        let choice = random
            .take_random_buff(&args[..3])
            .and_then(|id| args[..3].iter().position(|candidate| *candidate == id))
            .or_else(|| random.lua_random_index(3))?;
        ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(
            BuffGrant {
                origin,
                source_uid: source,
                target_uid: target,
                buff_id: args[choice],
                amount: Some(args[choice + 3]),
                occurrences: 1,
                child_uid_reservations: 0,
            },
        ))));
    }
    Some(ops)
}

pub fn on_hit(
    catalog: &SkillEffectCatalog,
    random: &mut RoundDeterminism,
    subscriber: &BuffActSubscriber,
    event: &BattleEvent,
) -> Option<Vec<RuleOp>> {
    let BattleEvent::Hit(hit) = event else {
        return None;
    };
    if hit.target_uid != subscriber.owner_uid
        || hit.source_uid != subscriber.source_uid
        || !subscriber.owner_alive
        || !catalog.is_attack(hit.skill_id)
    {
        return Some(Vec::new());
    }
    apply_random(
        &subscriber.args,
        subscriber.source_uid,
        subscriber.owner_uid,
        super::command_origin(subscriber)?,
        random,
        1,
    )
}
