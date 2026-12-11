use sonettobuf::{BuffActInfo, BuffInfo};

use crate::engine::{
    damage::scale_permille,
    manager::{
        BattleManagers,
        buff::{ActiveBuffFeature, BuffActInfoMarkerResult, BuffCommand, BuffSetState},
    },
    skill::rule::CommandOrigin,
};

use super::registry::BuffActKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CounterError {
    InvalidState,
    MissingCarrier,
    MultipleCarriers,
}

pub struct CounterUpdate {
    pub command: BuffCommand,
    pub marker: BuffActInfoMarkerResult,
}

struct CounterState {
    feature: ActiveBuffFeature,
    buff: BuffInfo,
    act_id: i32,
    current: i32,
    maximum: i32,
}

pub fn supports(args: &[i32]) -> bool {
    matches!(args, [capacity, first_rate, second_rate]
        if *capacity > 0 && *first_rate > 0 && *second_rate > 0)
}

pub fn initial_act_info(source_attack: i32, values: &[i32]) -> Option<BuffActInfo> {
    let [act_id, capacity, first_rate, second_rate] = values else {
        return None;
    };
    supports(&[*capacity, *first_rate, *second_rate]).then(|| BuffActInfo {
        act_id: Some(*act_id),
        param: vec![0, scale_permille(source_attack, *capacity)],
        str_param: Some(String::new()),
    })
}

pub fn update(
    managers: &BattleManagers,
    owner_uid: i64,
    amount: i32,
) -> Result<Option<CounterUpdate>, CounterError> {
    if amount <= 0 {
        return Ok(None);
    }
    let state = state(managers, owner_uid)?;
    let next = state.current.saturating_add(amount).min(state.maximum);
    if next == state.current {
        return Ok(None);
    }
    let origin = super::feature_command_origin(&state.feature).ok_or(CounterError::InvalidState)?;
    Ok(Some(set(state, next, origin)?))
}

pub fn consume(
    managers: &BattleManagers,
    owner_uid: i64,
    origin: CommandOrigin,
) -> Result<Option<(CounterUpdate, i32)>, CounterError> {
    let state = state(managers, owner_uid)?;
    if state.current <= 0 {
        return Ok(None);
    }
    let current = state.current;
    Ok(Some((set(state, 0, origin)?, current)))
}

pub fn riposte_additional(
    managers: &BattleManagers,
    actor: i64,
) -> Vec<(
    ActiveBuffFeature,
    super::additional_damage::AdditionalDamageSpec,
)> {
    managers
        .buff
        .active_features_of_kind_matching(&managers.hp, BuffActKind::FoundationCounter, |_| true)
        .into_iter()
        .filter_map(|feature| {
            if !feature.owner_alive
                || !managers.entity.is_main_combatant(feature.owner_uid)
                || feature.owner_uid == actor
                || managers.entity.team_type(feature.owner_uid) != managers.entity.team_type(actor)
            {
                return None;
            }
            let [_, _, base, scale] = feature.values.as_slice() else {
                return None;
            };
            let state = state(managers, feature.owner_uid).ok()?;
            let bonus = i64::from(state.current) * i64::from(*scale) / i64::from(state.maximum);
            let rate =
                (i64::from(*base) * (1000 + bonus) / 1000).clamp(0, i64::from(i32::MAX)) as i32;
            Some((
                feature,
                super::additional_damage::AdditionalDamageSpec {
                    formula: crate::engine::damage::DamageFormula::CreditedSourceAdditional,
                    rate,
                    secondary_rate: rate,
                    extra_rate: rate,
                    extra_secondary_rate: rate,
                    temp_buff_id: 0,
                    remove_buff_id: 0,
                    credited_source_uid: state.feature.owner_uid,
                    extra_eureka_cost: 0,
                    power_id: 0,
                    source_count_cost: 0,
                    requires_assassination: false,
                },
            ))
        })
        .collect()
}

fn state(managers: &BattleManagers, owner_uid: i64) -> Result<CounterState, CounterError> {
    let mut features = managers
        .buff
        .active_features_of_kind_matching(&managers.hp, BuffActKind::FoundationCounter, |owner| {
            owner == owner_uid
        })
        .into_iter();
    let Some(feature) = features.next() else {
        return Err(CounterError::MissingCarrier);
    };
    if features.next().is_some() {
        return Err(CounterError::MultipleCarriers);
    }
    let act_id = feature.act_id().ok_or(CounterError::InvalidState)?;
    let buff = managers
        .buff
        .snapshot(owner_uid, feature.buff_uid)
        .ok_or(CounterError::InvalidState)?;
    let mut matching = buff
        .act_info
        .iter()
        .filter(|info| info.act_id == Some(act_id));
    let info = matching.next().ok_or(CounterError::InvalidState)?;
    if matching.next().is_some() || info.str_param.as_deref() != Some("") {
        return Err(CounterError::InvalidState);
    }
    let [current, maximum] = info.param.as_slice() else {
        return Err(CounterError::InvalidState);
    };
    if *maximum <= 0 || !(0..=*maximum).contains(current) {
        return Err(CounterError::InvalidState);
    }
    let current = *current;
    let maximum = *maximum;
    Ok(CounterState {
        feature,
        buff,
        act_id,
        current,
        maximum,
    })
}

fn set(
    mut state: CounterState,
    next: i32,
    origin: CommandOrigin,
) -> Result<CounterUpdate, CounterError> {
    let info = state
        .buff
        .act_info
        .iter_mut()
        .find(|info| info.act_id == Some(state.act_id))
        .ok_or(CounterError::InvalidState)?;
    let maximum = state.maximum;
    info.param = vec![next, maximum];
    info.str_param = Some(String::new());
    Ok(CounterUpdate {
        command: BuffCommand::SetInternalState(BuffSetState {
            origin,
            target_uid: state.feature.owner_uid,
            buff_uid: state.feature.buff_uid,
            ex_info: None,
            params: None,
            act_info: Some(state.buff.act_info),
        }),
        marker: BuffActInfoMarkerResult {
            target_uid: state.feature.owner_uid,
            buff_uid: state.feature.buff_uid,
            act_id: state.act_id,
            params: vec![next, maximum],
            str_param: Some(String::new()),
            team_type: 0,
        },
    })
}

#[cfg(test)]
mod tests;
