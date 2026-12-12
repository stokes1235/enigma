use super::{BehaviorOpContext, classify::BehaviorKind, registry::BehaviorHandler};
use crate::engine::{
    manager::buff::{BuffCommand, BuffGrant},
    skill::{
        action::{SkillInvocation, SkillRateModifier, SkillRequest, SkillStart, SkillTarget},
        effect::ParsedBehavior,
        rule::{
            RuleReferences,
            output::{BattleCommand, RuleOp},
        },
    },
};

pub(super) struct Handler;

impl BehaviorHandler for Handler {
    const VALIDATES_ARGUMENTS: bool = true;

    fn supports(behavior: &ParsedBehavior) -> bool {
        match (behavior.spec.kind, behavior.args.as_slice()) {
            (BehaviorKind::AddRateAndBuffByCardRank, [limit, rate, buff_id, count]) => {
                *limit > 0 && *rate > 0 && *buff_id > 0 && *count > 0
            }
            (BehaviorKind::DirectUseSkillByCardRank, [limit, skill, chance, 0]) => {
                *limit > 0 && *skill > 0 && (1..=1000).contains(chance)
            }
            _ => false,
        }
    }

    fn references(behavior: &ParsedBehavior) -> RuleReferences {
        let mut refs = RuleReferences::default();
        match behavior.spec.kind {
            BehaviorKind::AddRateAndBuffByCardRank => refs.buffs.extend(behavior.arg(2)),
            BehaviorKind::DirectUseSkillByCardRank => refs.skills.extend(behavior.arg(1)),
            _ => {}
        }
        refs
    }

    fn emit_ops(context: BehaviorOpContext<'_>, behavior: &ParsedBehavior) -> Option<Vec<RuleOp>> {
        if !Self::supports(behavior) {
            return None;
        }
        let [limit, ..] = behavior.args.as_slice() else {
            return None;
        };
        let ranks = context.managers.card.total_played_rank().clamp(0, *limit);
        if ranks == 0 {
            return Some(Vec::new());
        }
        let source_uid = context.source_uid;
        if behavior.spec.kind == BehaviorKind::AddRateAndBuffByCardRank {
            let [_, rate, buff, layers] = behavior.args.as_slice() else {
                return None;
            };
            context.modifiers.rates.push(SkillRateModifier::fixed(
                0,
                behavior.spec.key.opcode,
                ranks.saturating_mul(*rate),
                true,
            ));
            return Some(vec![RuleOp::Command(BattleCommand::Buff(
                BuffCommand::Grant(BuffGrant {
                    origin: super::command_origin(behavior)?,
                    source_uid,
                    target_uid: source_uid,
                    buff_id: *buff,
                    amount: None,
                    occurrences: u32::try_from(ranks.saturating_mul(*layers)).ok()?,
                    child_uid_reservations: 0,
                }),
            ))]);
        }
        let [_, follow_up, chance, _] = behavior.args.as_slice() else {
            return None;
        };
        if !context
            .determinism
            .roll_permille(ranks.saturating_mul(*chance).min(1000))
        {
            return Some(Vec::new());
        }
        let mut follow = SkillInvocation::from(SkillRequest {
            source_uid,
            skill_id: *follow_up,
        });
        follow.extra_skill_kind = crate::engine::skill::condition::extra::skill_kind_from_is_extra(
            crate::engine::skill::effect::catalog::configured_extra_kind(*follow_up),
        );
        follow.mode = crate::engine::skill::action::SkillExecutionMode::Active;
        follow.start = SkillStart::AfterCurrentAction;
        if context.target.runtime_target_uid != 0 {
            follow.target = SkillTarget::Explicit(context.target.runtime_target_uid);
        }
        Some(vec![RuleOp::Skill(follow)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{
        manager::{BattleManagers, card::CardManager},
        runtime::determinism::RoundDeterminism,
        skill::{
            action::SkillModifiers,
            target::{TargetContext, TargetPool},
        },
    };
    #[test]
    fn argus_caps_both_the_follow_up_and_damage_at_ten_played_ranks() {
        crate::test_support::init_config();
        let mut managers = BattleManagers::default();
        managers.card = CardManager::new(vec![
            sonettobuf::CardInfo {
                uid: Some(10),
                skill_id: Some(30970113),
                ..Default::default()
            };
            4
        ]);
        for _ in 0..4 {
            managers.card.play_card(0, None, None, None).unwrap();
        }
        assert_eq!(managers.card.total_played_rank(), 12);
        let pool = TargetPool::default();
        let mut determinism = RoundDeterminism::default();
        let mut target = TargetContext::default();
        let mut modifiers = SkillModifiers::default();
        let mut emit = |behavior| {
            Handler::emit_ops(
                BehaviorOpContext {
                    source_uid: 10,
                    source_team: 1,
                    target_uid: 10,
                    active_skill_id: 30970251,
                    transfer_count: 1,
                    event: None,
                    managers: &managers,
                    pool: &pool,
                    determinism: &mut determinism,
                    modifiers: &mut modifiers,
                    target: &mut target,
                },
                &behavior,
            )
            .unwrap()
        };
        let buffs = emit(ParsedBehavior::new(
            60235,
            "AddRateAndBuffByCardRank",
            vec![10, 500, 228101, 1],
        ));
        let actions = emit(ParsedBehavior::new(
            60236,
            "DirectUseSkillByCardRank",
            vec![10, 30970261, 100, 0],
        ));
        assert!(
            matches!(buffs.as_slice(),[RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(grant)))] if grant.occurrences==10)
        );
        assert_eq!(modifiers.rates[0].fixed_value(), Some(5000));
        assert!(
            matches!(actions.as_slice(),[RuleOp::Skill(skill)] if skill.plan.skill_id==30970261)
        );
    }
}
