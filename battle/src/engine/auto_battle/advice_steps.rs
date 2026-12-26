use super::*;
use crate::{
    AdviceStep,
    engine::skill::{
        action::SkillRequest,
        behavior::{card::allows_recorded_skill, classify::BehaviorKind},
        buff_act::{self, registry::BuffActKind},
    },
};

/// Keep replayed indices in sync with the same removal and adjacent merge code
/// the planner uses. Only the throw-away request receives print parameters.
pub(crate) fn advice_steps(
    managers: &BattleManagers,
    catalog: &SkillEffectCatalog,
    mut ap: i32,
    operations: &mut [BeginRoundOper],
    print_variant: usize,
) -> Option<Vec<AdviceStep>> {
    let mut cards = managers.card.clone();
    let mut steps = Vec::new();
    for op in operations {
        let command = RoundCommand::from_oper(op)?;
        if let RoundCommand::UseUniversal {
            universal_index,
            target_index,
        } = command
        {
            let skill_id = cards.hand().get(universal_index)?.skill_id?;
            let target = cards.hand().get(target_index)?.uid?;
            if !super::advice_moves::use_universal(&mut cards, universal_index, target_index) {
                return None;
            }
            steps.push(AdviceStep {
                index: universal_index + 1,
                move_to: Some(target_index + 1),
                uid: 0,
                skill_id,
                target,
                cost: 0,
                choice: None,
                choice_uid: None,
            });
            continue;
        }
        if let RoundCommand::MoveCard {
            from_index,
            to_index,
        } = command
        {
            let cost = super::advice_moves::move_cost(managers);
            let card = cards.hand().get(from_index)?;
            let (uid, skill_id) = (card.uid?, card.skill_id?);
            if cost > ap || !cards.move_card(from_index, to_index) {
                return None;
            }
            cards.compose_adjacent();
            ap -= cost;
            steps.push(AdviceStep {
                index: from_index + 1,
                move_to: Some(to_index + 1),
                uid,
                skill_id,
                target: 0,
                cost,
                choice: None,
                choice_uid: None,
            });
            continue;
        }
        let RoundCommand::PlayCard {
            card_index,
            target_uid: Some(target),
            chosen_skill_id,
            ..
        } = command
        else {
            return None;
        };
        let card = cards.visible_card(card_index)?;
        let (uid, skill_id) = card_identity(card, chosen_skill_id)?;
        let cost = action_point_cost(
            card,
            uid,
            skill_id,
            managers,
            catalog,
            cards.is_paid_hero_precast_hand(card_index),
        );
        if cost > ap {
            return None;
        }
        ap -= cost;
        let mut recorded_skill = None;
        if catalog
            .get(skill_id)?
            .slots
            .iter()
            .any(|slot| slot.behavior.spec.kind == BehaviorKind::BufferflyRecordSkill)
        {
            let record = print_target(managers, &cards, uid, catalog, print_variant)?;
            op.card_param1 = Some(format!("{}#{}", record.skill_id, record.source_uid));
            recorded_skill = Some(record);
        }
        steps.push(AdviceStep {
            index: card_index + 1,
            move_to: None,
            choice_uid: recorded_skill.map(|s| s.source_uid),
            uid,
            skill_id: card.skill_id?,
            target,
            cost,
            choice: recorded_skill.map(|s| s.skill_id).or(chosen_skill_id),
        });
        if !play_card(
            &mut cards,
            CardPlay {
                origin: CARD_PLAY_ORIGIN,
                hand_index: card_index,
                target_uid: Some(target),
                chosen_skill_id,
                choice: None,
                recorded_skill,
            },
        ) {
            return None;
        }
    }
    (!steps.is_empty()).then_some(steps)
}

/// Printing needs a spell that is still present at this point in the sequence.
/// Treat copies of the same skill as one template. Try the damage recorder and
/// a different high-rank template, not simply whichever spell is leftmost.
fn print_target(
    managers: &BattleManagers,
    cards: &CardManager,
    uid: i64,
    catalog: &SkillEffectCatalog,
    variant: usize,
) -> Option<SkillRequest> {
    let rules = managers.catalog();
    let feature = managers
        .buff
        .active_features(&managers.hp)
        .into_iter()
        .find(|f| f.owner_uid == uid && buff_act::is_kind(f, BuffActKind::ButterflyRecordSkill))?;
    let mut seen = HashSet::new();
    let mut templates = cards
        .hand()
        .iter()
        .enumerate()
        .filter_map(|(index, card)| {
            let (source_uid, skill_id) = card_identity(card, None)?;
            if card.temp_card.unwrap_or_default()
                || managers.hp.current(source_uid) <= 0
                || !seen.insert((source_uid, skill_id))
                || !allows_recorded_skill(rules, &feature, skill_id)
            {
                return None;
            }
            let source = managers.entity.identity(source_uid)?;
            if !source.skill_group1.contains(&skill_id) && !source.skill_group2.contains(&skill_id)
            {
                return None;
            }
            Some((
                (
                    source_uid == uid
                        && source.skill_group1.contains(&skill_id)
                        && catalog.is_attack(skill_id),
                    rules.card_skill_rank(card),
                    catalog.is_attack(skill_id),
                    catalog.damage_rate(skill_id),
                    Reverse(index),
                ),
                SkillRequest {
                    source_uid,
                    skill_id,
                },
            ))
        })
        .collect::<Vec<_>>();
    templates.sort_by_key(|(key, _)| Reverse(*key));
    templates.get(variant).map(|(_, request)| *request)
}
