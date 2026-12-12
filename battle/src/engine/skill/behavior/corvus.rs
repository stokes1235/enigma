use crate::engine::{
    entity::attr::AttrId,
    event::payload::BattleEvent,
    manager::buff::{
        BuffCommand, BuffConsume, BuffGrant, BuffRemove, BuffRemoveSelector, BuffSelector,
        DepletedBuff,
    },
    skill::{
        action::SkillRateModifier,
        behavior::{BehaviorOpContext, classify::BehaviorKind, registry::BehaviorHandler},
        effect::ParsedBehavior,
        rule::{
            CommandOrigin, RuleReferences,
            output::{BattleCommand, RuleOp},
        },
        target::TargetResolver,
    },
};

pub(super) struct Handler;

struct Enhancement {
    fracture: i32,
    cost: i32,
    arc: i32,
    grant: i32,
    counters: Vec<i32>,
    rate: i32,
    attribute: AttrId,
    delta: i32,
}

fn enhancement(behavior: &ParsedBehavior) -> Option<Enhancement> {
    if behavior.raw_args.len().max(behavior.args.len()) != 8 {
        return None;
    }
    let spec = Enhancement {
        fracture: behavior.arg(0)?,
        cost: behavior.arg(1)?,
        arc: behavior.arg(2)?,
        grant: behavior.arg(3)?,
        counters: behavior.arg_list(4)?,
        rate: behavior.arg(5)?,
        attribute: AttrId::from_raw(behavior.arg(6)?)?,
        delta: behavior.arg(7)?,
    };
    (spec.fracture > 0
        && spec.cost > 0
        && spec.arc > 0
        && spec.grant >= 0
        && !spec.counters.is_empty()
        && spec.counters.iter().all(|id| *id > 0)
        && spec.attribute == AttrId::IncantationSkillUltMightMultiplier)
        .then_some(spec)
}

pub(super) fn supports_enhance(behavior: &ParsedBehavior) -> bool {
    enhancement(behavior).is_some()
}

pub(super) fn supports_shift(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [mark, fracture] if *mark > 0 && *fracture > 0)
}

impl BehaviorHandler for Handler {
    fn references(behavior: &ParsedBehavior) -> RuleReferences {
        let buffs = if behavior.spec.kind == BehaviorKind::FocusShift {
            behavior.args.clone()
        } else {
            enhancement(behavior)
                .map(|spec| {
                    let mut buffs = vec![spec.fracture, spec.arc];
                    buffs.extend(spec.counters);
                    buffs
                })
                .unwrap_or_default()
        };
        RuleReferences {
            buffs,
            ..Default::default()
        }
    }

    fn emit_ops(context: BehaviorOpContext<'_>, behavior: &ParsedBehavior) -> Option<Vec<RuleOp>> {
        match behavior.spec.kind {
            BehaviorKind::EnhanceSkill => enhance(context, behavior),
            BehaviorKind::FocusShift => shift(context, behavior),
            _ => None,
        }
    }
}

fn grant(
    origin: CommandOrigin,
    source_uid: i64,
    target_uid: i64,
    buff_id: i32,
    amount: i32,
) -> RuleOp {
    RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(BuffGrant {
        origin,
        source_uid,
        target_uid,
        buff_id,
        amount: Some(amount),
        occurrences: 1,
        child_uid_reservations: 0,
    })))
}

fn enhance(context: BehaviorOpContext<'_>, behavior: &ParsedBehavior) -> Option<Vec<RuleOp>> {
    let spec = enhancement(behavior)?;
    let target = context.target_uid;
    let caster = context.source_uid;
    let buffs = &context.managers.buff;
    if buffs.buff_id_or_type_amount(target, spec.fracture) < spec.cost {
        return Some(Vec::new());
    }
    let origin = super::command_origin(behavior)?;
    let mut ops = vec![RuleOp::Command(BattleCommand::Buff(BuffCommand::Consume(
        BuffConsume {
            origin,
            target_uid: target,
            selector: BuffSelector::IdOrType(spec.fracture),
            amount: spec.cost,
            depleted: DepletedBuff::Remove,
        },
    )))];
    if spec.grant > 0 {
        ops.push(grant(origin, caster, caster, spec.arc, spec.grant));
    }
    let count = spec
        .counters
        .iter()
        .map(|id| buffs.buff_id_or_type_amount(caster, *id))
        .sum::<i32>();
    if count > 0 && spec.rate != 0 {
        context.modifiers.rates.push(SkillRateModifier::fixed(
            target,
            behavior.spec.key.opcode,
            spec.rate.saturating_mul(count),
            true,
        ));
    }
    if count > 0 && spec.delta != 0 {
        context
            .modifiers
            .attack_attributes
            .push((spec.attribute, spec.delta.saturating_mul(count)));
    }
    Some(ops)
}

fn shift(context: BehaviorOpContext<'_>, behavior: &ParsedBehavior) -> Option<Vec<RuleOp>> {
    let [mark, fracture] = behavior.args.as_slice() else {
        return None;
    };
    let BattleEvent::EntityDied(death) = context.event? else {
        return Some(Vec::new());
    };
    let caster = context.source_uid;
    let buffs = &context.managers.buff;
    if buffs.buff_id_amount_from_source(death.target_uid, *mark, caster) <= 0 {
        return Some(Vec::new());
    }
    let Some(next) = TargetResolver::focus_shift_target(context.pool, caster, death.target_uid)
    else {
        return Some(Vec::new());
    };
    let origin = super::command_origin(behavior)?;
    let mut ops = vec![grant(origin, caster, next, *mark, 1)];
    let layers = buffs.buff_id_amount_from_source(death.target_uid, *fracture, caster);
    if layers > 0 {
        ops.push(grant(origin, caster, next, *fracture, layers));
    }
    Some(ops)
}

pub(super) fn move_mark(
    context: &BehaviorOpContext<'_>,
    behavior: &ParsedBehavior,
) -> Option<Vec<RuleOp>> {
    let mark = behavior.arg(0)?;
    if behavior.spec.kind != BehaviorKind::AddBuff
        || !matches!(mark, 31320113 | 31320123..=31320125 | 31320129)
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
    ops.push(grant(
        origin,
        context.source_uid,
        context.target_uid,
        mark,
        1,
    ));
    Some(ops)
}
