//! Order a recommendation by skill dependencies, then re-resolve the visible
//! slots. Never sort the wire indices themselves: removals may trigger merges.
use super::{Candidate, Support, card_identity, play_card, play_operation};
use crate::{
    AdviceStep,
    engine::{
        manager::{
            BattleManagers,
            card::{
                CARD_PLAY_ORIGIN, CardManager, CardPlay, EnchantedType, deck::has_enchant_type,
            },
        },
        round::command::RoundCommand,
        skill::{
            behavior::classify::BehaviorKind,
            effect::{SkillEffectCatalog, catalog::SkillEffectTag},
        },
    },
};
use sonettobuf::{BeginRoundOper, CardInfo};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    Print,
    Prepare,
    Normal,
    Convert,
    Settle,
    // Weaker records first, so the larger coefficient also sees their hits.
    Record(i32),
}

fn contains(catalog: &SkillEffectCatalog, skill: i32, kind: BehaviorKind) -> bool {
    catalog.get(skill).is_some_and(|effect| {
        effect
            .slots
            .iter()
            .any(|slot| slot.behavior.spec.kind == kind)
    })
}

fn stage(managers: &BattleManagers, catalog: &SkillEffectCatalog, uid: i64, skill: i32) -> Stage {
    if contains(catalog, skill, BehaviorKind::BufferflyRecordSkill) {
        return Stage::Print;
    }
    // A rank-one spell may be rewritten before execution by a matching
    // ordinary spell anywhere in the action queue. Use its real upgrade path.
    let upgraded = managers.card.upgraded_skill(uid, skill);
    if contains(catalog, skill, BehaviorKind::ButterflyDamage)
        || (upgraded != skill && contains(catalog, upgraded, BehaviorKind::ButterflyDamage))
    {
        return Stage::Record(managers.catalog().skill_rank(skill));
    }
    if super::advice_presets::settles_poison(catalog, skill) {
        return Stage::Settle;
    }
    if super::advice_presets::converts_poison(catalog, skill) {
        return Stage::Convert;
    }
    let tag = catalog.effect_tag(skill);
    if !catalog.is_attack(skill)
        && (tag == SkillEffectTag::Buff as i32 || tag == SkillEffectTag::Debuff as i32)
    {
        Stage::Prepare
    } else {
        Stage::Normal
    }
}

pub(super) fn last_template(
    cards: &CardManager,
    card: &CardInfo,
    source: &crate::engine::skill::target::TargetEntity,
    catalog: &SkillEffectCatalog,
) -> bool {
    contains(catalog, source.ex_skill, BehaviorKind::BufferflyRecordSkill)
        && cards
            .hand()
            .iter()
            .filter(|c| {
                c.uid == card.uid
                    && !c.temp_card.unwrap_or_default()
                    && c.skill_id
                        .is_some_and(|id| source.skill_group1.contains(&id))
            })
            .count()
            == 1
}

/// Selection and execution order are separate. Reserve an AP for a natural
/// copy alongside its prints. The ordinary selection tiebreaker favors other
/// heroes once the first natural copy has been paid for.
pub(super) fn order_key(
    candidate: &Candidate,
    card: &CardInfo,
    managers: &BattleManagers,
    catalog: &SkillEffectCatalog,
) -> i32 {
    if candidate.support == Support::Urgent {
        return 5;
    }
    match stage(managers, catalog, candidate.source_uid, candidate.skill_id) {
        Stage::Print => 4,
        Stage::Record(_)
            if candidate.first_for_owner
                && !card.temp_card.unwrap_or_default()
                && managers.card.hand().iter().any(|other| {
                    other.uid == card.uid
                        && has_enchant_type(other, EnchantedType::Lorenz)
                        && other.skill_id.is_some_and(|id| {
                            matches!(
                                stage(managers, catalog, candidate.source_uid, id),
                                Stage::Record(_)
                            )
                        })
                }) =>
        {
            2
        }
        _ if candidate.ultimate => 3,
        _ => 0,
    }
}

struct Selected {
    card: CardInfo,
    paid_precast: bool,
    play: CardPlay,
    stage: Stage,
}

/// Replay a particular permutation on a copy of the hand. A merge that
/// consumes a requested card invalidates the permutation, not the live hand.
fn reindex(mut cards: CardManager, selected: &[&Selected]) -> Option<Vec<BeginRoundOper>> {
    let mut result = Vec::with_capacity(selected.len());
    for item in selected {
        let index = cards
            .hand()
            .iter()
            .chain(cards.team_cards())
            .enumerate()
            .filter(|(i, c)| {
                *c == &item.card && cards.is_paid_hero_precast_hand(*i) == item.paid_precast
            })
            .min_by_key(|(i, _)| i.abs_diff(item.play.hand_index))?
            .0;
        let play = CardPlay {
            hand_index: index,
            ..item.play.clone()
        };
        result.push(play_operation(
            index,
            play.target_uid?,
            play.chosen_skill_id,
        ));
        if !play_card(&mut cards, play) {
            return None;
        }
    }
    Some(result)
}

pub(crate) fn order_operations(
    managers: &BattleManagers,
    catalog: &SkillEffectCatalog,
    ops: &mut [BeginRoundOper],
) {
    if ops.len() < 2 {
        return;
    }
    let mut cards = managers.card.clone();
    let mut selected = Vec::with_capacity(ops.len());
    let mut offset = 0;
    for (i, op) in ops.iter().enumerate() {
        let Some(command) = RoundCommand::from_oper(op) else {
            return;
        };
        if let RoundCommand::UseUniversal {
            universal_index,
            target_index,
        } = command
        {
            if !selected.is_empty()
                || !super::advice_moves::use_universal(&mut cards, universal_index, target_index)
            {
                return;
            }
            offset = i + 1;
            continue;
        }
        if let RoundCommand::MoveCard {
            from_index,
            to_index,
        } = command
        {
            if !selected.is_empty() || !cards.move_card(from_index, to_index) {
                return;
            }
            cards.compose_adjacent();
            offset = i + 1;
            continue;
        }
        let RoundCommand::PlayCard {
            card_index,
            target_uid,
            chosen_skill_id,
            recorded_skill,
        } = command
        else {
            return;
        };
        let Some(card) = cards.visible_card(card_index) else {
            return;
        };
        let Some((uid, skill)) = card_identity(card, chosen_skill_id) else {
            return;
        };
        let play = CardPlay {
            origin: CARD_PLAY_ORIGIN,
            hand_index: card_index,
            target_uid,
            chosen_skill_id,
            choice: None,
            recorded_skill,
        };
        selected.push(Selected {
            card: card.clone(),
            paid_precast: cards.is_paid_hero_precast_hand(card_index),
            play: play.clone(),
            stage: stage(managers, catalog, uid, skill),
        });
        if !play_card(&mut cards, play) {
            return;
        }
    }
    if selected.is_sorted_by_key(|item| item.stage) {
        return;
    }
    let mut initial = managers.card.clone();
    for op in &ops[..offset] {
        if let Some(RoundCommand::UseUniversal {
            universal_index,
            target_index,
        }) = RoundCommand::from_oper(op)
        {
            if !super::advice_moves::use_universal(&mut initial, universal_index, target_index) {
                return;
            }
            continue;
        }
        let Some(RoundCommand::MoveCard {
            from_index,
            to_index,
        }) = RoundCommand::from_oper(op)
        else {
            return;
        };
        if !initial.move_card(from_index, to_index) {
            return;
        }
        initial.compose_adjacent();
    }
    // Preserve already-finished tactical choices such as which target and
    // which choice option. If full setup-first ordering would alter a merge,
    // retry with only the record-dependent spells deferred.
    let mut ordered: Vec<_> = selected.iter().collect();
    ordered.sort_by_key(|item| item.stage);
    if let Some(result) = reindex(initial.clone(), &ordered) {
        ops[offset..].clone_from_slice(&result);
        return;
    }
    selected.sort_by_key(|item| matches!(item.stage, Stage::Record(_)));
    if let Some(result) = reindex(initial, &selected.iter().collect::<Vec<_>>()) {
        ops[offset..].clone_from_slice(&result);
    }
}

/// Reject a stale first-card prefix if it cannot be reordered legally. A
/// Lorenz enchant alone is not a record: a printed ally attack is a source.
pub(crate) fn order_valid(
    steps: &[AdviceStep],
    managers: &BattleManagers,
    catalog: &SkillEffectCatalog,
) -> bool {
    let mut recording = false;
    for step in steps.iter().filter(|s| s.move_to.is_none()) {
        let id = if step.choice_uid.is_some() {
            step.skill_id
        } else {
            step.choice.unwrap_or(step.skill_id)
        };
        match stage(managers, catalog, step.uid, id) {
            Stage::Record(_) => recording = true,
            _ if recording && catalog.is_attack(id) => return false,
            _ => {}
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonettobuf::{CardEnchant, Fight};

    #[test]
    fn printed_and_natural_lorentz_records_follow_damage_after_slot_changes() {
        crate::test_support::init_config();
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../runtime/tests/fixtures/drake_lorentz_capture_627.json"
        ))
        .unwrap();
        let fight: Fight = serde_json::from_value(fixture["fight"].clone()).unwrap();
        let catalog = SkillEffectCatalog::from_fight(crate::test_support::game_data(), &fight);
        let mut managers = BattleManagers::seeded(&fight);
        let normal = |uid, id| CardInfo {
            uid: Some(uid),
            skill_id: Some(id),
            ..Default::default()
        };
        let printed = |uid, id| CardInfo {
            temp_card: Some(true),
            enchants: vec![CardEnchant {
                enchant_id: Some(EnchantedType::Lorenz.id()),
                duration: Some(1),
                ..Default::default()
            }],
            ..normal(uid, id)
        };
        let attacker = fight.attacker.as_ref().unwrap();
        let uid_for = |model_id| {
            attacker
                .entitys
                .iter()
                .find(|hero| hero.model_id == Some(model_id))
                .and_then(|hero| hero.uid)
                .expect("advisor fixture must contain the requested hero")
        };
        let lorentz = uid_for(3139);
        let drake = uid_for(3158);
        let beryl = uid_for(3134);
        managers.card.resync_hand(vec![
            printed(lorentz, 31390117),
            normal(drake, 31580117),
            printed(beryl, 31345111),
            normal(lorentz, 31390118),
        ]);
        assert!(matches!(
            stage(&managers, &catalog, lorentz, 31390117),
            Stage::Record(_)
        ));
        assert_eq!(stage(&managers, &catalog, lorentz, 31390134), Stage::Print);
        let before = managers.card.clone();
        let mut ops = vec![play_operation(0, -2, None); 4];
        let decode = |ops: &mut [BeginRoundOper]| {
            super::super::advice_steps(&managers, &catalog, 4, ops, 0).unwrap()
        };
        assert!(!order_valid(&decode(&mut ops), &managers, &catalog));
        order_operations(&managers, &catalog, &mut ops);
        assert!(order_valid(&decode(&mut ops), &managers, &catalog));
        assert_eq!(
            ops.iter().map(|v| v.param1.unwrap()).collect::<Vec<_>>(),
            [2, 2, 1, 1]
        );
        assert_eq!(managers.card, before);
    }
}
