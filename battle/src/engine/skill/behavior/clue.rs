use crate::engine::{
    manager::{
        clue::ClueCommand,
        ex_point::{ExPointChange, ExPointCommand},
    },
    skill::{
        behavior::{BehaviorOpContext, classify::BehaviorKind, registry::BehaviorHandler},
        effect::ParsedBehavior,
        rule::output::{BattleCommand, RuleOp},
    },
};

pub(super) struct Handler;
impl BehaviorHandler for Handler {
    fn emit_ops(context: BehaviorOpContext<'_>, behavior: &ParsedBehavior) -> Option<Vec<RuleOp>> {
        let owner = context.target_uid;
        let origin = super::command_origin(behavior)?;
        let team = context.pool.team_type(owner)?;
        let position = context.managers.entity.combat_position(owner)?;
        let amount = behavior.arg(0)?;
        let points = |delta| {
            RuleOp::Command(BattleCommand::ExPoint(ExPointCommand::Change(
                ExPointChange {
                    origin,
                    source_uid: context.source_uid,
                    target_uid: owner,
                    delta,
                    config_effect: behavior.config_effect,
                    effect_type: 0,
                },
            )))
        };
        match behavior.spec.kind {
            BehaviorKind::AddClue => {
                let model = context.pool.entity(owner)?.model_id;
                let db = context.pool.catalog().game_data();
                let clue_id = db
                    .fight_move_clue
                    .iter()
                    .find(|r| r.hero_id == model)?
                    .clue_id;
                let limit = db
                    .fight_move_const
                    .get(1)
                    .and_then(|r| r.value.parse::<i32>().ok())
                    .unwrap_or(4);
                let mut opers = Vec::new();
                let mut planned = context.managers.clue.clone();
                for _ in 0..amount {
                    let choices = (1..=4)
                        .filter(|p| {
                            *p != position && planned.position_count(team, *p) < limit as usize
                        })
                        .collect::<Vec<_>>();
                    if choices.is_empty() {
                        break;
                    }
                    let target = choices[context.determinism.lua_random_index(choices.len())?];
                    let command = ClueCommand::Add {
                        side: team,
                        position: target,
                        source_uid: owner,
                        clue_id,
                        limit,
                    };
                    planned.apply(command)?;
                    opers.push(RuleOp::Command(BattleCommand::Clue(command)));
                }
                Some(opers)
            }
            BehaviorKind::ClueToPower => {
                let count = context.managers.clue.count(team, position, owner) as i32;
                if count == 0 {
                    return Some(Vec::new());
                }
                Some(vec![
                    RuleOp::Command(BattleCommand::Clue(ClueCommand::Collect {
                        side: team,
                        position,
                        source_uid: owner,
                    })),
                    points(count.saturating_mul(amount)),
                ])
            }
            BehaviorKind::AddClueExPoint => Some(vec![points(amount)]),
            BehaviorKind::DelClueExPoint => Some(vec![points(
                -amount.min(context.managers.ex_point.get(owner)),
            )]),
            _ => None,
        }
    }
}
