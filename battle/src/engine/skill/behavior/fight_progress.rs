use crate::engine::{
    manager::fight_progress::{FightProgressCommand, FightProgressValueCommand},
    skill::{
        behavior::{BehaviorOpContext, registry::BehaviorHandler},
        effect::ParsedBehavior,
        rule::output::{BattleCommand, RuleOp},
    },
};

pub(super) struct InitializeHandler;

impl BehaviorHandler for InitializeHandler {
    const VALIDATES_ARGUMENTS: bool = true;

    fn supports(behavior: &ParsedBehavior) -> bool {
        matches!(
            behavior.args.as_slice(),
            [initial, max, show_id, progress_id]
                if *max > 0
                    && (0..=*max).contains(initial)
                    && *show_id > 0
                    && *progress_id > 0
        )
    }

    fn emit_ops(context: BehaviorOpContext<'_>, behavior: &ParsedBehavior) -> Option<Vec<RuleOp>> {
        Self::supports(behavior).then(|| {
            vec![RuleOp::Command(BattleCommand::FightProgress(
                FightProgressCommand {
                    origin: super::command_origin(behavior).expect("registered behavior"),
                    initial: behavior.args[0],
                    max: behavior.args[1],
                    show_id: behavior.args[2],
                    progress_id: behavior.args[3],
                    skill_id: context.active_skill_id,
                },
            ))]
        })
    }
}

pub(super) struct ChangeHandler;

impl BehaviorHandler for ChangeHandler {
    const VALIDATES_ARGUMENTS: bool = true;

    fn supports(behavior: &ParsedBehavior) -> bool {
        matches!(behavior.args.as_slice(), [0 | 1, value, progress_id] if *progress_id > 0 && (behavior.args[0] == 0 || *value != 0))
    }

    fn emit_ops(context: BehaviorOpContext<'_>, behavior: &ParsedBehavior) -> Option<Vec<RuleOp>> {
        Self::supports(behavior).then(|| {
            vec![RuleOp::Command(BattleCommand::FightProgressValue(
                FightProgressValueCommand {
                    origin: super::command_origin(behavior).expect("registered behavior"),
                    delta: if behavior.args[0] == 0 {
                        behavior.args[1].saturating_sub(
                            context
                                .managers
                                .fight_progress
                                .get(behavior.args[2])
                                .map_or(0, |p| p.value),
                        )
                    } else {
                        behavior.args[1]
                    },
                    progress_id: behavior.args[2],
                },
            ))]
        })
    }
}
