use crate::engine::{
    damage::scale_permille,
    entity::attr::AttrId,
    event::payload::BattleEvent,
    manager::{
        BattleManagers,
        buff::{ActiveBuffFeature, BuffActInfoMarkerResult, BuffCommand, BuffSetState},
    },
    skill::rule::output::{BattleCommand, RuleOp},
};

use super::registry::BuffActKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoundationError {
    InvalidState,
    MultipleCarriers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mitigation {
    pub damage: i32,
    pub prevented: i32,
    pub source_uid: i64,
}

pub fn supports_shield(args: &[i32]) -> bool {
    matches!(args, [attr, rate, enhanced_buff, enhanced_rate]
        if AttrId::from_raw(*attr) == Some(AttrId::Attack)
            && *rate > 0
            && *enhanced_buff > 0
            && *enhanced_rate > 0)
}

pub fn mitigate(
    managers: &BattleManagers,
    target_uid: i64,
    damage: i32,
) -> Result<Option<Mitigation>, FoundationError> {
    let mut features = managers
        .buff
        .active_features_of_kind_matching(&managers.hp, BuffActKind::FoundationShield, |owner| {
            owner == target_uid
        })
        .into_iter()
        .filter(|feature| {
            managers.hp.current(feature.source_uid) > 0
                && managers.entity.is_main_combatant(feature.source_uid)
        });
    let Some(feature) = features.next() else {
        return Ok(None);
    };
    if features.next().is_some() {
        return Err(FoundationError::MultipleCarriers);
    }
    let [act_id, _, rate, enhanced_buff, enhanced_rate] = feature.values.as_slice() else {
        return Err(FoundationError::InvalidState);
    };
    let rate = if managers.buff.has_active_buff_id_or_type(
        feature.source_uid,
        managers.catalog().buff_type_id(*enhanced_buff),
    ) {
        *enhanced_rate
    } else {
        *rate
    };
    let attack = managers
        .buff
        .snapshot(feature.owner_uid, feature.buff_uid)
        .and_then(|buff| {
            buff.act_info
                .iter()
                .find(|info| info.act_id == Some(*act_id))
                .and_then(|info| info.param.get(1).or_else(|| info.param.first()))
                .copied()
        })
        .ok_or(FoundationError::InvalidState)?;
    let reduction = scale_permille(attack, rate);
    let after = damage.saturating_sub(reduction).max(0);
    Ok(Some(Mitigation {
        damage: after,
        prevented: damage.saturating_sub(after).max(0),
        source_uid: feature.source_uid,
    }))
}

/// Keep the shield's displayed mitigation limit synchronized with its owner's status.
pub fn shield_transaction_rule_ops(
    managers: &BattleManagers,
    event: &BattleEvent,
) -> Vec<(ActiveBuffFeature, RuleOp)> {
    let change = match event {
        BattleEvent::BuffAdded(change)
        | BattleEvent::BuffChanged(change)
        | BattleEvent::BuffRemoved(change) => change,
        _ => return Vec::new(),
    };
    let changed_type = managers.catalog().buff_type_id(change.buff_id);
    let mut ops = Vec::new();
    for feature in managers
        .buff
        .active_features_of_kind_matching(&managers.hp, BuffActKind::FoundationShield, |_| true)
        .into_iter()
    {
        let [_, _, base, enhanced_buff, enhanced] = feature.values.as_slice() else {
            continue;
        };
        let enhanced_type = managers.catalog().buff_type_id(*enhanced_buff);
        if feature.buff_uid != change.buff_uid
            && !(feature.source_uid == change.target_uid && enhanced_type == changed_type)
        {
            continue;
        }
        let Some(mut buff) = managers.buff.snapshot(feature.owner_uid, feature.buff_uid) else {
            continue;
        };
        let Some(info) = buff
            .act_info
            .iter_mut()
            .find(|info| info.act_id == Some(1146))
        else {
            continue;
        };
        let Some(attack) = info.param.get(1).copied() else {
            continue;
        };
        let rate = if managers
            .buff
            .has_active_buff_id_or_type(feature.source_uid, enhanced_type)
        {
            *enhanced
        } else {
            *base
        };
        let desired = vec![scale_permille(attack, rate), attack];
        if info.param == desired {
            continue;
        }
        info.param = desired.clone();
        let Some(origin) = super::feature_command_origin(&feature) else {
            continue;
        };
        ops.push((
            feature.clone(),
            RuleOp::Command(BattleCommand::Buff(BuffCommand::SetInternalState(
                BuffSetState {
                    origin,
                    target_uid: feature.owner_uid,
                    buff_uid: feature.buff_uid,
                    ex_info: None,
                    params: None,
                    act_info: Some(buff.act_info),
                },
            ))),
        ));
        ops.push((
            feature.clone(),
            RuleOp::BuffActInfoMarker(BuffActInfoMarkerResult {
                target_uid: feature.owner_uid,
                buff_uid: feature.buff_uid,
                act_id: 1146,
                params: desired,
                str_param: Some(String::new()),
                team_type: 0,
            }),
        ));
    }
    ops
}

#[cfg(test)]
mod tests;
