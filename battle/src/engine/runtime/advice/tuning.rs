//! Only suggest actions implemented by the live cloth skill handler. Power,
//! cooldowns, generated cards and merges come from that handler on a clone.
use super::*;
use crate::engine::skill::behavior::classify::BehaviorKind;
use sonettobuf::UseClothSkillRequest;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdviceTuning {
    pub skill_id: i32,
    pub target: i64,
    pub before: i32,
    pub after: i32,
    pub removed: Option<(i64, i32)>,
}

pub(super) type Tactic = Vec<(i32, i64)>;

fn cost(b: &BattleRuntime, skill: i32) -> Option<i32> {
    let team = b.fight.attacker.as_ref()?;
    let info = team
        .skill_infos
        .iter()
        .find(|s| s.skill_id == Some(skill))?;
    if info.cd.unwrap_or_default() > 0 || info.r#type.unwrap_or_default() != 0 {
        return None;
    }
    let uses = b.cloth_skill_uses.get(&skill).copied().unwrap_or_default();
    Some(
        b.managers
            .catalog()
            .cloth_skill_terms(team.cloth_id, skill, uses)?
            .0,
    )
}

fn discard(b: &BattleRuntime) -> Option<(i64, i32)> {
    // Same order and ultimate exclusions as unfinished_tune_steps.
    let m = &b.managers;
    let mut cards = m.card.clone();
    cards.finish_tuning_selection();
    cards.hand().iter().find_map(|c| {
        let skill = c.skill_id?;
        let uid = c.uid?;
        (skill > 0
            && !b.catalog.is_big_skill(skill)
            && !m
                .catalog()
                .skill_is_ultimate_for_model(skill, c.hero_id.unwrap_or_default())
            && !m
                .entity
                .identity(uid)
                .is_some_and(|u| u.ex_skill == Some(skill)))
        .then_some((uid, skill))
    })
}

pub(super) fn choices(b: &BattleRuntime) -> Vec<Tactic> {
    let Some(team) = b.fight.attacker.as_ref() else {
        return vec![];
    };
    let m = &b.managers;
    let power = b.round_state.power;
    let can = |id| cost(b, id).is_some_and(|c| c <= power);
    let mut result = vec![];
    let mut discard_only = false;
    if let Some(required) = cost(b, 30010501) {
        let hand = m.card.hand();
        let removal = can(30010502).then(|| discard(b)).flatten();
        let mut heroes = vec![];
        for e in &team.entitys {
            let Some(uid) = e.uid else { continue };
            if m.hp.current(uid) <= 0 || e.skill_group1.is_empty() || e.skill_group2.is_empty() {
                continue;
            }
            let template = e.skill_group1.iter().any(|&id| {
                b.catalog.get(id).is_some_and(|s| {
                    s.slots
                        .iter()
                        .any(|v| v.behavior.spec.kind == BehaviorKind::ButterflyDamage)
                })
            });
            let own =
                |c: &&sonettobuf::CardInfo| c.uid == Some(uid) && !c.temp_card.unwrap_or_default();
            let have = hand
                .iter()
                .filter(own)
                .any(|c| c.skill_id.is_some_and(|id| e.skill_group1.contains(&id)));
            let copies = hand.iter().any(|c| {
                c.temp_card == Some(true)
                    && c.uid == Some(uid)
                    && c.skill_id.is_some_and(|id| e.skill_group1.contains(&id))
            });
            let ritual = hand
                .iter()
                .any(|c| c.uid == Some(uid) && c.skill_id == e.ex_skill);
            let need = template && !have && (copies || ritual);
            let pair = hand
                .iter()
                .filter(own)
                .filter(|c| m.catalog().card_skill_rank(c) == 1)
                .count();
            let rate = e
                .skill_group1
                .first()
                .map(|&id| b.catalog.damage_rate(id))
                .unwrap_or_default();
            heroes.push(((need, template && (ritual || copies), pair > 0, rate), uid));
        }
        heroes.sort_by_key(|(k, _)| Reverse(*k));
        for (_, uid) in heroes.into_iter().take(2) {
            if power >= required {
                result.push(vec![(30010501, uid)]);
            } else if power + 10 >= required && removal.is_some() {
                result.push(vec![(30010502, 0), (30010501, uid)]);
            }
        }
        discard_only = power < required && power + 10 < required;
    }
    if can(30010502)
        && (discard_only || result.is_empty())
        && power < 90
        && discard(b).is_some_and(|(_, id)| m.catalog().skill_rank(id) <= 1)
    {
        result.push(vec![(30010502, 0)]);
    }
    // Universal, reshuffle, team moxie and device tuning.
    for skill in [30010201, 30010202, 30010401, 30010702] {
        if can(skill) {
            result.push(vec![(skill, 0)])
        }
    }
    if can(30010701) {
        if let Some(i) = m
            .card
            .hand()
            .iter()
            .position(|c| CardMechanic.is_device_card(m, c))
        {
            result.push(vec![(30010701, (i + 1) as i64)]);
        }
    }
    result
}

pub(super) fn apply(
    original: &Battle,
    tactic: &Tactic,
    cancelled: &dyn Fn() -> bool,
) -> Option<(Battle, Vec<AdviceTuning>)> {
    let mut board = original.clone();
    let mut actions = vec![];
    for &(skill, target) in tactic {
        let b = board.runtime();
        let before = b.round_state.power;
        if cancelled() || before < cost(b, skill)? {
            return None;
        }
        let removed = if skill == 30010502 {
            Some(discard(b)?)
        } else {
            None
        };
        board.use_cloth_skill(UseClothSkillRequest {
            skill_id: Some(skill),
            r#type: Some(0),
            from_id: Some(0),
            to_id: Some(target),
        })?;
        board.take_redeal_card_push();
        actions.push(AdviceTuning {
            skill_id: skill,
            target,
            before,
            after: board.runtime().round_state.power,
            removed,
        });
    }
    let now = board.runtime();
    let old = original.runtime();
    if now.managers.card.visible_cards() == old.managers.card.visible_cards()
        && !old
            .fight
            .attacker
            .iter()
            .flat_map(|t| &t.entitys)
            .filter_map(|e| e.uid)
            .any(|uid| now.managers.ex_point.get(uid) != old.managers.ex_point.get(uid))
    {
        return None;
    }
    Some((board, actions))
}
