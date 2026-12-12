use crate::engine::{
    event::payload::{BattleEvent, BuffFeatureTriggeredEvent},
    manager::buff::{BuffCommand, BuffConsume, BuffSelector, DepletedBuff},
    skill::{
        rule::output::{BattleCommand, RuleOp},
        subscriber::BuffActSubscriber,
    },
};

pub(crate) fn is_bullet(
    managers: &crate::engine::manager::BattleManagers,
    owner_uid: i64,
    buff_uid: i64,
) -> bool {
    managers
        .buff
        .active_features_for_owner(&managers.hp, owner_uid)
        .iter()
        .any(|feature| {
            feature.buff_uid == buff_uid
                && super::feature_kind(feature) == Some(super::registry::BuffActKind::Bullet)
        })
}

/// Lopera's arsenal prevents a triggered bullet's last charge from being
/// consumed. Explicit conversions or dispels are separate operations.
pub(crate) fn preserves_last_charge(
    managers: &crate::engine::manager::BattleManagers,
    owner_uid: i64,
    buff_uid: i64,
) -> bool {
    if !managers
        .buff
        .has_buff_act_kind(owner_uid, super::registry::BuffActKind::LockBulletCountDecr)
        || !is_bullet(managers, owner_uid, buff_uid)
    {
        return false;
    }
    managers
        .buff
        .snapshot(owner_uid, buff_uid)
        .is_some_and(|buff| {
            let count = buff.count.unwrap_or_default();
            if count > 0 {
                count <= 1
            } else {
                buff.layer.unwrap_or_default() == 1
            }
        })
}

pub fn rule_ops(subscriber: &BuffActSubscriber, event: &BattleEvent) -> Option<Vec<RuleOp>> {
    if !subscriber.owner_alive {
        return Some(Vec::new());
    }
    match event {
        BattleEvent::SkillAction(action)
            if action.source_uid == subscriber.owner_uid && action.is_attack =>
        {
            Some(vec![RuleOp::Publish(BattleEvent::BuffFeatureTriggered(
                BuffFeatureTriggeredEvent {
                    owner_uid: subscriber.owner_uid,
                    source_uid: subscriber.source_uid,
                    target_uid: action.target_uid,
                    buff_uid: subscriber.buff_uid,
                    buff_id: subscriber.buff_id,
                    act_id: subscriber.key.definition.opcode,
                },
            ))])
        }
        _ => Some(Vec::new()),
    }
}

/// AddToTarget fires before SkillCast is published. Consume its bullet only
/// after publishing the Bullet trigger so its last use still drives passives.
pub fn subscriber_rule_ops(
    managers: &crate::engine::manager::BattleManagers,
    pool: &crate::engine::skill::target::TargetPool,
    subscriber: &BuffActSubscriber,
    event: &BattleEvent,
) -> Option<Vec<RuleOp>> {
    let mut ops = rule_ops(subscriber, event)?;
    let BattleEvent::SkillAction(action) = event else {
        return Some(ops);
    };
    if ops.is_empty()
        || !managers.catalog().buff_has_effect_count(subscriber.buff_id)
        || preserves_last_charge(managers, subscriber.owner_uid, subscriber.buff_uid)
    {
        return Some(ops);
    }
    let features = managers
        .buff
        .active_features_for_owner(&managers.hp, subscriber.owner_uid);
    let carrier_features = features
        .iter()
        .filter(|feature| feature.buff_uid == subscriber.buff_uid)
        .collect::<Vec<_>>();
    // Other bullet definitions can have additional independently timed effects;
    // do not consume their carrier ahead of those effects.
    let simple_add_to_target = carrier_features
        .iter()
        .any(|feature| feature.act_id() == Some(503))
        && carrier_features
            .iter()
            .all(|feature| matches!(feature.act_id(), Some(503 | 827)));
    let targets = if action.target_uids.is_empty() {
        std::slice::from_ref(&action.target_uid)
    } else {
        action.target_uids.as_slice()
    };
    let has_enemy_target = targets.iter().any(|uid| {
        *uid != 0 && pool.source_is_attacker(*uid) != pool.source_is_attacker(subscriber.owner_uid)
    });
    if simple_add_to_target && has_enemy_target {
        ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Consume(
            BuffConsume {
                origin: super::command_origin(subscriber)?,
                target_uid: subscriber.owner_uid,
                selector: BuffSelector::Uid(subscriber.buff_uid),
                amount: 1,
                depleted: DepletedBuff::Remove,
            },
        ))));
    }
    Some(ops)
}

#[cfg(test)]
mod tests {
    use crate::engine::event::{kind::EventKind, subscription::SubscriptionKey};

    use super::*;

    #[test]
    fn skill_cast_publishes_the_feature_without_owning_carrier_consumption() {
        let mut subscriber = BuffActSubscriber {
            owner_uid: 10,
            source_uid: 10,
            buff_uid: 20,
            buff_id: 30,
            team_type: 1,
            owner_alive: true,
            amount: 1,
            key: SubscriptionKey::new(
                EventKind::SkillCast,
                crate::engine::skill::rule::DefinitionKey::new(827, "Bullet"),
            ),
            act_type: "Bullet".to_owned(),
            effect_time: 208,
            effect_condition: 3,
            args: Vec::new(),
            raw: "827".to_owned(),
        };

        let definition = super::super::registry::find(827, "Bullet").unwrap();
        assert_eq!(
            definition.runtime.frame_scope,
            super::super::registry::RuntimeFrameScope::SubscriberFrame
        );
        assert_eq!(
            definition.runtime.frame_source,
            super::super::registry::RuntimeFrameSource::Applier
        );
        let event = BattleEvent::SkillAction(crate::engine::skill::action::SkillActionEvent {
            source_uid: 10,
            card_index: 0,
            target_uid: -1,
            skill_id: 100,
            is_attack: true,
            target_uids: vec![-1],
            attacked_target_uids: vec![-1],
            phase: crate::engine::skill::action::SkillPhase::HitPassives,
            skill_slot: 0,
            rank: 1,
            skill_type: 0,
            effect_tag: 1,
            assassinate: false,
            ignore_riposte: false,
            damage_amount: 1,
            kill_count: 0,
            crit_count: 0,
            guard_break_count: 0,
            additional_moxie: 0,
            extra_skill_kind: 0,
            mode: crate::engine::skill::action::SkillExecutionMode::Active,
            teammate_injury_count: 0,
            teammate_injury_count_not_reset: 0,
            team_injury_count_round: 0,
            card_enchants: Vec::new(),
            buff_additions: Vec::new(),
        });
        assert!(matches!(
            rule_ops(&subscriber, &event).as_deref(),
            Some([RuleOp::Publish(BattleEvent::BuffFeatureTriggered(trigger))])
                if trigger.owner_uid == 10
                    && trigger.target_uid == -1
                    && trigger.buff_uid == 20
                    && trigger.act_id == 827
        ));
        subscriber.owner_alive = false;
        assert_eq!(rule_ops(&subscriber, &event), Some(Vec::new()));
    }
}
