use super::*;

pub(super) fn distribute_buff_ops(
    context: &BehaviorOpContext<'_>,
    behavior: &ParsedBehavior,
) -> Option<Vec<RuleOp>> {
    let [source_buff_id, output_buff_id] = behavior.args.as_slice() else {
        return None;
    };
    if *source_buff_id <= 0 || *output_buff_id <= 0 {
        return None;
    }
    Some(vec![RuleOp::Command(BattleCommand::Buff(
        BuffCommand::Convert(BuffConvert {
            origin: super::command_origin(behavior)?,
            source_uid: context.source_uid,
            target_uid: context.target_uid,
            source_buff_id: *source_buff_id,
            output_buff_id: *output_buff_id,
        }),
    ))])
}

pub(super) fn random_by_target_buff_type(
    context: &mut BehaviorOpContext<'_>,
    behavior: &ParsedBehavior,
) -> Option<Vec<RuleOp>> {
    let &[category, buff_id, amount] = behavior.args.as_slice() else {
        return None;
    };
    let source_uid = context.source_uid;
    // An-an Lee's ultimate targets the whole opposing side (202), but the
    // behavior itself is aimed at the caster (103). Count enemies, not stacks.
    let targets = if !context.modifiers.redirected_damage_targets.is_empty() {
        context.modifiers.redirected_damage_targets.clone()
    } else if context.target.logic_target != 0 {
        TargetResolver::resolve_action_targets(
            &TargetRequest {
                code: context.target.logic_target,
                raw: Vec::new(),
            },
            context.active_skill_id,
            source_uid,
            context.pool,
            context.determinism,
            Some(context.managers),
            *context.target,
        )
    } else {
        context
            .event
            .and_then(|event| event.skill_action_event())
            .map(|action| action.target_uids.clone())
            .unwrap_or_default()
    };
    let eligible = targets
        .iter()
        .filter(|&&uid| {
            context.pool.team_type(uid) != Some(context.source_team)
                && context.managers.hp.current(uid) > 0
                && context.managers.buff.buff_status_count(uid, &[category]) > 0
        })
        .count();
    let allies = context
        .pool
        .main_allies(source_uid)
        .iter()
        .filter(|ally| context.managers.hp.current(ally.uid) > 0)
        .map(|ally| ally.uid)
        .collect::<Vec<_>>();
    if allies.is_empty() {
        return Some(Vec::new());
    }
    let origin = command_origin(behavior)?;
    let mut ops = Vec::with_capacity(eligible);
    for _ in 0..eligible {
        let target_uid = allies[context.determinism.lua_random_index(allies.len())?];
        ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(
            BuffGrant {
                origin,
                source_uid,
                target_uid,
                buff_id,
                amount: Some(amount),
                occurrences: 1,
                child_uid_reservations: 0,
            },
        ))));
    }
    Some(ops)
}
