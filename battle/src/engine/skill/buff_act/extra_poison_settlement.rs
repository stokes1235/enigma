use crate::engine::{
    event::{kind::EventKind, payload::BattleEvent},
    manager::{
        BattleManagers,
        buff::{BuffAccumulateActValue, BuffCommand, BuffDurationAdvance, BuffGrant},
    },
    runtime::determinism::RoundDeterminism,
    skill::{
        buff_act::registry::BuffActKind,
        rule::{
            RuleDomain,
            output::{BattleCommand, RuleOp},
        },
        subscriber::BuffActSubscriber,
        target::TargetPool,
    },
};

pub fn rule_ops(
    managers: &BattleManagers,
    pool: &TargetPool,
    random: &mut RoundDeterminism,
    subscriber: &BuffActSubscriber,
) -> Option<Vec<RuleOp>> {
    if !super::subscriber_is_kind(
        subscriber,
        super::registry::BuffActKind::ExtraPoisonSettlement,
    ) || !matches!(subscriber.args.as_slice(), [1, 0 | 1])
    {
        return None;
    }
    let features = managers
        .buff
        .active_features_for_owner(&managers.hp, subscriber.owner_uid);
    let mut ops = Vec::new();
    let mut cache = super::damage_over_time::PoisonCalculationCache::default();
    for feature in features.into_iter().filter(|f| {
        super::is_kind(f, super::registry::BuffActKind::Poison)
            || super::is_kind(f, super::registry::BuffActKind::PowerfulPoison)
    }) {
        let Some(poison) = super::subscriber_from_feature(feature, EventKind::RoundEnd) else {
            continue;
        };
        for _ in 0..subscriber.amount.max(1) {
            let before = ops.len();
            if super::subscriber_is_kind(&poison, super::registry::BuffActKind::PowerfulPoison) {
                ops.extend(
                    super::powerful_poison::settlement_ops_cached(
                        managers,
                        pool,
                        random,
                        &poison,
                        false,
                        Some(&mut cache),
                    )
                    .unwrap_or_default(),
                );
            } else if let Some(op) = super::damage_over_time::detonation_rule_op_cached(
                managers, pool, random, &poison, false, &mut cache,
            ) {
                ops.push(op);
            }
            if subscriber.args[1] == 0
                && ops.len() > before
                && !managers
                    .buff
                    .has_buff_act_kind(poison.owner_uid, BuffActKind::LockPoison)
                && managers
                    .buff
                    .snapshot(poison.owner_uid, poison.buff_uid)
                    .and_then(|buff| buff.duration)
                    .is_some_and(|duration| duration > 0)
            {
                let advance = BuffDurationAdvance::new(
                    super::effect_time::ROUND_END_ENTITY_SETTLEMENT,
                    vec![poison.owner_uid],
                    Some(vec![poison.buff_uid]),
                )?;
                ops.push(RuleOp::Command(BattleCommand::Buff(
                    BuffCommand::AdvanceDuration(advance),
                )));
            }
        }
    }
    Some(ops)
}

// Count actual poison settlements. The same poison may settle several times
// before the end of its owner's turn, including immediate skill detonations.
pub fn count_ops(
    managers: &BattleManagers,
    subscriber: &BuffActSubscriber,
    event: &BattleEvent,
) -> Option<Vec<RuleOp>> {
    let &[buff_id] = subscriber.args.as_slice() else {
        return None;
    };
    let origin = super::command_origin(subscriber)?;
    let target_uid = subscriber.owner_uid;
    let act_id = subscriber.key.definition.opcode;
    let update = |delta| {
        RuleOp::Command(BattleCommand::Buff(BuffCommand::AccumulateActValue(
            BuffAccumulateActValue {
                origin,
                target_uid,
                buff_uid: subscriber.buff_uid,
                act_id,
                delta,
            },
        )))
    };
    if let BattleEvent::HpLost {
        origin: damage,
        target_uid: victim,
        buff_uid: Some(_),
        ..
    } = event
    {
        let poison = match damage.domain {
            RuleDomain::BuffAct => matches!(damage.key.opcode, 803 | 1105),
            RuleDomain::Behavior => matches!(damage.key.opcode, 20009 | 60073 | 60083),
            _ => false,
        };
        return Some(if *victim == target_uid && poison {
            vec![update(1)]
        } else {
            vec![]
        });
    }
    let count = managers.buff.act_value(subscriber.buff_uid, act_id);
    if event.kind() != EventKind::RoundEndAfterSettlement || count == 0 {
        return Some(Vec::new());
    }
    Some(vec![
        RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(BuffGrant {
            origin,
            source_uid: subscriber.source_uid,
            target_uid,
            buff_id,
            amount: Some(count),
            occurrences: 1,
            child_uid_reservations: 0,
        }))),
        update(-count),
    ])
}
