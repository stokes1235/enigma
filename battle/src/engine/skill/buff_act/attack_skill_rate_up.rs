use crate::engine::{
    damage::{DamageRateComposition, DamageRateTerm},
    manager::BattleManagers,
    skill::effect::SkillEffectCatalog,
};

use super::registry::BuffActKind;

pub fn supports(args: &[i32]) -> bool {
    matches!(args, [first, second, third, exceptions @ ..]
        if *first >= 0 && *second >= 0 && *third >= 0
            && exceptions.iter().all(|skill| *skill > 0))
}

// Vila's song increases the primary hit's coefficient. It must not roll
// another critical hit or increase linked damage and secondary targets.
pub fn rate_term(
    managers: &BattleManagers,
    catalog: &SkillEffectCatalog,
    source_uid: i64,
    skill_id: i32,
    effect_skill_id: i32,
) -> Option<DamageRateTerm> {
    let rank = crate::engine::skill::action::effective_skill_rank(managers, source_uid, skill_id);
    if !(1..=3).contains(&rank) || !catalog.is_attack(effect_skill_id) {
        return None;
    }
    let rate = managers
        .buff
        .active_features_of_kind_matching(&managers.hp, BuffActKind::AttackSkillRateUp, |uid| {
            uid == source_uid
        })
        .into_iter()
        .filter(|feature| feature.owner_alive)
        .filter_map(|feature| {
            let [_, first, second, third, exceptions @ ..] = feature.values.as_slice() else {
                return None;
            };
            (!exceptions.contains(&skill_id))
                .then_some([*first, *second, *third][rank as usize - 1])
        })
        .sum::<i32>();
    (rate != 0).then_some(DamageRateTerm {
        opcode: 751,
        rate,
        career_scaled: true,
        composition: DamageRateComposition::Additive,
    })
}
