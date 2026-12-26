//! A link is an ordered pair of actions from different actors. Discover it
//! from legal plays and skill effects, without relying on a team label. The
//! trial checks the complete round, including conditions, triggers and RNG.
use super::advice_presets as preset;
use super::*;
use crate::{
    AdviceStep,
    engine::{
        mechanic::{bloodtithe, impromptu},
        skill::{behavior::classify::BehaviorKind as K, effect::catalog::SkillEffectTag},
    },
};

#[derive(Clone, Copy, Default)]
struct Spell {
    uid: i64,
    target: i64,
    attack: bool,
    ultimate: bool,
    poison: bool,
    convert: bool,
    settle: bool,
    needs_deadly: bool,
    sacrifice: bool,
    blood: bool,
    spend_blood: bool,
    healing: bool,
    burn: bool,
    spend_burn: bool,
    electric: Option<i64>,
    expose: bool,
    spend_electric: bool,
    counter: bool,
    shield: bool,
    extra: bool,
    team_buff: bool,
    charge: Option<i32>,
    device: bool,
    inspire: bool,
    eureka: bool,
    adrenaline: bool,
    assassinate: bool,
}

impl Spell {
    fn read(
        m: &BattleManagers,
        cat: &SkillEffectCatalog,
        uid: i64,
        skill: i32,
        target: i64,
    ) -> Self {
        let tag = cat.effect_tag(skill);
        let mut x = Self {
            uid,
            target,
            attack: cat.is_attack(skill),
            ultimate: cat.is_big_skill(skill),
            poison: preset::applies_poison(m, cat, skill),
            convert: preset::converts_poison(cat, skill),
            settle: preset::settles_poison(cat, skill),
            blood: preset::blood_supply(m, cat, skill),
            spend_blood: preset::spends_blood(cat, skill),
            extra: preset::extra_attack(cat, skill),
            counter: tag == SkillEffectTag::CounterSpell as i32,

            healing: tag == SkillEffectTag::Heal as i32 && cat.logic_target(skill) == 101,
            ..Self::default()
        };
        if let Some(effect) = cat.get(skill) {
            for slot in &effect.slots {
                let b = &slot.behavior;
                match b.spec.kind {
                    K::AddBuff => {
                        let id = b.arg(0).unwrap_or_default();
                        x.burn |= id == 4150001;
                        let target_code = if slot.target.code == 0 {
                            cat.logic_target(skill)
                        } else {
                            slot.target.code
                        };
                        if id == 90071 && matches!(target_code, 101 | 1 | 103) {
                            x.electric = Some(match target_code {
                                101 => 0,
                                103 => uid,
                                _ => target,
                            });
                        }
                        // Check the actual recipient and attribute, not a generic
                        // buff tag: self-only electricity cannot charge an ally.
                        if target_code == 101 || matches!(target_code, 1 | 201 | 202) {
                            for raw in m.catalog().buff_feature_rows(id) {
                                let mut cols = raw.split('#');
                                if cols.next() != Some("100") {
                                    continue;
                                }
                                let attr =
                                    cols.next().and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
                                let amount =
                                    cols.next().and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
                                x.team_buff |= target_code == 101
                                    && matches!(attr, 102 | 201 | 203 | 205 | 213 | 214)
                                    && amount > 0;
                                x.expose |= target_code != 101
                                    && matches!(attr, 202 | 204 | 206)
                                    && amount < 0;
                            }
                        }
                        x.shield |=
                            m.catalog().buff_type_id(id) == 5001 && cat.logic_target(skill) == 101;
                    }
                    K::SupplyTeamShareShield => x.shield = true,
                    K::AddBuffByBuffLayer if b.arg(0) == Some(4150001) => x.spend_burn = true,
                    K::ConsumePoisonSettleDeadlyPoison => x.needs_deadly = true,
                    K::LostLife => x.sacrifice = true,
                    K::ElectricTransform
                    | K::ConsumeBuffUpSkillDamageRate
                    | K::ConsumeBuffChangeTargets
                        if b.arg(0) == Some(90071) =>
                    {
                        x.spend_electric = true
                    }
                    K::AddConduitPower => x.charge = b.arg(0),
                    K::ConduitPowerUp | K::ConduitRateByConsumedPower | K::SetConduitSkillGroup => {
                        x.device = true
                    }
                    K::AddEmitterEnergy => x.inspire = true,
                    K::ConsumePowerAddBuff | K::ConsumePowerAddMultiBuff1 | K::RecoverPower => {
                        x.eureka = true
                    }
                    K::AddAdrenalineExPoint => x.adrenaline = true,
                    K::Assassinate => x.assassinate = true,
                    _ => {}
                }
            }
        }
        x
    }
}

/// Higher values only prioritize which candidate gets CPU time. There is no
/// bonus for a named combination in the final ranking.
fn pair(a: Spell, b: Spell, m: &BattleManagers) -> Option<(i32, &'static str)> {
    if a.uid == b.uid || a.uid == 0 || b.uid == 0 {
        return None;
    }
    let same = a.target == b.target && m.entity.team_type(a.target) == Some(2);
    if same && a.poison && b.convert {
        return Some((98, "poison_convert"));
    }
    if same
        && a.poison
        && b.settle
        && (!b.needs_deadly
            || m.buff.has_buff_act_kind(
                b.target,
                crate::engine::skill::buff_act::registry::BuffActKind::DeadlyPoison,
            ))
    {
        return Some((96, "poison_settle"));
    }
    if same && a.burn && b.spend_burn {
        return Some((94, "burn"));
    }
    if same && a.expose && b.attack {
        return Some((72, "expose"));
    }
    if a.electric.is_some_and(|u| u == 0 || u == b.uid) && b.spend_electric {
        return Some((88, "electric"));
    }
    if (a.blood || a.sacrifice && preset::healthy(m, a.uid))
        && b.spend_blood
        && m.gauge
            .get(bloodtithe::rule::key(1))
            .is_some_and(|g| g.max.is_none_or(|cap| g.current < cap))
    {
        return Some((93, "blood"));
    }
    if a.sacrifice && b.healing && preset::healthy(m, a.uid) {
        return Some((78, "recover"));
    }
    if a.shield && b.counter && preset::incoming(m) > 0 {
        return Some((84, "cover"));
    }
    if a.team_buff && b.extra && !a.healing {
        return Some((86, "extra"));
    }
    if a.team_buff && b.ultimate && b.attack && !a.shield {
        return Some((75, "ritual"));
    }
    if a.adrenaline && b.assassinate {
        return Some((82, "assassinate"));
    }
    if a.eureka && b.inspire && m.gauge.get(impromptu::team_energy_key(1)).is_some() {
        return Some((80, "inspire"));
    }
    if let Some(kind) = a.charge
        && b.device
        && preset::feeds_device(m, b.uid, kind)
    {
        return Some((91, "device"));
    }
    None
}

/// Get a useful two-play prefix. The second slot must be resolved *after* the
/// first card and any adjacent merge. Never revive a consumed card.
pub(crate) fn opening(
    m: &BattleManagers,
    cat: &SkillEffectCatalog,
    ops: &[BeginRoundOper],
    ap: i32,
) -> Option<Vec<BeginRoundOper>> {
    let mut seen = HashSet::new();
    let mut cards = Vec::new();
    for op in ops.iter().take(32) {
        if op.param3.is_some() {
            continue;
        }
        let Some(index) = op.param1.and_then(|n| usize::try_from(n - 1).ok()) else {
            continue;
        };
        let Some(card) = m.card.visible_card(index) else {
            continue;
        };
        let Some((uid, id)) = card_identity(card, None) else {
            continue;
        };
        let Some(to) = op.to_id else { continue };
        let paid = m.card.is_paid_hero_precast_hand(index);
        if !seen.insert((uid, id, to, card.temp_card, paid)) {
            continue;
        }
        let cost = action_point_cost(card, uid, id, m, cat, paid);
        let spell = Spell::read(m, cat, uid, id, to);
        cards.push((spell, index, card, op, cost, paid));
    }
    let mut pairs = vec![];
    for (i, a) in cards.iter().enumerate() {
        for (j, b) in cards.iter().enumerate() {
            if a.4 + b.4 <= ap
                && let Some((score, _)) = pair(a.0, b.0, m)
            {
                pairs.push((Reverse(score), i, j));
            }
        }
    }
    pairs.sort_unstable();
    for (_, i, j) in pairs.into_iter().take(4) {
        let (a, index, _, op, _, _) = cards[i];
        let (b, slot, wanted, _, _, paid) = cards[j];
        let mut hand = m.card.clone();
        if !play_card(
            &mut hand,
            CardPlay {
                origin: CARD_PLAY_ORIGIN,
                hand_index: index,
                target_uid: Some(a.target),
                chosen_skill_id: None,
                choice: None,
                recorded_skill: None,
            },
        ) {
            continue;
        }
        let Some(new_index) = hand
            .hand()
            .iter()
            .chain(hand.team_cards())
            .enumerate()
            .filter(|(ix, c)| *c == wanted && hand.is_paid_hero_precast_hand(*ix) == paid)
            .min_by_key(|(ix, _)| ix.abs_diff(slot))
            .map(|(ix, _)| ix)
        else {
            continue;
        };
        return Some(vec![op.clone(), play_operation(new_index, b.target, None)]);
    }
    None
}

/// Only explain a relationship that is still present in the final, legal
/// sequence. Positions refer to instructions, never to the dynamic hand.
pub(crate) fn explain(
    steps: &[AdviceStep],
    m: &BattleManagers,
    cat: &SkillEffectCatalog,
) -> Option<(usize, usize, &'static str)> {
    let casts: Vec<_> = steps
        .iter()
        .enumerate()
        .filter(|(_, s)| s.move_to.is_none() && s.choice.is_none())
        .map(|(i, s)| (i, Spell::read(m, cat, s.uid, s.skill_id, s.target)))
        .collect();
    let mut best = None;
    for (i, (from, a)) in casts.iter().enumerate() {
        for (to, b) in casts.iter().skip(i + 1) {
            if let Some((score, kind)) = pair(*a, *b, m)
                && best.is_none_or(|(current, _, _, _)| score > current)
            {
                best = Some((score, *from + 1, *to + 1, kind));
            }
        }
    }
    best.map(|(_, i, j, kind)| (i, j, kind))
}
