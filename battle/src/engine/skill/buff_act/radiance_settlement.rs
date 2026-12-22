use super::registry::BuffActKind;
use crate::engine::{
    event::{kind::EventKind, payload::BuffChangeEvent},
    manager::{
        BattleManagers,
        buff::{BuffCommand, BuffConsume, BuffGrant, BuffSelector, DepletedBuff},
    },
    runtime::determinism::RoundDeterminism,
    skill::{
        rule::output::{BattleCommand, RuleOp},
        target::TargetPool,
    },
};

/// Runs immediately after normal status settlement, before the skills which
/// consume the conversion counter in RoundEndAfterSettlement.
pub fn rule_ops(
    managers: &BattleManagers,
    pool: &TargetPool,
    random: &mut RoundDeterminism,
    changes: &[BuffChangeEvent],
) -> Vec<RuleOp> {
    let mut output = Vec::new();
    for change in changes
        .iter()
        .filter(|c| !c.dispelled && c.before_amount > c.after_amount)
    {
        if !managers
            .buff
            .definition_features(change.buff_id)
            .iter()
            .any(|f| super::is_kind(f, BuffActKind::Radiance))
        {
            continue;
        }
        let lost = change.before_amount - change.after_amount;
        for feature in managers
            .buff
            .active_features_for_owner(&managers.hp, change.target_uid)
            .into_iter()
            .filter(|f| super::is_kind(f, BuffActKind::RadianceSettleCountAddBuff))
        {
            let [_, buff, rate] = feature.values.as_slice() else {
                continue;
            };
            let amount =
                (i64::from(lost) * i64::from(*rate) / 1000).clamp(0, i64::from(i32::MAX)) as i32;
            let Some(origin) = super::feature_command_origin(&feature) else {
                continue;
            };
            if amount == 0 {
                continue;
            }
            let grant = BuffCommand::Grant(BuffGrant {
                origin,
                source_uid: feature.source_uid,
                target_uid: change.target_uid,
                buff_id: *buff,
                amount: Some(amount),
                occurrences: 1,
                child_uid_reservations: 0,
            });
            output.push(RuleOp::Command(BattleCommand::Buff(grant.clone())));
            if !managers
                .buff
                .definition_features(*buff)
                .iter()
                .any(|f| super::is_kind(f, BuffActKind::Burn))
            {
                continue;
            }
            let mut predicted = managers.clone();
            let before = predicted.buff.buff_id_amount(change.target_uid, *buff);
            if predicted.execute_buff(grant).is_err() {
                continue;
            }
            let added = predicted.buff.buff_id_amount(change.target_uid, *buff) - before;
            if added <= 0 {
                continue;
            }
            let burn = predicted
                .buff
                .active_features_for_owner(&predicted.hp, change.target_uid)
                .into_iter()
                .find(|f| f.buff_id == *buff && super::is_kind(f, BuffActKind::Burn));
            let Some(mut burn) =
                burn.and_then(|f| super::subscriber_from_feature(f, EventKind::RoundEnd))
            else {
                continue;
            };
            burn.amount = added;
            // Settle the newly converted layers once. Existing Burn has already
            // settled in this phase and must not take another damage tick.
            output.extend(super::damage_over_time::damage_rule_ops(
                &predicted, pool, random, &burn,
            ));
            if !predicted
                .buff
                .has_buff_act_kind(change.target_uid, BuffActKind::LockBurn)
            {
                output.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Consume(
                    BuffConsume {
                        origin,
                        target_uid: change.target_uid,
                        selector: BuffSelector::ExactId(*buff),
                        amount: added - added / 2,
                        depleted: DepletedBuff::Remove,
                    },
                ))));
            }
        }
    }
    output
}
