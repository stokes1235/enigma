use crate::engine::{
    event::kind::EventKind,
    manager::buff::{
        BuffCommand, BuffConsume, BuffRemove, BuffRemoveSelector, BuffSelector, DepletedBuff,
    },
    skill::{
        action::{SkillExecutionMode, SkillInvocation, SkillRequest},
        condition::extra::skill_kind_from_is_extra,
        rule::output::{BattleCommand, RuleOp},
    },
};

// Every tier in the table is one comma-separated cell. Preserve the list
// lengths: identical skill ids in one tier mean separate casts.
pub fn parse(cells: &[String]) -> Option<Vec<i32>> {
    let [resource, target, tiers @ ..] = cells else {
        return None;
    };
    let mut args = vec![resource.parse().ok()?, target.parse().ok()?];
    for tier in tiers {
        let mut row = tier.split(',');
        args.push(row.next()?.parse().ok()?);
        args.push(i32::try_from(row.clone().count()).ok()?);
        for skill in row {
            args.push(skill.parse().ok()?);
        }
    }
    Some(args)
}

pub fn tiers(args: &[i32]) -> Option<Vec<(i32, &[i32])>> {
    let [resource, 202, rest @ ..] = args else {
        return None;
    };
    let mut rows = Vec::new();
    let mut cells = rest;
    while !cells.is_empty() {
        let [threshold, count, tail @ ..] = cells else {
            return None;
        };
        let (skills, next) = tail.split_at_checked(usize::try_from(*count).ok()?)?;
        if *threshold != 10 * rows.len() as i32
            || skills.is_empty()
            || skills.iter().any(|id| *id <= 0)
        {
            return None;
        }
        rows.push((*threshold, skills));
        cells = next;
    }
    (*resource > 0 && !rows.is_empty()).then_some(rows)
}

pub fn rule_ops(context: &mut super::registry::RuntimeContext<'_>) -> Option<Vec<RuleOp>> {
    let subscriber = context.subscriber;
    let owner = subscriber.owner_uid;
    if context.event?.kind() != EventKind::SmallRoundEnd || !subscriber.owner_alive {
        return Some(Vec::new());
    }
    let rows = tiers(&subscriber.args)?;
    let resource = subscriber.args[0];
    let available = context
        .managers
        .buff
        .buff_id_or_type_amount(owner, resource);
    let (cost, skills) = rows
        .into_iter()
        .rev()
        .find(|(cost, _)| *cost <= available)?;
    let origin = super::command_origin(subscriber)?;
    let mut ops = Vec::new();
    if cost > 0 {
        ops.push(RuleOp::Command(BattleCommand::Buff(
            BuffCommand::ConsumeCoalesced(BuffConsume {
                origin,
                target_uid: owner,
                selector: BuffSelector::IdOrType(resource),
                amount: cost,
                depleted: DepletedBuff::Remove,
            }),
        )));
    }
    // Each skill resolves its own target, including the passenger priority
    // of the single-target attacks and the area attack of the last cast.
    for &skill_id in skills {
        let mut skill = SkillInvocation::from(SkillRequest {
            source_uid: owner,
            skill_id,
        });
        skill.mode = SkillExecutionMode::Active;
        skill.extra_skill_kind = skill_kind_from_is_extra(context.catalog.extra_kind(skill_id));
        ops.push(RuleOp::Skill(skill));
    }
    ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Remove(
        BuffRemove {
            origin,
            target_uid: owner,
            selector: BuffRemoveSelector::Uid(subscriber.buff_uid),
        },
    ))));
    Some(ops)
}
