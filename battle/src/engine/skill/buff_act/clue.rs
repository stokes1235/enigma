use super::registry::RuntimeContext;
use crate::engine::{
    event::kind::EventKind,
    manager::{
        buff::{BuffCommand, BuffRemove, BuffRemoveSelector},
        card::{CardAddGenerated, CardCommand},
    },
    skill::rule::output::{BattleCommand, RuleOp},
};

pub fn create_cards(context: &mut RuntimeContext<'_>) -> Option<Vec<RuleOp>> {
    let sub = context.subscriber;
    if !sub.owner_alive || context.event?.kind() != EventKind::RoundStartCard {
        return Some(Vec::new());
    }
    let [3, 0, count] = sub.args.as_slice() else {
        return None;
    };
    let skill = context.pool.entity(sub.owner_uid)?.ex_skill;
    if skill <= 0
        || context
            .managers
            .card
            .hand()
            .iter()
            .any(|c| c.uid == Some(sub.owner_uid) && c.skill_id == Some(skill))
    {
        return Some(Vec::new());
    }
    let origin = super::command_origin(sub)?;
    let mut ops = (0..*count)
        .map(|_| {
            RuleOp::Command(BattleCommand::Card(CardCommand::AddGenerated(
                CardAddGenerated {
                    origin,
                    target_uid: sub.owner_uid,
                    skill_id: skill,
                    hero_id: None,
                    team_type: sub.team_type,
                },
            )))
        })
        .collect::<Vec<_>>();
    ops.push(RuleOp::Command(BattleCommand::Buff(
        BuffCommand::RemoveAfterTrigger(BuffRemove {
            origin,
            target_uid: sub.owner_uid,
            selector: BuffRemoveSelector::Uid(sub.buff_uid),
        }),
    )));
    Some(ops)
}
