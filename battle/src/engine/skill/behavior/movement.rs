use crate::engine::{
    manager::entity::{EntityCommand, EntityOperation},
    skill::{
        behavior::{BehaviorOpContext, classify::BehaviorKind, registry::BehaviorHandler},
        effect::ParsedBehavior,
        rule::output::{BattleCommand, RuleOp},
    },
};

pub(super) struct Handler;

impl BehaviorHandler for Handler {
    const VALIDATES_ARGUMENTS: bool = true;

    fn supports(behavior: &ParsedBehavior) -> bool {
        match (behavior.spec.kind, behavior.args.as_slice()) {
            (BehaviorKind::MoveFront | BehaviorKind::MoveBack, [count]) => *count > 0,
            (BehaviorKind::MoveChangePosition, []) => true,
            (BehaviorKind::IgnoreResistance, [401, rate]) => (1..=1000).contains(rate),
            _ => false,
        }
    }

    fn emit_ops(context: BehaviorOpContext<'_>, behavior: &ParsedBehavior) -> Option<Vec<RuleOp>> {
        let source = context.source_uid;
        let (swap, distance) = match behavior.spec.kind {
            BehaviorKind::MoveFront => (None, behavior.arg(0)?),
            BehaviorKind::MoveBack => (None, -behavior.arg(0)?),
            BehaviorKind::MoveChangePosition => (Some(context.target_uid), 0),
            BehaviorKind::IgnoreResistance => {
                context.target.ignored_stun_resistance = behavior.arg(1)?;
                return Some(Vec::new());
            }
            _ => return None,
        };
        let Some(movement) = context.managers.entity.plan_formation_move(
            source,
            swap,
            distance,
            &context.managers.hp,
        ) else {
            context.target.moved_positions = 0;
            // A delayed landing cast still resolves when a forced move starts
            // at its destination. It does not gain distance-based resources.
            if swap.is_none()
                && distance.abs() >= 99
                && context
                    .managers
                    .buff
                    .active_features_for_owner(&context.managers.hp, source)
                    .iter()
                    .any(|feature| {
                        crate::engine::skill::buff_act::is_kind(
                            feature,
                            crate::engine::skill::buff_act::registry::BuffActKind::AddPassiveSkills,
                        ) && feature.values.iter().skip(1).any(|skill| {
                            let db = context.managers.catalog().game_data();
                            db.skill
                                .get(*skill)
                                .and_then(|s| db.skill_effect.get(s.skill_effect))
                                .is_some_and(|effect| {
                                    effect.condition1 == "30321"
                                        && effect.behavior1.starts_with("60223#")
                                        && effect.behavior1.ends_with("#1")
                                })
                        })
                    })
            {
                let position = context.managers.entity.combat_position(source)?;
                return Some(vec![RuleOp::Publish(
                    crate::engine::event::payload::BattleEvent::EntityMoved {
                        source_uid: source,
                        target_uid: source,
                        from: position,
                        to: position,
                    },
                )]);
            }
            return Some(Vec::new());
        };
        context.target.moved_positions = movement
            .changes()
            .find_map(|(uid, from, to)| (uid == source).then_some(from - to))
            .unwrap_or_default();
        Some(vec![RuleOp::Command(BattleCommand::Entity(
            EntityCommand {
                origin: super::command_origin(behavior)?,
                source_uid: source,
                target_uid: source,
                operation: EntityOperation::Reposition(movement),
            },
        ))])
    }
}
