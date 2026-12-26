use super::*;

// Each completion of Grey Blue's heat threshold is a separate BuffIdAdd
// event. Leaving the hidden marker in place turns later grants into refreshes.
pub(super) fn heat_threshold_ops(
    context: &BehaviorOpContext<'_>,
    behavior: &ParsedBehavior,
) -> Option<Vec<RuleOp>> {
    let buff_id = behavior.arg(0)?;
    if buff_id != 31350201 || behavior.spec.kind != BehaviorKind::AddBuff {
        return None;
    }
    let origin = command_origin(behavior)?;
    let mut ops = Vec::new();
    for _ in 0..context.transfer_count {
        let grant = grant_command(
            context.source_uid,
            context.target_uid,
            1,
            context.event,
            behavior,
        )?;
        ops.push(RuleOp::Command(BattleCommand::Buff(grant)));
        ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Remove(
            BuffRemove {
                origin,
                target_uid: context.target_uid,
                selector: BuffRemoveSelector::IdOrType(buff_id),
            },
        ))));
    }
    Some(ops)
}

// Each planet occupies one slot in the shared FIFO. Each of Jessica's
// poison applications also needs its own duration and settlement event.
pub(super) fn independent_grant_ops(
    context: &BehaviorOpContext<'_>,
    behavior: &ParsedBehavior,
) -> Option<Vec<RuleOp>> {
    if behavior.spec.kind != BehaviorKind::AddBuff {
        return None;
    }
    let buff_id = behavior.arg(0)?;
    let amount = behavior
        .arg(1)
        .unwrap_or(1)
        .checked_mul(context.transfer_count)?;
    if amount <= 1 {
        return None;
    }
    if buff_id != 30560206 {
        if behavior.arg(1)? <= 1 {
            return None;
        }
        let capacity =
            crate::engine::manager::buff::BuffPolicy::for_buff_id(buff_id)?.shared_group_capacity?;
        if capacity.group_id != 6 {
            return None;
        }
    }
    let grant = BuffGrant {
        origin: command_origin(behavior)?,
        source_uid: context.source_uid,
        target_uid: context.target_uid,
        buff_id,
        amount: None,
        occurrences: 1,
        child_uid_reservations: 0,
    };
    Some(
        (0..amount)
            .map(|_| RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(grant))))
            .collect(),
    )
}

// Igor's Lock On and Corvus's mark follow the caster's latest target.
// Leave other casters' marks and the old target's accumulated damage stacks alone.
pub(super) fn move_mark(
    context: &BehaviorOpContext<'_>,
    behavior: &ParsedBehavior,
) -> Option<Vec<RuleOp>> {
    let mark = behavior.arg(0)?;
    if behavior.spec.kind != BehaviorKind::AddBuff
        || !matches!(mark, 30920103 | 31320113 | 31320123..=31320125 | 31320129)
    {
        return None;
    }
    let origin = super::command_origin(behavior)?;
    let mut ops = Vec::new();
    for enemy in context.pool.enemies(context.source_uid, true) {
        if enemy.uid == context.target_uid {
            continue;
        }
        for uid in context
            .managers
            .buff
            .active_for(enemy.uid)
            .filter_map(|buff| {
                (buff.buff_id == Some(mark) && buff.from_uid == Some(context.source_uid))
                    .then_some(buff.uid)
                    .flatten()
            })
        {
            ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Remove(
                BuffRemove {
                    origin,
                    target_uid: enemy.uid,
                    selector: BuffRemoveSelector::Uid(uid),
                },
            ))));
        }
    }
    ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(
        BuffGrant {
            origin,
            source_uid: context.source_uid,
            target_uid: context.target_uid,
            buff_id: mark,
            amount: Some(1),
            occurrences: 1,
            child_uid_reservations: 0,
        },
    ))));
    Some(ops)
}

pub(super) fn grant_command(
    source_uid: i64,
    target_uid: i64,
    occurrences: u32,
    event: Option<&crate::engine::event::payload::BattleEvent>,
    behavior: &ParsedBehavior,
) -> Option<BuffCommand> {
    let definition = super::registry::find(behavior)?;
    let buff_id = behavior.arg(0)?;
    // Drake's mark is hosted by the defender, but its extra Burn belongs
    // to the incoming attack. Self-inflicted Burn must keep its own source.
    let source_uid = match event {
        Some(crate::engine::event::payload::BattleEvent::SkillEffectStarted(action))
            if buff_id == 4150001
                && source_uid == target_uid
                && action.is_attack
                && action.target_uids.contains(&target_uid) =>
        {
            action.source_uid
        }
        _ => source_uid,
    };
    matches!(
        definition.kind,
        BehaviorKind::AddBuff
            | BehaviorKind::AddBuffPowerUse
            | BehaviorKind::AddBuffRound
            | BehaviorKind::AddBuffRound2
            | BehaviorKind::AddBuffBySkillBuffAdditions
    )
    .then(|| BuffGrant {
        origin: CommandOrigin {
            domain: RuleDomain::Behavior,
            key: definition.key,
        },
        source_uid,
        target_uid,
        buff_id,
        amount: behavior.arg(1),
        occurrences,
        child_uid_reservations: 0,
    })
    .map(|grant| {
        if matches!(
            event,
            Some(crate::engine::event::payload::BattleEvent::EntityDied(_))
        ) {
            BuffCommand::GrantOnDeath(grant)
        } else {
            BuffCommand::Grant(grant)
        }
    })
}

pub(super) fn random_pool_grant_commands(
    context: &mut BehaviorOpContext<'_>,
    behavior: &ParsedBehavior,
) -> Option<Vec<RuleOp>> {
    let definition = super::registry::find(behavior)?;
    if !matches!(
        definition.kind,
        BehaviorKind::AddBuffRanId
            | BehaviorKind::AddBuffRanTypeId
            | BehaviorKind::AddBuffRanTypeGroup
    ) {
        return None;
    }
    let [_, count] = behavior.args.as_slice() else {
        return None;
    };
    if definition.kind == BehaviorKind::AddBuffRanTypeId
        && let Some(ops) = super::arsenal::grants(context, behavior)
    {
        return Some(ops);
    }
    let mut candidates = resolve_random_buff_pool(context.managers.catalog(), behavior)?
        .into_iter()
        .filter(|buff_id| match definition.kind {
            BehaviorKind::AddBuffRanId => !context
                .managers
                .buff
                .has_buff_id(context.target_uid, *buff_id),
            BehaviorKind::AddBuffRanTypeId | BehaviorKind::AddBuffRanTypeGroup => true,
            _ => false,
        })
        .collect::<Vec<_>>();
    let mut ops = Vec::new();
    for _ in 0..((*count).max(0) as usize).min(candidates.len()) {
        // Cold Saturday's six-effect collection prefers a status type the
        // target does not yet have, then draws from the remaining types.
        let preferred = if behavior.arg(0) == Some(31160243)
            && definition.kind == BehaviorKind::AddBuffRanTypeId
        {
            candidates
                .iter()
                .copied()
                .filter(|buff_id| {
                    let type_id = context.managers.catalog().buff_type_id(*buff_id);
                    !context.managers.buff.has_active_buff_id_or_type(
                        context.target_uid,
                        if type_id > 0 { type_id } else { *buff_id },
                    )
                })
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let eligible = if preferred.is_empty() {
            &candidates
        } else {
            &preferred
        };
        let chosen = context.determinism.take_random_buff(eligible).or_else(|| {
            context
                .determinism
                .lua_random_index(eligible.len())
                .map(|index| eligible[index])
        })?;
        let index = candidates
            .iter()
            .position(|candidate| *candidate == chosen)?;
        let buff_id = candidates.remove(index);
        ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(
            BuffGrant {
                origin: CommandOrigin {
                    domain: RuleDomain::Behavior,
                    key: definition.key,
                },
                source_uid: context.source_uid,
                target_uid: context.target_uid,
                buff_id,
                amount: context
                    .managers
                    .catalog()
                    .buff_pool_amount(behavior.arg(0)?, buff_id),
                occurrences: 1,
                child_uid_reservations: 0,
            },
        ))));
    }
    Some(ops)
}

pub(super) fn supports_random_pool(behavior: &ParsedBehavior) -> bool {
    let [pool_buff_id, count] = behavior.args.as_slice() else {
        return false;
    };
    *pool_buff_id > 0
        && *count > 0
        && random_buff_pool(behavior).is_some_and(|pool| *count as usize <= pool.len())
}

pub fn random_buff_pool(behavior: &ParsedBehavior) -> Option<Vec<i32>> {
    resolve_random_buff_pool(crate::catalog::BattleCatalog::try_global()?, behavior)
}

fn resolve_random_buff_pool(
    catalog: crate::catalog::BattleCatalog,
    behavior: &ParsedBehavior,
) -> Option<Vec<i32>> {
    let definition = super::registry::find(behavior)?;
    if !matches!(
        definition.kind,
        BehaviorKind::AddBuffRanId
            | BehaviorKind::AddBuffRanTypeId
            | BehaviorKind::AddBuffRanTypeGroup
    ) {
        return None;
    }
    catalog.buff_pool(behavior.arg(0)?)
}
