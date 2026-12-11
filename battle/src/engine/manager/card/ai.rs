use rand::Rng;
use sonettobuf::{CardInfo, Fight};

use crate::engine::{
    manager::{
        BattleManagers,
        eureka::{EurekaManager, PowerType},
        ex_point::ExPointManager,
    },
    runtime::determinism::RoundDeterminism,
    skill::{
        effect::SkillEffectCatalog,
        target::{TargetContext, TargetPool, TargetRequest, TargetResolver},
    },
};

use super::pool::{active_enemy_entities, active_player_uids, card_for};

pub fn generate_ai_deck<R: Rng + ?Sized>(
    fight: &Fight,
    ex_point: &ExPointManager,
    eureka: &EurekaManager,
    rng: &mut R,
) -> Vec<CardInfo> {
    generate_ai_deck_with_extra_actions(fight, ex_point, eureka, 0, rng)
}

pub fn generate_ai_deck_with_extra_actions<R: Rng + ?Sized>(
    fight: &Fight,
    ex_point: &ExPointManager,
    eureka: &EurekaManager,
    extra_actions: i32,
    rng: &mut R,
) -> Vec<CardInfo> {
    let cards = selectable_cards(config::try_get(), fight, ex_point, eureka);
    generate_from_cards(&active_player_uids(fight), cards, extra_actions, rng)
}

pub(super) fn generate_from_cards<R: Rng + ?Sized>(
    target_uids: &[i64],
    cards: Vec<CardInfo>,
    extra_actions: i32,
    rng: &mut R,
) -> Vec<CardInfo> {
    if target_uids.is_empty() {
        return Vec::new();
    }
    let mut cards = cards
        .into_iter()
        .map(|mut card| {
            card.target_uid = target_uids
                .get(rng.random_range(0..target_uids.len()))
                .copied();
            card
        })
        .collect::<Vec<_>>();
    let candidates = cards.clone();
    let action_count = action_count(cards.len(), extra_actions);
    cards.truncate(action_count);
    while cards.len() < action_count {
        let mut card = candidates[rng.random_range(0..candidates.len())].clone();
        card.target_uid = target_uids
            .get(rng.random_range(0..target_uids.len()))
            .copied();
        cards.push(card);
    }
    cards
}

pub(crate) fn resolve_configured_targets(
    fight: &Fight,
    managers: &BattleManagers,
    catalog: &SkillEffectCatalog,
    determinism: &RoundDeterminism,
    cards: &mut [CardInfo],
) -> Result<(), String> {
    let pool = TargetPool::from_fight_with_catalog(managers.catalog(), fight);
    resolve_targets(
        &pool,
        managers,
        catalog,
        determinism,
        TargetContext {
            battle_id: fight.battle_id.unwrap_or_default(),
            current_round: fight.cur_round.unwrap_or_default(),
            ..Default::default()
        },
        cards,
    )
}

pub(crate) fn resolve_targets(
    pool: &TargetPool,
    managers: &BattleManagers,
    catalog: &SkillEffectCatalog,
    determinism: &RoundDeterminism,
    context: TargetContext,
    cards: &mut [CardInfo],
) -> Result<(), String> {
    for card in cards {
        let source_uid = card
            .uid
            .filter(|uid| *uid != 0)
            .ok_or_else(|| "generated AI card has no owner".to_owned())?;
        let runtime_pool = pool.runtime_view_including(managers, Some(source_uid));
        let skill_id = card
            .skill_id
            .filter(|skill_id| *skill_id > 0)
            .ok_or_else(|| "generated AI card has no skill".to_owned())?;
        if catalog.get(skill_id).is_none() {
            return Err(format!(
                "generated AI skill {skill_id} is missing from the effect catalog"
            ));
        }
        let code = catalog.logic_target(skill_id);
        if code == 0 {
            return Err(format!(
                "generated AI skill {skill_id} has no configured target"
            ));
        }
        let attack = catalog.is_attack(skill_id);
        let candidates = TargetResolver::resolve_primary_candidates(
            &TargetRequest {
                code,
                raw: Vec::new(),
            },
            skill_id,
            source_uid,
            &runtime_pool,
            determinism,
            Some(managers),
            TargetContext {
                runtime_target_uid: card.target_uid.unwrap_or_default(),
                active_skill_id: skill_id,
                active_skill_source_uid: source_uid,
                active_skill_is_attack: attack,
                active_skill_rank: managers.catalog().skill_rank(skill_id),
                active_skill_type: managers.catalog().damage_target_count_kind(code),
                active_skill_effect_tag: catalog.effect_tag(skill_id),
                damage_target_count_kind: managers.catalog().damage_target_count_kind(code),
                ..context
            },
        );
        let target_uid = card
            .target_uid
            .filter(|target_uid| candidates.contains(target_uid))
            .or_else(|| candidates.first().copied())
            .ok_or_else(|| {
                format!(
                    "generated AI skill {skill_id} has no configured target for owner {source_uid}"
                )
            })?;
        card.target_uid = Some(target_uid);
    }
    Ok(())
}

pub(super) fn selectable_cards(
    game_data: Option<&config::GameDB>,
    fight: &Fight,
    ex_point: &ExPointManager,
    eureka: &EurekaManager,
) -> Vec<CardInfo> {
    // Recorded fights with AI link 93201 use the second ordinary skill on even
    // rounds, including after an ultimate or a turn with no ordinary action.
    let even_mane_turn = fight
        .cur_round
        .is_some_and(|round| round > 0 && round % 2 == 0)
        && game_data
            .and_then(|db| crate::engine::fight::configured_battle_with_game_data(db, fight))
            .is_some_and(|battle| battle.ai_link == 93201);
    active_enemy_entities(fight)
        .into_iter()
        .filter_map(|entity| {
            card_for(
                entity,
                select_skill(entity, ex_point, eureka, even_mane_turn),
            )
        })
        .collect()
}

pub(super) fn action_count(candidate_count: usize, extra_actions: i32) -> usize {
    if candidate_count == 0 {
        return 0;
    }
    i32::try_from(candidate_count)
        .unwrap_or(i32::MAX)
        .saturating_add(extra_actions)
        .max(0) as usize
}

fn select_skill(
    entity: &sonettobuf::FightEntityInfo,
    ex_point: &ExPointManager,
    eureka: &EurekaManager,
    even_mane_turn: bool,
) -> Option<i32> {
    let ultimate = entity.ex_skill.filter(|skill_id| *skill_id > 0);
    let uid = entity.uid.unwrap_or_default();
    let boss_power = eureka.get(uid, PowerType::ZongMaoBossEnergy.id());
    if boss_power.max > 0 {
        return if boss_power.is_full() {
            ultimate
        } else if even_mane_turn {
            entity
                .skill_group2
                .first()
                .or(entity.skill_group1.first())
                .copied()
        } else {
            entity
                .skill_group1
                .first()
                .or(entity.skill_group2.first())
                .copied()
        };
    }

    let current_ex_point = ex_point.get(uid);
    let required = ultimate
        .map(crate::engine::skill::effect::catalog::configured_big_skill_point)
        .filter(|cost| *cost > 0)
        .unwrap_or(5)
        .saturating_add(entity.expoint_max_add.unwrap_or_default());
    if let Some(ultimate) = ultimate
        && current_ex_point >= required
    {
        return Some(ultimate);
    }

    entity
        .skill_group1
        .first()
        .or(entity.skill_group2.first())
        .copied()
}
