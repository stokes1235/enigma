use crate::engine::{
    manager::qte::QteCommand,
    skill::{
        action::SkillRateModifier,
        behavior::{BehaviorOpContext, classify::BehaviorKind, registry::BehaviorHandler},
        effect::ParsedBehavior,
        rule::{
            RuleReferences,
            output::{BattleCommand, RuleOp},
        },
    },
};

pub(super) struct Handler;

impl BehaviorHandler for Handler {
    fn emit_ops(context: BehaviorOpContext<'_>, behavior: &ParsedBehavior) -> Option<Vec<RuleOp>> {
        match behavior.spec.kind {
            BehaviorKind::CreateQteEnergy => Some(vec![RuleOp::Command(BattleCommand::Qte(
                QteCommand::AddEnergy {
                    team_type: context.source_team,
                    kind: behavior.arg(0)?,
                    amount: behavior.arg(1)?,
                },
            ))]),
            BehaviorKind::ReplaceQteSkill => Some(vec![RuleOp::Command(BattleCommand::Qte(
                QteCommand::ReplaceSkill {
                    owner_uid: context.target_uid,
                    skill_id: behavior.arg(0)?,
                },
            ))]),
            BehaviorKind::SkillRateUpByQteActionCount => {
                let bonus = behavior
                    .arg(0)?
                    .saturating_mul(context.managers.qte.action_count(context.source_team));
                context.modifiers.rates.push(SkillRateModifier::fixed(
                    0,
                    behavior.spec.key.opcode,
                    bonus,
                    true,
                ));
                Some(Vec::new())
            }
            _ => None,
        }
    }

    fn references(behavior: &ParsedBehavior) -> RuleReferences {
        RuleReferences {
            skills: if behavior.spec.kind == BehaviorKind::ReplaceQteSkill {
                behavior.arg(0).into_iter().collect()
            } else {
                Vec::new()
            },
            ..Default::default()
        }
    }
}

pub(super) fn energy_arguments(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [kind, amount] if *kind > 0 && *amount > 0)
}

pub(super) fn skill_argument(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [id] if *id > 0)
}
