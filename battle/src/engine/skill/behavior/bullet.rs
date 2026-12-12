use std::collections::HashMap;

use crate::engine::{
    event::payload::BattleEvent,
    manager::buff::{BuffCommand, BuffGrant},
    skill::{
        action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
        behavior::{BehaviorOpContext, classify::BehaviorKind, registry::BehaviorHandler},
        condition::extra::ExtraSkillKind,
        effect::ParsedBehavior,
        rule::{
            RuleReferences,
            output::{BattleCommand, RuleOp},
        },
    },
};

// A trigger can benefit both its owner and every team observer. Keep their
// progress independent, including incomplete pairs carried into later actions.
#[derive(Debug, Default, Clone)]
pub(crate) struct Usage {
    team: HashMap<i32, i32>,
    diamonds: HashMap<i64, i32>,
    credited: HashMap<i64, i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Trigger {
        team: i32,
        owner_uid: i64,
        diamond: bool,
    },
    Credit {
        owner_uid: i64,
        count: i32,
    },
    SpendDiamonds {
        owner_uid: i64,
        count: i32,
    },
}

impl Usage {
    pub(crate) fn apply(&mut self, command: Command) {
        match command {
            Command::Trigger {
                team,
                owner_uid,
                diamond,
            } => {
                *self.team.entry(team).or_default() += 1;
                if diamond {
                    *self.diamonds.entry(owner_uid).or_default() += 1;
                }
            }
            Command::Credit { owner_uid, count } => {
                *self.credited.entry(owner_uid).or_default() += count;
            }
            Command::SpendDiamonds { owner_uid, count } => {
                *self.diamonds.entry(owner_uid).or_default() -= count;
            }
        }
    }
}

pub(super) struct Handler;

pub(super) fn supports(behavior: &ParsedBehavior) -> bool {
    match (behavior.spec.kind, behavior.args.as_slice()) {
        (BehaviorKind::ReboundBefore, [skill, 0]) => *skill > 0,
        (BehaviorKind::AddBuffByTeamBulletConsume, [buff, stacks, threshold]) => {
            *buff > 0 && *stacks > 0 && *threshold > 0
        }
        (BehaviorKind::ConsumeDiamondBuffUseSkill, [1..=3, 1..=3, threshold]) => *threshold > 0,
        _ => false,
    }
}

impl BehaviorHandler for Handler {
    fn references(behavior: &ParsedBehavior) -> RuleReferences {
        let mut references = RuleReferences::default();
        match behavior.spec.kind {
            BehaviorKind::ReboundBefore => references.skills.extend(behavior.arg(0)),
            BehaviorKind::AddBuffByTeamBulletConsume => references.buffs.extend(behavior.arg(0)),
            _ => {}
        }
        references
    }

    fn emit_ops(context: BehaviorOpContext<'_>, behavior: &ParsedBehavior) -> Option<Vec<RuleOp>> {
        if !supports(behavior) {
            return None;
        }
        let owner_uid = context.source_uid;
        let origin = super::command_origin(behavior)?;
        let managers = context.managers;
        if behavior.spec.kind == BehaviorKind::ReboundBefore {
            let action = context.event?.skill_action_event()?;
            if !action.is_attack
                || action.ignore_riposte
                || action.extra_skill_kind == ExtraSkillKind::Riposte.id()
                || context.pool.team_type(action.source_uid) == Some(context.source_team)
                || (action.target_uid != owner_uid && !action.target_uids.contains(&owner_uid))
                || managers.hp.current(action.source_uid) <= 0
            {
                return Some(Vec::new());
            }
            let mut invocation = SkillInvocation::from(SkillRequest {
                source_uid: owner_uid,
                skill_id: behavior.arg(0)?,
            });
            invocation.mode = SkillExecutionMode::Active;
            invocation.target = SkillTarget::Explicit(action.source_uid);
            invocation.extra_skill_kind = Some(ExtraSkillKind::Riposte);
            return Some(vec![RuleOp::Skill(invocation)]);
        }
        let Some(BattleEvent::AllyAction(action)) = context.event else {
            return Some(Vec::new());
        };
        if context.pool.team_type(action.source_uid) != Some(context.source_team) {
            return Some(Vec::new());
        }
        let threshold = behavior.arg(2)?;
        let usage = &managers.bullet;
        if behavior.spec.kind == BehaviorKind::AddBuffByTeamBulletConsume {
            let triggers = usage
                .team
                .get(&context.source_team)
                .copied()
                .unwrap_or_default();
            let credited = usage.credited.get(&owner_uid).copied().unwrap_or_default();
            let rewards = (triggers - credited) / threshold;
            if rewards <= 0 {
                return Some(Vec::new());
            }
            return Some(vec![
                RuleOp::Command(BattleCommand::Bullet(Command::Credit {
                    owner_uid,
                    count: rewards * threshold,
                })),
                RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(BuffGrant {
                    origin,
                    source_uid: owner_uid,
                    target_uid: owner_uid,
                    buff_id: behavior.arg(0)?,
                    amount: Some(rewards * behavior.arg(1)?),
                    occurrences: 1,
                    child_uid_reservations: 0,
                }))),
            ]);
        }
        if usage.diamonds.get(&owner_uid).copied().unwrap_or_default() < threshold
            || !managers.can_fire_buff_act(owner_uid, 0, origin.key, 1)
        {
            return Some(Vec::new());
        }
        let Some(skill_id) = super::use_skill::loadout_skill(
            context.pool,
            owner_uid,
            behavior.arg(0)?,
            behavior.arg(1)?,
        ) else {
            return Some(Vec::new());
        };
        let mut invocation = SkillInvocation::from(SkillRequest {
            source_uid: owner_uid,
            skill_id,
        });
        invocation.target = SkillTarget::Explicit(owner_uid);
        Some(vec![
            RuleOp::Command(BattleCommand::Bullet(Command::SpendDiamonds {
                owner_uid,
                count: threshold,
            })),
            RuleOp::MarkBuffActFired {
                owner_uid,
                buff_uid: 0,
                key: origin.key,
            },
            RuleOp::Skill(invocation),
        ])
    }
}
