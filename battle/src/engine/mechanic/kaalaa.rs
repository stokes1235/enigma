use crate::engine::{
    manager::BattleManagers,
    skill::{
        action::{ActionEvent, SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
        behavior::classify::BehaviorKind,
        effect::SkillEffectCatalog,
    },
};

// The hidden half of Insight III is a table of nine gated DirectUseSkill
// rows, with no event driver. Resolve exactly one of them from the planets
// actually removed, before the newly granted moons can affect the result.
pub(crate) fn insight_cast(
    managers: &BattleManagers,
    catalog: &SkillEffectCatalog,
    action: &ActionEvent,
) -> Option<SkillInvocation> {
    if action.removed_self_buff_types.is_empty()
        || !catalog.is_big_skill(action.skill_id)
        || managers.entity.model_id(action.source_uid) != Some(3070)
        || managers.hp.current(action.source_uid) <= 0
    {
        return None;
    }
    let passive = managers.entity.passive_skills(action.source_uid)?.iter().find(|&&id| {
        matches!(id, 30700171..=30700173 | 307001711..=307001714 | 307001721..=307001724 | 307001731..=307001734)
    })?;
    let removal = catalog.get(action.skill_id)?.slots.iter().find(|slot| {
        matches!(
            slot.behavior.spec.kind,
            BehaviorKind::DisperseForce2 | BehaviorKind::DisperseForce3
        ) && slot.behavior.args.len() == 3
    })?;
    let [saturn, mars, moon] = removal.behavior.args.as_slice() else {
        return None;
    };
    // Within each tier the configured slots are in tie priority order.
    let counts = [moon, saturn, mars].map(|planet| {
        action
            .removed_self_buff_types
            .iter()
            .filter(|&id| id == planet)
            .count()
    });
    let maximum = *counts.iter().max()?;
    if maximum == 0 {
        return None;
    }
    let planet = counts.iter().position(|&count| count == maximum)?;
    let slot = catalog
        .get(*passive)?
        .slots
        .get((3 - maximum.min(3)) * 3 + planet)?;
    let mut cast = SkillInvocation::from(SkillRequest {
        source_uid: action.source_uid,
        skill_id: slot.behavior.arg(0)?,
    });
    cast.target = SkillTarget::Explicit(action.target_uid);
    cast.mode = SkillExecutionMode::Active;
    Some(cast)
}
