//! Battle-tag playbooks. These only bias separate recommendation branches.
//! They never change auto mode, legal targets, costs or the effect engine.
use super::*;
use crate::engine::{
    mechanic::{bloodtithe, card::CardMechanic, impromptu, lingering_glow},
    skill::behavior::classify::BehaviorKind,
};

use crate::engine::skill::effect::catalog::SkillEffectTag;
pub(crate) const BURN: i32 = 105;
pub(crate) const SACRIFICE: i32 = 106;
pub(crate) const POISON: i32 = 107;
pub(crate) const EXTRA: i32 = 110;
pub(crate) const BLOOD: i32 = 111;
pub(crate) const INSPIRE: i32 = 113;
pub(crate) const POSITION: i32 = 115;
pub(crate) const COUNTER: i32 = 118;
pub(crate) const FOLLOW: i32 = 119;
pub(crate) const ASSASSIN: i32 = 124;
pub(crate) const BULLET: i32 = 125;
pub(crate) const DEVICE: i32 = 131;
pub(super) const POISON_TYPE: i32 = 6003;

pub(crate) const RITUAL: i32 = 108;
pub(crate) const RANK: i32 = 109;
pub(crate) const ELECTRIC: i32 = 112;
pub(crate) const GLOW: i32 = 114;
pub(crate) const INSIGHT: i32 = 132;
const ELECTRICITY: i32 = 90071;
// Search variants are distinct from the actual character tags.
pub(crate) const POISON_CORE: i32 = 10701;
pub(crate) const INSPIRE_HITS: i32 = 11301;
pub(crate) const INSPIRE_RATE: i32 = 11302;
pub(crate) const DEVICE_EXACT: i32 = 13101;
pub(crate) const ELECTRIC_FIELD: i32 = 11201;
pub(crate) const RITUAL_BURST: i32 = 10801;
pub(crate) const RITUAL_SAVE: i32 = 10802;
pub(crate) const COUNTER_COVER: i32 = 11801;
pub(crate) const COUNTER_ATTACK: i32 = 11802;
pub(crate) const COUNTER_RITUAL: i32 = 11803;
pub(crate) const LIANG_RED: i32 = 31101;
pub(crate) const LIANG_GREEN: i32 = 31102;
pub(crate) const LIANG_BALANCE: i32 = 31103;

fn tagged(tags: &[i32], tag: i32) -> bool {
    tags.contains(&tag) || (tag == RANK && tags.contains(&130))
}

fn has_key_card(m: &BattleManagers, uid: i64, tag: i32) -> bool {
    m.card.hand().iter().chain(m.card.team_cards()).any(|card| {
        card.uid == Some(uid)
            && m.card.can_use_card(card)
            && card.skill_id.is_some_and(|id| match tag {
                RITUAL => m.catalog().skill_is_big(id),
                COUNTER => m.catalog().skill_effect_tag(id) == SkillEffectTag::CounterSpell as i32,
                _ => false,
            })
    })
}

pub(crate) fn track_role(m: &BattleManagers, pool: &TargetPool, tag: i32) -> bool {
    let mut holders = pool
        .attacker_main
        .iter()
        .filter(|hero| m.hp.current(hero.uid) > 0 && tagged(&hero.battle_tags, tag));
    holders
        .next()
        .is_some_and(|first| holders.next().is_some() || has_key_card(m, first.uid, tag))
}

/// (tag, living holders, resource amount). The target pool already resolves
/// active destiny facet overrides. One incidental support never defines a team.
pub(crate) fn profiles(m: &BattleManagers, pool: &TargetPool) -> Vec<(i32, usize, i32)> {
    let mut out = vec![];
    for tag in [
        INSIGHT, GLOW, DEVICE, BLOOD, POISON, INSPIRE, ELECTRIC, COUNTER, FOLLOW, ASSASSIN, RITUAL,
        RANK, EXTRA, SACRIFICE, BURN, POSITION, BULLET,
    ] {
        let heroes: Vec<_> = pool
            .attacker_main
            .iter()
            .filter(|actor| {
                m.hp.current(actor.uid) > 0
                    && (tagged(&actor.battle_tags, tag)
                        || (tag == INSIGHT
                            && m.entity
                                .identity(actor.uid)
                                .and_then(|e| e.qte_skill_group)
                                .unwrap_or_default()
                                > 0))
            })
            .collect();
        if heroes.is_empty() {
            continue;
        }
        let active = match tag {
            RITUAL | COUNTER => heroes.len() == 1 && has_key_card(m, heroes[0].uid, tag),
            INSIGHT => m.qte.info(1).is_some(),
            BLOOD => m.gauge.get(bloodtithe::rule::key(1)).is_some(),
            INSPIRE => m.gauge.get(impromptu::team_energy_key(1)).is_some(),
            DEVICE => heroes
                .iter()
                .any(|h| m.conduit.selected_group(h.uid).is_some()),
            _ => false,
        };
        if heroes.len() < 2 && !active {
            continue;
        }
        let value = match tag {
            BLOOD => m
                .gauge
                .get(bloodtithe::rule::key(1))
                .map_or(0, |v| v.current),
            INSPIRE => m
                .card
                .hand()
                .iter()
                .chain(m.card.team_cards())
                .map(|c| c.energy.unwrap_or_default().max(0))
                .fold(0, i32::saturating_add),
            POISON | BURN => {
                let id = if tag == POISON {
                    POISON_TYPE
                } else {
                    m.catalog().burn_buff_type_id().unwrap_or(4150001)
                };
                pool.defender_main
                    .iter()
                    .filter(|a| m.hp.current(a.uid) > 0)
                    .map(|a| m.buff.buff_type_amount(a.uid, id))
                    .fold(0, i32::saturating_add)
            }
            COUNTER => incoming(m).min(99) as i32,
            DEVICE => m
                .conduit
                .devices()
                .filter(|d| m.entity.team_type(d.uid) == Some(1) && m.hp.current(d.uid) > 0)
                .filter(|d| {
                    d.skill_groups
                        .get(d.selected_group.saturating_sub(1) as usize)
                        .is_some_and(|skills| {
                            skills
                                .iter()
                                .any(|s| m.conduit.can_begin_skill(d.uid, s.skill_id, 0))
                        })
                })
                .count() as i32,
            SACRIFICE => heroes
                .iter()
                .map(|h| i64::from(m.hp.current(h.uid)) * 100 / i64::from(m.hp.max(h.uid).max(1)))
                .min()
                .unwrap_or(0)
                .clamp(0, 100) as i32,
            FOLLOW | EXTRA | POSITION | ASSASSIN | BULLET => m
                .card
                .hand()
                .iter()
                .filter(|c| {
                    c.uid.is_some_and(|id| heroes.iter().any(|h| h.uid == id))
                        && m.card.can_use_card(c)
                })
                .count() as i32,
            INSIGHT => m.qte.info(1).map_or(0, |q| q.r#type.len() as i32),
            GLOW => m.gauge.get(lingering_glow::key(1)).map_or(0, |g| g.current),
            ELECTRIC => pool
                .attacker_main
                .iter()
                .filter(|a| m.hp.current(a.uid) > 0)
                .map(|a| m.buff.buff_id_amount(a.uid, ELECTRICITY))
                .fold(0, i32::saturating_add),
            RITUAL => heroes
                .iter()
                .filter(|a| a.ex_skill > 0 && CardMechanic.ultimate_ready(m, a))
                .count() as i32,
            RANK => m
                .card
                .hand()
                .iter()
                .filter(|c| !c.temp_card.unwrap_or_default() && m.catalog().card_skill_rank(c) >= 2)
                .count() as i32,
            _ => 0,
        };
        out.push((tag, heroes.len(), value));
    }
    out.sort_by_key(|t| Reverse(t.1));
    out
}

pub(crate) fn reserve(m: &BattleManagers, profiles: &[(i32, usize, i32)]) -> i64 {
    profiles
        .iter()
        .take(2)
        .map(|&(tag, _, v)| match tag {
            BLOOD => v.clamp(0, 40) * 4,
            POISON => v.clamp(0, 12) * 12,
            INSPIRE => v.clamp(0, 24) * 6,
            BURN => v.clamp(0, 30) * 3,
            DEVICE => v.clamp(0, 4) * 36,
            SACRIFICE => v.clamp(0, 100),
            INSIGHT if m.qte.can_enter(1) => 600,
            INSIGHT => v.clamp(0, 15) * 42,
            ELECTRIC => v.clamp(0, 60) * 2 + m.field.get(1).map_or(0, |f| f.level.clamp(0, 6) * 34),
            GLOW => v.clamp(0, 600) / 5,
            RITUAL => v.clamp(0, 4) * 45,
            RANK => v.clamp(0, 6) * 25,
            _ => 0,
        })
        .map(i64::from)
        .sum()
}

pub(super) fn priority(
    tag: i32,
    c: &Candidate,
    cards: &CardManager,
    m: &BattleManagers,
    pool: &TargetPool,
    catalog: &SkillEffectCatalog,
    ap: i32,
) -> i32 {
    if tag == 0 {
        return 0;
    }
    if c.support == Support::Urgent {
        return 100;
    }
    let Some(hero) = pool.entity(c.source_uid) else {
        return 0;
    };
    let own = tagged(&hero.battle_tags, tag);
    let skill = catalog.get(c.skill_id);
    let has = |kind| skill.is_some_and(|e| e.slots.iter().any(|s| s.behavior.spec.kind == kind));
    let grants = |id| {
        skill.is_some_and(|e| {
            e.slots.iter().any(|s| {
                s.behavior.spec.kind == BehaviorKind::AddBuff && s.behavior.arg(0) == Some(id)
            })
        })
    };
    let charge = hero.ex_skill > 0
        && CardMechanic.required_ultimate_cost(m, hero) - m.ex_point.get(hero.uid) == 1;
    use BehaviorKind as K;
    let effect = catalog.effect_tag(c.skill_id);
    let setup = effect == SkillEffectTag::Buff as i32 || effect == SkillEffectTag::Channel as i32;
    let enough_hp = healthy(m, c.source_uid);
    let available = cards
        .visible_card(c.card_index)
        .and_then(|a| a.energy)
        .unwrap_or_default();
    match tag {
        LIANG_RED | LIANG_GREEN | LIANG_BALANCE => {
            use crate::engine::skill::buff_act::red_or_blue_count::{
                card_area_color, card_area_width,
            };
            if cards
                .visible_card(c.card_index)
                .is_some_and(|card| CardMechanic.is_device_card(m, card))
            {
                return 0;
            }
            let color = card_area_color(cards.hand().len(), c.card_index, card_area_width(m, 1));
            match (tag, color) {
                (LIANG_RED, 2) | (LIANG_GREEN, 1) | (LIANG_BALANCE, 3) => 14,
                (_, 3) => 9,
                (LIANG_BALANCE, 1 | 2) => 7,
                (_, 1 | 2) => 3,
                _ => 0,
            }
        }
        INSPIRE_HITS | INSPIRE_RATE => {
            let mut extra = false;
            let mut rate = has(K::AddEmitterEnergy);
            if let Some(effect) = skill {
                for slot in &effect.slots {
                    let b = &slot.behavior;
                    let arg = match b.spec.kind {
                        K::AddBuff => 0,
                        K::ConsumePowerAddBuff => 1,
                        K::ConsumePowerAddMultiBuff1 => 6,
                        _ => continue,
                    };
                    if let Some(buff) = b.arg(arg) {
                        for row in m.catalog().buff_feature_rows(buff) {
                            extra |= row.starts_with("878#");
                            rate |= row.starts_with("880#") || row.starts_with("1080#");
                        }
                    }
                }
            }
            let first = if tag == INSPIRE_HITS { extra } else { rate };
            if first {
                50 + available.min(20)
            } else if extra || rate {
                10 + available.min(20)
            } else {
                available.min(20)
            }
        }
        DEVICE_EXACT => {
            let Some((kind, points)) = conduit_power_gain(c.skill_id, catalog) else {
                return if c.ultimate { 4 } else { 0 };
            };
            m.conduit
                .devices()
                .filter(|d| m.entity.team_type(d.uid) == Some(1) && m.hp.current(d.uid) > 0)
                .filter_map(|d| {
                    d.skill_groups
                        .get(d.selected_group.saturating_sub(1) as usize)
                })
                .flatten()
                .filter(|s| {
                    !s.is_stopped
                        && s.cost_value > 0
                        && s.cost_type != 999
                        && (kind == 0 || s.cost_type == kind)
                })
                .map(|s| {
                    let available = m.conduit.power(1, s.cost_type)
                        + if s.cost_type != 0 {
                            m.conduit.power(1, 0)
                        } else {
                            0
                        };
                    let total = available.saturating_add(points);
                    let casts = total / s.cost_value;
                    if casts == 0 {
                        1
                    } else {
                        10 + casts.min(10) + if total % s.cost_value == 0 { 20 } else { 0 }
                    }
                })
                .max()
                .unwrap_or(0)
        }
        ELECTRIC_FIELD if has(K::AddMagicCircle) && m.field.get(1).is_none() => 15,
        ELECTRIC_FIELD
            if has(K::ElectricTransform)
                && m.buff.buff_id_amount(c.source_uid, ELECTRICITY) > 0 =>
        {
            14
        }
        ELECTRIC_FIELD if grants(ELECTRICITY) => 10,
        ELECTRIC_FIELD if has(K::ElectricTransform) => 6,
        BLOOD | SACRIFICE if !enough_hp && has(K::LostLife) => -4,
        BLOOD if blood_supply(m, catalog, c.skill_id) && !blood_full(m) => 9,
        BLOOD if spends_blood(catalog, c.skill_id) && blood_value(m) > 0 => 8,
        BLOOD | SACRIFICE if enough_hp && has(K::LostLife) => 6,
        BLOOD | SACRIFICE if own && (c.ultimate || effect == SkillEffectTag::Heal as i32) => 5,
        POISON_CORE if hero.model_id == 3127 && incoming(m) > 0 && setup && c.first_for_owner => 12,
        POISON_CORE if hero.model_id == 3098 && !c.ultimate && !catalog.is_attack(c.skill_id) => 11,
        POISON_CORE if hero.model_id == 3142 && applies_poison(m, catalog, c.skill_id) => 10,
        POISON_CORE if hero.model_id == 3098 && applies_poison(m, catalog, c.skill_id) => 9,
        POISON_CORE if converts_poison(catalog, c.skill_id) => 8,
        POISON_CORE if settles_poison(catalog, c.skill_id) => 7,
        POISON if applies_poison(m, catalog, c.skill_id) => 8,
        POISON
            if settles_poison(catalog, c.skill_id)
                && m.buff.buff_type_amount(c.target_uid, POISON_TYPE) > 0 =>
        {
            9
        }
        POISON if converts_poison(catalog, c.skill_id) => 6,
        POISON if own && catalog.is_attack(c.skill_id) => 4,
        // Inspiration is attached to individual cards and expires at settlement.
        INSPIRE if available > 0 => 10 + available.min(20),
        INSPIRE if has(K::AddEmitterEnergy) => 9,
        INSPIRE if has(K::ConsumePowerAddBuff) || has(K::ConsumePowerAddMultiBuff1) => 7,
        INSPIRE if own && (setup || has(K::ChangePower)) => 5,
        FOLLOW | EXTRA if own && setup && c.first_for_owner => 8,
        FOLLOW | EXTRA if extra_attack(catalog, c.skill_id) => 7,
        FOLLOW | EXTRA if own && c.ultimate => 5,
        COUNTER | COUNTER_COVER | COUNTER_ATTACK | COUNTER_RITUAL => {
            let attack = catalog.is_attack(c.skill_id);
            let reactive = effect == SkillEffectTag::CounterSpell as i32;
            let attacks = incoming(m);
            let shield = has(K::SupplyTeamShareShield)
                || skill.is_some_and(|e| {
                    e.slots.iter().any(|s| {
                        s.behavior.spec.kind == K::AddBuff
                            && s.behavior
                                .arg(0)
                                .is_some_and(|id| m.catalog().buff_type_id(id) == 5001)
                    })
                });
            if tag == COUNTER_ATTACK || attacks == 0 {
                return match () {
                    _ if attack && c.ultimate => 14,
                    _ if attack => 9,
                    _ if charge && !reactive => 6,
                    _ if reactive || shield => -4,
                    _ => 1,
                };
            }
            let party = catalog.logic_target(c.skill_id) == 101;
            let threatened = party
                || m.card.ai_queue().iter().any(|a| {
                    a.skill_id.is_some_and(|id| {
                        m.catalog().skill_is_attack(id)
                            && (a.target_uid == Some(c.source_uid)
                                || a.target_uid.unwrap_or(0) == 0
                                || m.catalog().skill_target_type(id) == Some(2))
                    })
                });
            match () {
                _ if tag == COUNTER_RITUAL && c.ultimate && !attack => 22,
                _ if reactive && c.first_for_owner && (threatened || c.ultimate) => 20,
                _ if tag == COUNTER_RITUAL && c.ultimate => 18,
                _ if tag == COUNTER_COVER && shield && c.first_for_owner => 16,
                _ if reactive && c.first_for_owner => 13,
                _ if c.ultimate => 11,
                _ if attack => 8,
                _ if shield && c.first_for_owner => 6,
                _ if reactive => -2,
                _ => 0,
            }
        }
        DEVICE
            if c.preferred_energy
                && c.energy_amount > 0
                && conduit_power_gain(c.skill_id, catalog).is_some_and(|(id, _)| {
                    m.conduit.devices().any(|d| feeds_device(m, d.uid, id))
                }) =>
        {
            10
        }
        DEVICE if c.energy_amount > 0 => 8,
        DEVICE if own && c.ultimate => 7,
        DEVICE if has(K::AddConduitExPoint) && charge => 6,
        BURN if grants(4150001) => 8,
        BURN if own && (c.ultimate || has(K::AddBuffByBuffLayer)) => 6,
        POSITION if has(K::MoveFront) || has(K::MoveBack) || has(K::MoveChangePosition) => 7,
        ASSASSIN if has(K::AddAdrenalineExPoint) => 8,
        ASSASSIN if has(K::Assassinate) => 7,
        BULLET if own && (setup || has(K::DistributeBuff)) => 8,
        BULLET if has(K::AddBuffByTeamBulletConsume) || has(K::BulletCritRateAlter) => 7,
        // Get the missing observation points; an already-awarded free skill
        // is selected separately through plan_qte_auto at the QTE boundary.
        INSIGHT if has(BehaviorKind::CreateQteEnergy) => 9,
        INSIGHT if own && (has(BehaviorKind::ChangePower) || c.ultimate) => 7,
        INSIGHT if own && c.first_for_owner => 4,
        // Supply electricity before converters and charge-consuming attacks.
        ELECTRIC if grants(ELECTRICITY) => 9,
        ELECTRIC if own && has(BehaviorKind::AddMagicCircle) && m.field.get(1).is_none() => 8,
        ELECTRIC if has(BehaviorKind::ElectricTransform) => 6,
        ELECTRIC if own && m.buff.buff_id_amount(c.source_uid, ELECTRICITY) >= 10 => 5,
        ELECTRIC if own && c.ultimate => 4,
        // Build multiple rituals, preferring their support effects first.
        RITUAL | RITUAL_SAVE | RITUAL_BURST => {
            let utility = !catalog.is_attack(c.skill_id);
            let ritualist = tagged(&hero.battle_tags, RITUAL);
            let gain = has(K::AddExPoint);
            let missing = CardMechanic.required_ultimate_cost(m, hero) - m.ex_point.get(hero.uid);
            match () {
                _ if c.ultimate && (c.free || c.temporary) => 30,
                _ if c.ultimate && utility && ap > 1 => 24,
                _ if tag == RITUAL_BURST
                    && ap > 1
                    && cards.hand().iter().any(|card| {
                        card.skill_id
                            .is_some_and(|id| catalog.is_big_skill(id) && catalog.is_attack(id))
                            && cards.can_use_card(card)
                    })
                    && c.first_for_owner
                    && !c.ultimate
                    && ((utility && effect == SkillEffectTag::Debuff as i32)
                        || grants(30620111)
                        || (setup && catalog.logic_target(c.skill_id) == 101)) =>
                {
                    21
                }
                _ if c.ultimate && !utility => 19,
                _ if c.ultimate => 17,
                _ if gain && missing > 0 && c.first_for_owner => 14,
                _ if charge && c.first_for_owner => 13,
                _ if ritualist && c.first_for_owner && missing > 0 => 10,
                _ if grants(30620111) => 8,
                _ if !utility => 5,
                _ => 0,
            }
        }
        // Keep the recording ritual and prioritize generation of the shared pool.
        GLOW if has(BehaviorKind::BufferflyRecordSkill) => 10,
        GLOW if own && c.ultimate => 8,
        GLOW if grants(4150001) || has(BehaviorKind::AddHeatScaleFromBuff) => 6,
        RANK if own && c.rank > 1 => c.rank + 4,
        _ => 0,
    }
}

pub(super) fn healthy(m: &BattleManagers, uid: i64) -> bool {
    i64::from(m.hp.current(uid)) * 100 > i64::from(m.hp.max(uid).max(1)) * 60
}

pub(crate) fn incoming(m: &BattleManagers) -> usize {
    m.card
        .ai_queue()
        .iter()
        .filter(|a| {
            a.skill_id.is_some_and(|id| m.catalog().skill_is_attack(id))
                && a.uid.is_none_or(|uid| m.hp.current(uid) > 0)
        })
        .count()
}

fn blood_value(m: &BattleManagers) -> i32 {
    m.gauge
        .get(bloodtithe::rule::key(1))
        .map_or(0, |g| g.current)
}
fn blood_full(m: &BattleManagers) -> bool {
    m.gauge
        .get(bloodtithe::rule::key(1))
        .is_none_or(|g| g.max.is_some_and(|max| g.current >= max))
}
pub(super) fn blood_supply(m: &BattleManagers, catalog: &SkillEffectCatalog, id: i32) -> bool {
    !blood_full(m)
        && catalog.get(id).is_some_and(|e| {
            e.slots.iter().any(|s| {
                s.behavior.spec.kind == BehaviorKind::BloodPoolValueChange
                    && s.behavior.arg(0).is_some_and(|v| v > 0)
            })
        })
}
pub(super) fn spends_blood(catalog: &SkillEffectCatalog, id: i32) -> bool {
    use BehaviorKind::*;
    catalog.get(id).is_some_and(|e| {
        e.slots.iter().any(|s| {
            matches!(
                s.behavior.spec.kind,
                ConsumeBloodAddBuff
                    | ConsumeBloodAddBuff2
                    | ConsumeBloodPoolChangeBuff
                    | ConsumeBloodPoolDirectUseSkill
            ) || (s.behavior.spec.kind == BloodPoolValueChange
                && s.behavior.arg(0).is_some_and(|v| v < 0))
        })
    })
}
pub(super) fn applies_poison(m: &BattleManagers, catalog: &SkillEffectCatalog, id: i32) -> bool {
    catalog.get(id).is_some_and(|e| {
        e.slots.iter().any(|s| {
            let idx = match s.behavior.spec.kind {
                BehaviorKind::AddBuff => 0,
                BehaviorKind::CatapultBuff => 3,
                _ => return false,
            };
            s.behavior
                .arg(idx)
                .is_some_and(|v| m.catalog().buff_type_id(v) == POISON_TYPE)
        })
    })
}
pub(super) fn converts_poison(catalog: &SkillEffectCatalog, id: i32) -> bool {
    use BehaviorKind::*;
    catalog.get(id).is_some_and(|e| {
        e.slots.iter().any(|s| {
            matches!(
                s.behavior.spec.kind,
                PoisonConvertToTargetBuff | PoisonConvertToPowerfulPoisonBuff
            )
        })
    })
}
pub(super) fn settles_poison(catalog: &SkillEffectCatalog, id: i32) -> bool {
    use BehaviorKind::*;
    catalog.get(id).is_some_and(|e| {
        e.slots.iter().any(|s| {
            s.behavior.spec.kind == ConsumePoisonSettleDeadlyPoison
                || (s.behavior.spec.kind == Detonate2 && s.behavior.arg(1) == Some(1))
        })
    })
}
pub(super) fn extra_attack(catalog: &SkillEffectCatalog, id: i32) -> bool {
    use BehaviorKind::*;
    catalog.get(id).is_some_and(|e| {
        e.slots.iter().any(|s| {
            matches!(
                s.behavior.spec.kind,
                DirectUseSkill
                    | DirectUseSkill2
                    | RemoveBuffUseSkill
                    | ConsumeBuffUseSkill
                    | ConsumePowerUseSkill
                    | ConsumePowerDirectUseSkill
            )
        })
    })
}

pub(super) fn feeds_device(m: &BattleManagers, uid: i64, kind: i32) -> bool {
    m.conduit
        .devices()
        .find(|d| d.uid == uid && m.hp.current(uid) > 0 && m.entity.team_type(uid) == Some(1))
        .and_then(|d| {
            d.skill_groups
                .get(d.selected_group.saturating_sub(1) as usize)
        })
        .is_some_and(|group| {
            group.iter().any(|s| {
                !s.is_stopped
                    && s.cost_type != 999
                    && s.cost_value > 0
                    && (kind == 0 || kind == s.cost_type)
                    && !m.conduit.can_begin_skill(uid, s.skill_id, 0)
            })
        })
}
