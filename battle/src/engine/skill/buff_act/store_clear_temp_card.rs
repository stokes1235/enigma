use crate::engine::{
    event::kind::EventKind,
    manager::{
        BattleManagers,
        buff::{BuffCommand, BuffSetState},
        card::{CardAddPrecast, CardCommand, EnchantedType},
        ex_point::{ExPointChange, ExPointCommand},
    },
    skill::{
        rule::output::{BattleCommand, RuleOp},
        subscriber::{self, BuffActSubscriber},
        target::TargetPool,
    },
};
use sonettobuf::{BuffActInfo, CardEnchant, CardInfo, effect_type_enum::EffectType};

use super::registry::BuffActKind;

pub fn supports(args: &[i32]) -> bool {
    matches!(args, [capacity, delay, enchant, duration, limit, moxie]
        if *capacity > 0 && *delay > 0 && *enchant == EnchantedType::Preserved.id()
            && *duration > 0 && *limit > 0 && *moxie > 0)
}

#[derive(Clone, Copy)]
struct SavedCard {
    owner: i64,
    skill_id: i32,
    remaining: i32,
}

// Keep each card's timer on the carrier. The actor UID spans two i32s in
// BuffActInfo, so a reconnect does not truncate a player-generated UID.
fn stored(managers: &BattleManagers, sub: &BuffActSubscriber) -> Vec<SavedCard> {
    managers
        .buff
        .snapshot(sub.owner_uid, sub.buff_uid)
        .and_then(|info| {
            info.act_info
                .into_iter()
                .find(|act| act.act_id == Some(sub.key.definition.opcode))
        })
        .map(|act| {
            act.param
                .chunks_exact(4)
                .map(|values| SavedCard {
                    owner: i64::from(values[0] as u32) | (i64::from(values[1]) << 32),
                    skill_id: values[2],
                    remaining: values[3],
                })
                .collect()
        })
        .unwrap_or_default()
}

fn save(managers: &BattleManagers, sub: &BuffActSubscriber, cards: &[SavedCard]) -> Option<RuleOp> {
    let mut info = managers
        .buff
        .snapshot(sub.owner_uid, sub.buff_uid)?
        .act_info;
    let act_id = Some(sub.key.definition.opcode);
    info.retain(|act| act.act_id != act_id);
    if !cards.is_empty() {
        info.push(BuffActInfo {
            act_id,
            param: cards
                .iter()
                .flat_map(|card| {
                    [
                        card.owner as i32,
                        (card.owner >> 32) as i32,
                        card.skill_id,
                        card.remaining,
                    ]
                })
                .collect(),
            ..Default::default()
        });
    }
    Some(RuleOp::Command(BattleCommand::Buff(
        BuffCommand::SetInternalState(BuffSetState {
            origin: super::command_origin(sub)?,
            target_uid: sub.owner_uid,
            buff_uid: sub.buff_uid,
            ex_info: None,
            params: None,
            act_info: Some(info),
        }),
    )))
}

fn carriers(managers: &BattleManagers, owners: &[i64]) -> Vec<BuffActSubscriber> {
    subscriber::active_buffs_for_owners(managers, EventKind::RoundStartCard, owners)
        .into_iter()
        .filter(|sub| {
            sub.owner_alive
                && sub.team_type == 1
                && super::subscriber_is_kind(sub, BuffActKind::StoreClearTempCard)
        })
        .collect()
}

pub fn capture(managers: &BattleManagers, pool: &TargetPool) -> Vec<RuleOp> {
    let candidates = managers
        .card
        .expiring_precasts()
        .filter_map(|card| {
            let uid = card.uid?;
            let skill = card.skill_id?;
            (skill > 0
                && pool.team_type(uid) == Some(1)
                && !crate::engine::mechanic::card::CardMechanic.is_device_card(managers, card))
            .then_some((uid, skill))
        })
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        return Vec::new();
    }
    let owners = pool
        .attacker_main
        .iter()
        .map(|actor| actor.uid)
        .collect::<Vec<_>>();
    let mut ops = Vec::new();
    for sub in carriers(managers, &owners) {
        let &[capacity, delay, _, _, limit, moxie] = sub.args.as_slice() else {
            continue;
        };
        let mut cards = stored(managers, &sub);
        let mut added = 0;
        for &(owner, skill_id) in &candidates {
            if cards.len() >= capacity as usize
                || !managers.can_fire_buff_act(
                    sub.owner_uid,
                    sub.buff_uid,
                    sub.key.definition,
                    limit - added,
                )
            {
                break;
            }
            cards.push(SavedCard {
                owner,
                skill_id,
                remaining: delay,
            });
            added += 1;
            ops.push(RuleOp::MarkBuffActFired {
                owner_uid: sub.owner_uid,
                buff_uid: sub.buff_uid,
                key: sub.key.definition,
            });
        }
        if added > 0
            && let Some(state) = save(managers, &sub, &cards)
        {
            ops.push(state);
            ops.push(RuleOp::Command(BattleCommand::ExPoint(
                ExPointCommand::Change(ExPointChange {
                    origin: super::command_origin(&sub).expect("registered storage feature"),
                    source_uid: sub.owner_uid,
                    target_uid: sub.owner_uid,
                    delta: added.saturating_mul(moxie),
                    config_effect: 0,
                    effect_type: EffectType::Expointchange as i32,
                }),
            )));
        }
    }
    ops
}

pub fn advance(
    managers: &BattleManagers,
    pool: &TargetPool,
    sub: &BuffActSubscriber,
    immediate: bool,
) -> Option<Vec<RuleOp>> {
    let &[_, _, enchant_id, duration, _, _] = sub.args.as_slice() else {
        return None;
    };
    let mut cards = stored(managers, sub);
    if !sub.owner_alive || sub.team_type != 1 || cards.is_empty() {
        return Some(Vec::new());
    }
    let origin = super::command_origin(sub)?;
    let mut ops = Vec::new();
    cards.retain_mut(|saved| {
        saved.remaining -= 1;
        if !immediate && saved.remaining > 0 {
            return true;
        }
        if let Some(owner) = pool
            .entity(saved.owner)
            .filter(|owner| managers.hp.current(owner.uid) > 0)
        {
            let card = CardInfo {
                uid: Some(owner.uid),
                hero_id: Some(owner.model_id),
                skill_id: Some(managers.card.upgraded_skill(owner.uid, saved.skill_id)),
                temp_card: Some(false),
                enchants: vec![CardEnchant {
                    enchant_id: Some(enchant_id),
                    duration: Some(duration),
                    ..Default::default()
                }],
                ..Default::default()
            };
            ops.push(RuleOp::Command(BattleCommand::Card(
                CardCommand::ReturnStored(CardAddPrecast { origin, card }),
            )));
        }
        false
    });
    ops.push(save(managers, sub, &cards)?);
    Some(ops)
}

pub fn return_all(managers: &BattleManagers, pool: &TargetPool, owner: i64) -> Vec<RuleOp> {
    carriers(managers, &[owner])
        .into_iter()
        .flat_map(|sub| advance(managers, pool, &sub, true).unwrap_or_default())
        .collect()
}
