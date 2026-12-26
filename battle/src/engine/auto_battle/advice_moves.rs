//! Generate useful move sequences without cloning or simulating a whole battle per slot.
use super::*;
use crate::engine::{
    mechanic::card::CardMechanic,
    skill::{buff_act::registry::BuffActKind, target::TargetEntity},
};
use std::collections::HashMap;

pub(super) fn move_cost(managers: &BattleManagers) -> i32 {
    // Mirror player::run_player_card_ops and apply_prefix. This catalyst waives
    // the cost and the move reward, not the independent composition rewards.
    i32::from(
        !managers
            .rouge
            .context()
            .and_then(|r| r.catalyst.as_ref())
            .is_some_and(|c| c.style_id == 4),
    )
}

#[derive(Clone, Copy, Default)]
struct Charge {
    gap: i32,
    moved: i32,
    merged: i32,
}

fn charge(managers: &BattleManagers, uid: i64, cost: i32) -> Option<Charge> {
    let points = &managers.ex_point;
    if managers.entity.team_type(uid) != Some(1)
        || managers.hp.current(uid) <= 0
        || managers
            .buff
            .has_buff_act_kind(uid, BuffActKind::CantGetExskill)
    {
        return None;
    }
    let hero = TargetEntity::from_fight_entity_with_catalog(
        managers.catalog(),
        managers.entity.identity(uid)?,
    )?;
    if hero.ex_skill <= 0 || CardMechanic.boss_ultimate_power(managers, uid).is_some() {
        return None;
    }
    let needed = CardMechanic.required_ultimate_cost(managers, &hero);
    let gap = needed.saturating_sub(points.get(uid));
    if gap <= 0 || needed > points.maximum(uid)? {
        return None;
    }
    let moved = if cost != 0 && points.gains_card_move_ex_point(uid) {
        1_i32
            .saturating_add(
                managers
                    .buff
                    .buff_act_scalar(uid, BuffActKind::ExPointCardMove),
            )
            .max(0)
    } else {
        0
    };
    Some(Charge {
        gap,
        moved,
        merged: i32::from(points.gains_composition_ex_point(uid)),
    })
}

use crate::engine::manager::card::{CardManager, UniversalCardSkill};

/// A small beam over hands, not whole battles. Re-evaluate slots, rank caps,
/// merges and the remaining moxie gap after every move. Real resource and
/// draw effects are always checked by a complete trial before publication.
struct Path {
    cards: CardManager,
    ops: Vec<BeginRoundOper>,
    gains: HashMap<i64, i32>,
    merges: usize,
    priority: (usize, usize, i32, Reverse<usize>),
}

pub(crate) fn move_sequences(managers: &BattleManagers, ap: i32) -> Vec<Vec<BeginRoundOper>> {
    let cost = move_cost(managers);
    let limit = if cost == 0 {
        3
    } else {
        ap.clamp(0, 3) as usize
    };
    search(managers, limit, cost)
}

fn search(managers: &BattleManagers, limit: usize, cost: i32) -> Vec<Vec<BeginRoundOper>> {
    if limit == 0 || managers.card.hand().len() < 2 {
        return vec![];
    }
    let mut owners = HashMap::new();
    for uid in managers.card.hand().iter().filter_map(|c| c.uid) {
        owners
            .entry(uid)
            .or_insert_with(|| charge(managers, uid, cost).unwrap_or_default());
    }
    let mut beam = vec![Path {
        cards: managers.card.clone(),
        ops: vec![],
        gains: HashMap::new(),
        merges: 0,
        priority: (0, 0, 0, Reverse(0)),
    }];
    let mut candidates = vec![];
    for depth in 1..=limit {
        let mut ranked = vec![];
        let mut seen = HashSet::new();
        for path in &beam {
            let hand = path.cards.hand();
            let same = |i: usize, j: usize| {
                hand[i].uid == hand[j].uid && hand[i].skill_id == hand[j].skill_id
            };
            let mut probes = vec![];
            for (from, c) in hand.iter().enumerate() {
                let Some(uid) = c.uid else { continue };
                if c.temp_card.unwrap_or_default()
                    || c.skill_id.unwrap_or_default() <= 0
                    || managers.entity.team_type(uid) != Some(1)
                    || managers.hp.current(uid) <= 0
                {
                    continue;
                }
                for j in 0..hand.len() {
                    if from.abs_diff(j) > 1 && same(from, j) {
                        probes.push((from, if j > from { j - 1 } else { j + 1 }));
                    }
                }
                let remaining = owners[&uid].gap - path.gains.get(&uid).copied().unwrap_or(0);
                if (remaining > 0
                    && remaining
                        <= owners[&uid]
                            .moved
                            .saturating_mul((limit - depth + 1) as i32))
                    || (from > 0 && from + 1 < hand.len() && same(from - 1, from + 1))
                {
                    if from > 0 {
                        probes.push((from, from - 1));
                    }
                    if from + 1 < hand.len() {
                        probes.push((from, from + 1));
                    }
                }
            }
            probes.sort_unstable();
            probes.dedup();
            probes.sort_by_key(|&(from, to)| from.abs_diff(to));
            for (from, to) in probes.into_iter().take(32) {
                let uid = hand[from].uid.unwrap();
                let mut cards = path.cards.clone();
                if !cards.move_card(from, to) {
                    continue;
                }
                let merged = cards.compose_adjacent();
                let mut gains = path.gains.clone();
                let mut award = |id, points| {
                    let Some(o) = owners.get(&id) else { return };
                    let g = gains.entry(id).or_default();
                    *g = g.saturating_add(points).min(o.gap);
                };
                award(uid, owners[&uid].moved);
                for &other in &merged {
                    award(other, owners.get(&other).map_or(0, |o| o.merged));
                }
                let useful = gains.values().sum::<i32>();
                if merged.is_empty() && (cards.hand() == hand || useful <= path.priority.2) {
                    continue;
                }
                let ready = gains
                    .iter()
                    .filter(|(id, g)| **g > 0 && **g >= owners[id].gap)
                    .count();
                let mut resource: Vec<_> = gains.iter().map(|(k, v)| (*k, *v)).collect();
                resource.sort_unstable();
                let layout = cards
                    .hand()
                    .iter()
                    .map(|c| (c.uid, c.skill_id, c.temp_card))
                    .collect::<Vec<_>>();
                if !seen.insert((layout, resource)) {
                    continue;
                }
                let mut ops = path.ops.clone();
                ops.push(BeginRoundOper {
                    oper_type: Some(CardOpType::MoveCard.id()),
                    param1: Some(from as i32 + 1),
                    param2: Some(to as i32 + 1),
                    ..Default::default()
                });
                let merges = path.merges + merged.len();
                let priority = (ready, merges, useful, Reverse(ops.len()));
                // An incomplete setup may be extended but isn't offered alone.
                if !merged.is_empty() || ready > path.priority.0 {
                    let mut shape = cards
                        .hand()
                        .iter()
                        .map(|c| (c.uid, c.skill_id, c.temp_card))
                        .collect::<Vec<_>>();
                    shape.sort_unstable();
                    candidates.push((priority, shape, uid, ops.clone()));
                }
                ranked.push(Path {
                    cards,
                    ops,
                    gains,
                    merges,
                    priority,
                });
            }
        }
        ranked.sort_by_key(|p| Reverse(p.priority));
        ranked.truncate(3);
        if ranked.is_empty() {
            break;
        }
        beam = ranked;
    }
    candidates.sort_by_key(|v| Reverse(v.0));
    let mut seen = HashSet::new();
    let mut lines = vec![];
    for (key, shape, uid, ops) in candidates {
        if seen.insert((shape, uid, key.0, key.2)) {
            lines.push(ops)
        }
    }
    if let Some(i) = lines.iter().position(|line| line.len() == 1)
        && i > 1
    {
        lines.swap(1, i)
    }
    lines.truncate(3);
    lines
}

#[cfg(test)]
fn move_openings(managers: &BattleManagers, ap: i32) -> Vec<BeginRoundOper> {
    let cost = move_cost(managers);
    search(managers, usize::from(cost <= ap), cost)
        .into_iter()
        .flatten()
        .collect()
}

/// A newly generated universal card may still be in hand after the live
/// tuning refresh. Only use it if the engine accepts the precise upgrade.
pub(crate) fn universal_opening(m: &BattleManagers) -> Option<BeginRoundOper> {
    let hand = m.card.hand();
    let index = hand
        .iter()
        .position(|c| c.skill_id == Some(UniversalCardSkill::RankOne.id()))?;
    let mut targets = hand
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let uid = c.uid?;
            if c.temp_card == Some(true) || m.hp.current(uid) <= 0 {
                return None;
            }
            let gap = charge(m, uid, move_cost(m)).unwrap_or_default().gap;
            Some((
                (
                    gap == 1,
                    m.catalog().skill_rank(c.skill_id?) == 1,
                    Reverse(i),
                ),
                i,
            ))
        })
        .collect::<Vec<_>>();
    targets.sort_by_key(|(key, _)| Reverse(*key));
    targets.into_iter().find_map(|(_, i)| {
        use_universal(&mut m.card.clone(), index, i).then_some(BeginRoundOper {
            oper_type: Some(CardOpType::MoveUniversal.id()),
            param1: Some(index as i32 + 1),
            param2: Some(i as i32 + 1),
            ..Default::default()
        })
    })
}
pub(super) fn use_universal(cards: &mut CardManager, index: usize, target: usize) -> bool {
    if cards
        .execute_command(CardCommand::UseUniversal(CardUseUniversal {
            origin: CARD_PLAY_ORIGIN,
            universal_index: index,
            target_index: target,
        }))
        .is_err()
    {
        return false;
    }
    cards.compose_adjacent();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonettobuf::{CardExtraInfo, FightEntityInfo, FightTeam};

    fn board(points: i32, skills: &[i32]) -> BattleManagers {
        crate::test_support::init_config();
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(10),
                    team_type: Some(1),
                    position: Some(1),
                    current_hp: Some(1000),
                    model_id: Some(3023),
                    ex_point: Some(points),
                    ex_point_max: Some(5),
                    ex_skill: Some(30230131),
                    skill_group1: vec![30230111, 30230112, 30230113],
                    skill_group2: vec![30230121, 30230122, 30230123],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut m = BattleManagers::seeded(&fight);
        m.card.resync_hand(
            skills
                .iter()
                .map(|&skill| CardInfo {
                    uid: Some(10),
                    skill_id: Some(skill),
                    ..Default::default()
                })
                .collect(),
        );
        m
    }

    #[test]
    fn moves_merge_and_decode_the_resulting_rank_at_the_new_slot() {
        let m = board(3, &[30230111, 30230121, 30230111]);
        assert!(move_openings(&m, 0).is_empty());
        let mut ops = move_openings(&m, 2);
        assert_eq!(ops.len(), 1);
        assert_eq!((ops[0].param1, ops[0].param2), (Some(1), Some(2)));
        ops.push(play_operation(1, -1, None));
        let mut catalog = SkillEffectCatalog::default();
        m.catalog().extend_skill_roots(&mut catalog, [30230112], []);
        let steps = advice_steps(&m, &catalog, 2, &mut ops, 0).unwrap();
        assert_eq!(steps[0].move_to, Some(2));
        assert_eq!((steps[1].index, steps[1].skill_id), (2, 30230112));
        assert_eq!(steps.iter().map(|s| s.cost).sum::<i32>(), 2);
        assert!(advice_steps(&m, &catalog, 1, &mut ops, 0).is_none());
        assert_eq!(m.card.hand().len(), 3);
        assert_eq!(m.ex_point.get(10), 3);
    }

    #[test]
    fn move_without_merge_needs_a_resource_breakpoint_and_permission() {
        let hand = [30230111, 30230121];
        assert!(move_openings(&board(3, &hand), 1).is_empty());
        let mut m = board(4, &hand);
        assert_eq!(move_openings(&m, 1).len(), 1);
        for card in m.card.hand_mut() {
            card.extra_infos.push(CardExtraInfo {
                key: Some(4),
                ..Default::default()
            });
        }
        assert!(move_openings(&m, 1).is_empty());
    }

    #[test]
    fn free_movement_only_earns_merge_rewards() {
        let mut m = board(4, &[30230111, 30230121, 30230111]);
        crate::rouge::configure(
            &mut m,
            crate::rouge::RougeContext {
                catalyst: Some(crate::rouge::Catalyst {
                    style_id: 4,
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        let mut ops = move_openings(&m, 0);
        let steps = advice_steps(&m, &SkillEffectCatalog::default(), 0, &mut ops, 0).unwrap();
        assert_eq!(steps[0].cost, 0);
        let mut trimmed = m.card.hand().to_vec();
        trimmed.pop();
        m.card.resync_hand(trimmed);
        assert!(move_openings(&m, 0).is_empty());
    }
}
