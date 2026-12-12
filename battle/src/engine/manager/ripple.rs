use super::{BattleManagers, buff::BuffPlan, hp};
use crate::engine::skill::buff_act;

pub(super) struct BalancePlan {
    pub reset: BuffPlan,
    pub remove: BuffPlan,
    pub marker: super::buff::BuffActInfoMarkerResult,
}

pub(super) fn prepare(
    managers: &BattleManagers,
    command: &mut hp::HpCommand,
) -> Result<Option<BalancePlan>, hp::HpCommandError> {
    let hp::HpCommand::Damage(hit) = command else {
        return Ok(None);
    };
    if hit.hurt.damage_from != hp::HurtDamageFromType::Skill
        || !matches!(
            hit.effect_kind,
            hp::DamageEffectKind::Normal | hp::DamageEffectKind::Critical
        )
    {
        return Ok(None);
    }
    let Some(mitigation) = buff_act::ripple_balance::mitigate(managers, hit.target_uid, hit.amount)
        .map_err(|_| hp::HpCommandError::InvalidRippleBalance)?
    else {
        return Ok(None);
    };
    hit.amount = mitigation.damage;
    let Some(clear) = mitigation.clear else {
        return Ok(None);
    };
    let plan = |command| {
        managers
            .plan_buff(command)
            .map_err(|_| hp::HpCommandError::InvalidRippleBalance)
    };
    Ok(Some(BalancePlan {
        reset: plan(clear.reset)?,
        remove: plan(clear.remove)?,
        marker: clear.marker,
    }))
}
