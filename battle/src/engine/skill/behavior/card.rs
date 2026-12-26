use crate::engine::{
    manager::{
        buff::{BuffCommand, BuffConsume, BuffSelector, BuffSetState, DepletedBuff},
        card::{
            CardAddTemporary, CardAddUniversal, CardCommand, CardConsumeForEffect,
            CardConsumptionKind, CardEnchantHand, CardEnergyChange, CardMarkTemporary,
            CardQueueUse, EnchantedType, HandCardRankUp, QueuedCardRankUp,
        },
        eureka::{EUREKA_RESOURCE_ID, EurekaChange, EurekaCommand},
    },
    skill::{
        action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
        behavior::{BehaviorOpContext, classify::BehaviorKind, registry::BehaviorHandler},
        condition::extra::ExtraSkillKind,
        effect::ParsedBehavior,
        rule::{
            RuleReferences,
            output::{BattleCommand, RuleOp},
        },
    },
};

pub fn rule_op(behavior: &ParsedBehavior) -> Option<RuleOp> {
    let [1, -1, amount] = behavior.args.as_slice() else {
        return None;
    };
    if *amount <= 0 {
        return None;
    }
    Some(RuleOp::Command(BattleCommand::Card(
        CardCommand::ChangeBasicEnergy(CardEnergyChange {
            origin: super::command_origin(behavior)?,
            delta: *amount,
            count: 1,
        }),
    )))
}

pub(super) fn supports_basic_card_energy(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [1, -1, amount] if *amount > 0)
}

pub(super) struct Handler;

impl BehaviorHandler for Handler {
    fn references(behavior: &ParsedBehavior) -> RuleReferences {
        if behavior.spec.kind == BehaviorKind::RemoveBuffToEnchant {
            return RuleReferences {
                buffs: behavior.args.first().copied().into_iter().collect(),
                ..Default::default()
            };
        }
        if matches!(
            behavior.spec.kind,
            BehaviorKind::AddQueuedSkillCard
                | BehaviorKind::AddSpTempCard
                | BehaviorKind::AddSpTempCard2
        ) {
            return RuleReferences {
                skills: if matches!(
                    behavior.spec.kind,
                    BehaviorKind::AddSpTempCard | BehaviorKind::AddSpTempCard2
                ) {
                    behavior.args.clone()
                } else {
                    behavior.arg_list(1).unwrap_or_default()
                },
                ..Default::default()
            };
        }
        RuleReferences::default()
    }

    fn emit_ops(context: BehaviorOpContext<'_>, behavior: &ParsedBehavior) -> Option<Vec<RuleOp>> {
        if behavior.spec.kind == BehaviorKind::ProcessStoreClearTempCard {
            return Some(
                crate::engine::skill::buff_act::store_clear_temp_card::return_all(
                    context.managers,
                    context.pool,
                    context.source_uid,
                ),
            );
        }
        if behavior.spec.kind == BehaviorKind::ConvertAndUseCard {
            return convert_and_use_card(context, behavior);
        }
        if behavior.spec.kind == BehaviorKind::EnchantHand {
            return enchant_hand_ops(context, behavior);
        }
        if behavior.spec.kind == BehaviorKind::RemoveBuffToEnchant {
            return remove_buff_to_enchant_ops(context, behavior);
        }
        if behavior.spec.kind == BehaviorKind::ChangeHandToTemporary {
            return mark_hand_temporary_ops(context, behavior);
        }
        if behavior.spec.kind == BehaviorKind::CardLevelChange {
            return card_level_change_ops(context, behavior);
        }
        if behavior.spec.kind == BehaviorKind::CardDeckTopRankCorrect {
            return deck_top_rank_correct_ops(context, behavior);
        }
        if behavior.spec.kind == BehaviorKind::ConsumePowerUpgradeSkillCard {
            return power_card_upgrade_ops(context, behavior);
        }
        if behavior.spec.kind == BehaviorKind::AddUniversalCard {
            let [count, rank] = behavior.args.as_slice() else {
                return None;
            };
            return Some(vec![RuleOp::Command(BattleCommand::Card(
                CardCommand::AddUniversal(CardAddUniversal {
                    origin: super::command_origin(behavior)?,
                    count: *count,
                    rank: *rank,
                }),
            ))]);
        }
        if behavior.spec.kind == BehaviorKind::RedealCardKeepStar2 {
            if !behavior.args.is_empty() {
                return None;
            }
            return Some(vec![RuleOp::Command(BattleCommand::Card(
                CardCommand::RedealKeepRanks {
                    origin: super::command_origin(behavior)?,
                },
            ))]);
        }
        if behavior.spec.kind == BehaviorKind::AddQueuedSkillCard {
            return queued_skill_card_ops(context, behavior);
        }
        if matches!(
            behavior.spec.kind,
            BehaviorKind::AddSpTempCard | BehaviorKind::AddSpTempCard2
        ) {
            let [skill_id] = behavior.args.as_slice() else {
                return None;
            };
            let reserve_id = match context.pool.entity(context.source_uid) {
                Some(source) => i64::from(source.model_id),
                None if behavior.spec.kind == BehaviorKind::AddSpTempCard2
                    && matches!(
                        context.source_uid,
                        crate::engine::fight::rules::ATTACKER_SIDE_UID
                            | crate::engine::fight::rules::DEFENDER_SIDE_UID
                    ) =>
                {
                    0
                }
                None => return None,
            };
            let kind = match behavior.spec.kind {
                BehaviorKind::AddSpTempCard => {
                    crate::engine::manager::card::TemporaryCardKind::GenericSkill
                }
                BehaviorKind::AddSpTempCard2 => {
                    crate::engine::manager::card::TemporaryCardKind::PrecastSkill
                }
                _ => unreachable!("temporary-card branch has an exact kind guard"),
            };
            return Some(vec![RuleOp::Command(BattleCommand::Card(
                CardCommand::AddTemporary(CardAddTemporary {
                    origin: super::command_origin(behavior)?,
                    target_uid: context.target_uid,
                    skill_id: *skill_id,
                    hero_id: None,
                    reserve_id,
                    team_type: context.source_team,
                    kind,
                }),
            ))]);
        }
        if behavior.spec.kind == BehaviorKind::BufferflyRecordSkill {
            if !behavior.raw_args.is_empty()
                || context.target.recorded_skill_id <= 0
                || context.target.recorded_skill_source_uid == 0
            {
                return Some(Vec::new());
            }
            let feature = context
                .managers
                .buff
                .active_features(&context.managers.hp)
                .into_iter()
                .find(|feature| {
                    feature.owner_uid == context.source_uid
                        && crate::engine::skill::buff_act::is_kind(
                            feature,
                            crate::engine::skill::buff_act::registry::BuffActKind::ButterflyRecordSkill,
                        )
                });
            let Some(feature) = feature.filter(|feature| {
                allows_recorded_skill(
                    context.managers.catalog(),
                    feature,
                    context.target.recorded_skill_id,
                )
            }) else {
                return Some(Vec::new());
            };
            let count = *feature.values.get(1)?;
            let act_id = feature.act_id()?;
            let mut record = crate::engine::skill::buff_act::butterfly_record_skill::ready_info(
                act_id, feature.values.get(1..)?,
            )?;
            record.str_param = Some(format!("{count},{}", context.target.recorded_skill_id));
            return Some(vec![RuleOp::Command(BattleCommand::Buff(
                BuffCommand::SetState(BuffSetState {
                    origin: super::command_origin(behavior)?,
                    target_uid: context.source_uid,
                    buff_uid: feature.buff_uid,
                    ex_info: None,
                    params: None,
                    act_info: Some(vec![record]),
                }),
            ))]);
        }
        if behavior.spec.kind == BehaviorKind::AddCardRankByEffectTag {
            let effect_tags = behavior.arg_list(0)?;
            let skill_slot = behavior.arg(1)?;
            let played = context.managers.card.played();
            let upgrades = played
                .iter()
                .filter(|card| {
                    card.card.uid == Some(context.source_uid)
                        && context.pool.skill_slot(
                            context.managers,
                            context.source_uid,
                            card.skill_id,
                        ) == skill_slot
                        && effect_tags
                            .contains(&context.managers.catalog().skill_effect_tag(card.skill_id))
                })
                .filter_map(|card| {
                    let effect_tag = context.managers.catalog().skill_effect_tag(card.skill_id);
                    let levels = played
                        .iter()
                        .filter(|other| {
                            other.card_index != card.card_index
                                && !context.managers.catalog().skill_is_big(other.skill_id)
                                && context.managers.catalog().skill_effect_tag(other.skill_id)
                                    == effect_tag
                        })
                        .count() as i32;
                    (levels > 0).then_some(QueuedCardRankUp {
                        card_index: card.card_index,
                        levels,
                    })
                })
                .collect::<Vec<_>>();
            return Some(if upgrades.is_empty() {
                Vec::new()
            } else {
                vec![RuleOp::Command(BattleCommand::Card(
                    CardCommand::RankUpQueuedCards {
                        origin: super::command_origin(behavior)?,
                        upgrades,
                        rewritten: true,
                    },
                ))]
            });
        }
        rule_op(behavior).map(|op| vec![op])
    }

    fn collect_queue_preparation(
        card_index: i32,
        behavior: &ParsedBehavior,
    ) -> Option<Vec<RuleOp>> {
        let [ahead, behind] = behavior.args.as_slice() else {
            return None;
        };
        let changes = [
            (card_index.checked_sub(1), *ahead),
            (card_index.checked_add(1), *behind),
        ]
        .into_iter()
        .filter_map(|(index, levels)| {
            let card_index = index.filter(|index| *index > 0)?;
            (levels != 0).then_some(crate::engine::manager::card::QueuedCardRankChange {
                card_index,
                levels,
            })
        })
        .collect::<Vec<_>>();
        (!changes.is_empty()).then(|| {
            vec![RuleOp::Command(BattleCommand::Card(
                CardCommand::ChangeQueuedRanks {
                    origin: super::command_origin(behavior)
                        .expect("registered queue preparation has an origin"),
                    changes,
                },
            ))]
        })
    }
}

pub(super) fn supports_card_conversion(behavior: &ParsedBehavior) -> bool {
    behavior.args == [2, 2, 1]
}

fn convert_and_use_card(
    context: BehaviorOpContext<'_>,
    behavior: &ParsedBehavior,
) -> Option<Vec<RuleOp>> {
    let owner_uid = context.source_uid;
    let owner = context.pool.entity(owner_uid)?;
    let origin = super::command_origin(behavior)?;
    // Hand index zero is rightmost. Resolve the ranks before consuming any
    // cards, so the second incantation and precasts use the current loadout.
    let mut indices = Vec::new();
    let mut casts = Vec::new();
    for (index, rank) in context.managers.card.plan_effect_consumption(owner_uid) {
        let Some(&skill_id) = usize::try_from(rank.saturating_sub(1))
            .ok()
            .and_then(|index| owner.skill_group1.get(index))
        else {
            continue;
        };
        indices.push(index);
        let mut cast = SkillInvocation::from(SkillRequest {
            source_uid: owner_uid,
            skill_id,
        });
        cast.mode = SkillExecutionMode::Active;
        cast.extra_skill_kind = Some(ExtraSkillKind::ExtraAction);
        cast.target = SkillTarget::Explicit(context.target.runtime_target_uid);
        casts.push(RuleOp::Skill(cast));
    }
    if !indices.is_empty() {
        let consume = CardConsumeForEffect {
            origin,
            owner_uid,
            indices,
            kind: CardConsumptionKind::Generic,
        };
        casts.insert(
            0,
            RuleOp::Command(BattleCommand::Card(CardCommand::ConsumeForEffect(consume))),
        );
    }
    Some(casts)
}

fn queued_skill_card_ops(
    context: BehaviorOpContext<'_>,
    behavior: &ParsedBehavior,
) -> Option<Vec<RuleOp>> {
    let crate::engine::event::payload::BattleEvent::ActionQueueCommitted { team, cards, .. } =
        context.event?
    else {
        return Some(Vec::new());
    };
    if *team != context.source_team {
        return Some(Vec::new());
    }
    let (thresholds, skill_ids, count) = queued_skill_card_arguments(behavior)?;
    let total_rank = context.managers.card.total_played_rank();
    let Some(skill_id) = thresholds
        .windows(2)
        .zip(skill_ids)
        .find_map(|(range, skill_id)| {
            (total_rank >= range[0] && total_rank < range[1]).then_some(skill_id)
        })
    else {
        return Some(Vec::new());
    };
    let owner = context.pool.entity(context.source_uid)?;
    let first_index = cards
        .len()
        .checked_add(context.managers.card.queued_use_cards().len())?
        .checked_add(1)?;
    (0..usize::try_from(count).ok()?)
        .map(|offset| {
            let card_index = i32::try_from(first_index.checked_add(offset)?).ok()?;
            let card = crate::engine::manager::card::pool::card_for_target(owner, skill_id)?;
            let mut action: SkillInvocation = SkillRequest {
                source_uid: context.source_uid,
                skill_id,
            }
            .into();
            action.card_index = card_index;
            action.mode = SkillExecutionMode::Active;
            Some(RuleOp::Command(BattleCommand::Card(
                CardCommand::QueueUseCard(CardQueueUse {
                    origin: super::command_origin(behavior)?,
                    card_index,
                    card,
                    team_type: *team,
                    source_skill_id: 0,
                    action: Some(action),
                }),
            )))
        })
        .collect()
}

fn queued_skill_card_arguments(behavior: &ParsedBehavior) -> Option<(Vec<i32>, Vec<i32>, i32)> {
    let thresholds = behavior.arg_list(0)?;
    let skill_ids = behavior.arg_list(1)?;
    let count = behavior.arg(2)?;
    let reserved_skill_ids = behavior.arg_list(3)?;
    (thresholds.len() == skill_ids.len() + 1
        && thresholds.windows(2).all(|pair| pair[0] < pair[1])
        && skill_ids.iter().all(|skill_id| *skill_id > 0)
        && count > 0
        && reserved_skill_ids.iter().all(|skill_id| *skill_id > 0))
    .then_some((thresholds, skill_ids, count))
}

fn enchant_hand_ops(
    mut context: BehaviorOpContext<'_>,
    behavior: &ParsedBehavior,
) -> Option<Vec<RuleOp>> {
    if !supports_enchant_hand(behavior) {
        return None;
    }
    let [enchant_id, duration, mode, count] = behavior.args.as_slice() else {
        return None;
    };
    let enchant = EnchantedType::try_from(*enchant_id).ok()?;
    let mut candidates = context
        .managers
        .card
        .hand()
        .iter()
        .enumerate()
        .filter(|(_, card)| !card.temp_card.unwrap_or_default())
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    let indices = match (*mode, *count) {
        (1, -1) => candidates,
        (1, 2) if *enchant_id == 10003 && *duration == -1 => {
            let start = candidates.len().saturating_sub(2);
            candidates[start..].to_vec()
        }
        (3, count) if count > 0 => choose_hand_indices(
            &mut context,
            behavior,
            &mut candidates,
            usize::try_from(count).ok()?,
        )?,
        _ => return None,
    };
    if indices.is_empty() {
        return Some(Vec::new());
    }
    Some(vec![RuleOp::Command(BattleCommand::Card(
        CardCommand::EnchantHand(CardEnchantHand {
            origin: super::command_origin(behavior).expect("registered card enchant has an origin"),
            indices,
            enchant,
            duration: *duration,
            team_type: 1,
        }),
    ))])
}

fn remove_buff_to_enchant_ops(
    mut context: BehaviorOpContext<'_>,
    behavior: &ParsedBehavior,
) -> Option<Vec<RuleOp>> {
    let [buff_id, enchant_id, duration] = behavior.args.as_slice() else {
        return None;
    };
    let enchant = EnchantedType::try_from(*enchant_id).ok()?;
    let count = usize::try_from(
        context
            .managers
            .buff
            .buff_id_amount(context.source_uid, *buff_id),
    )
    .ok()?;
    if count == 0 {
        return Some(Vec::new());
    }

    let catalog = context.managers.catalog();
    let hand = context.managers.card.hand();
    let (mut owned, mut allied): (Vec<_>, Vec<_>) = hand
        .iter()
        .enumerate()
        .filter(|(_, card)| {
            !card.temp_card.unwrap_or_default()
                && card
                    .skill_id
                    .is_some_and(|skill_id| !catalog.skill_is_big(skill_id))
                && (1..=3).contains(&catalog.card_skill_rank(card))
        })
        .map(|(index, _)| index)
        .partition(|index| hand[*index].uid == Some(context.source_uid));
    let mut indices = choose_hand_indices(&mut context, behavior, &mut owned, count)?;
    indices.extend(choose_hand_indices(
        &mut context,
        behavior,
        &mut allied,
        count.saturating_sub(indices.len()),
    )?);

    let origin = super::command_origin(behavior)?;
    let mut ops = vec![RuleOp::Command(BattleCommand::Buff(BuffCommand::Consume(
        BuffConsume {
            origin,
            target_uid: context.source_uid,
            selector: BuffSelector::ExactId(*buff_id),
            amount: i32::try_from(count).ok()?,
            depleted: DepletedBuff::Remove,
        },
    )))];
    if !indices.is_empty() {
        ops.push(RuleOp::Command(BattleCommand::Card(
            CardCommand::EnchantHand(CardEnchantHand {
                origin,
                indices,
                enchant,
                duration: *duration,
                team_type: context.source_team,
            }),
        )));
    }
    Some(ops)
}

fn choose_hand_indices(
    context: &mut BehaviorOpContext<'_>,
    behavior: &ParsedBehavior,
    candidates: &mut Vec<usize>,
    count: usize,
) -> Option<Vec<usize>> {
    let mut indices = Vec::new();
    for _ in 0..count.min(candidates.len()) {
        let hand_index = context
            .determinism
            .take_hand_card_choice(
                context.active_skill_id,
                behavior.spec.key.opcode,
                candidates,
            )
            .or_else(|| {
                context
                    .determinism
                    .lua_random_index(candidates.len())
                    .map(|chosen| candidates[chosen])
            })?;
        let selected = candidates
            .iter()
            .position(|candidate| *candidate == hand_index)?;
        candidates.swap_remove(selected);
        indices.push(hand_index);
    }
    Some(indices)
}

fn mark_hand_temporary_ops(
    context: BehaviorOpContext<'_>,
    behavior: &ParsedBehavior,
) -> Option<Vec<RuleOp>> {
    let [3, 0] = behavior.args.as_slice() else {
        return None;
    };
    let indices = (0..context.managers.card.hand().len()).collect::<Vec<_>>();
    (!indices.is_empty()).then(|| {
        vec![RuleOp::Command(BattleCommand::Card(
            CardCommand::MarkTemporary(CardMarkTemporary {
                origin: super::command_origin(behavior)
                    .expect("registered temporary-card rule has an origin"),
                indices,
                team_type: 1,
                config_effect: behavior.spec.key.opcode,
            }),
        ))]
    })
}

fn card_level_change_ops(
    context: BehaviorOpContext<'_>,
    behavior: &ParsedBehavior,
) -> Option<Vec<RuleOp>> {
    let (mode, count) = match behavior.args.as_slice() {
        [1, count, 1] if *count > 0 => (1, *count),
        [3, 1, 1] => (3, 1),
        _ => return None,
    };
    let owner = context.pool.entity(context.target_uid)?;
    let mut candidates = context
        .managers
        .card
        .hand()
        .iter()
        .enumerate()
        .filter(|(_, card)| {
            card.uid == Some(context.target_uid) && !card.temp_card.unwrap_or_default()
        })
        .filter_map(|(hand_index, card)| next_skill(owner, card.skill_id?).map(|_| hand_index))
        .collect::<Vec<_>>();
    let origin = super::command_origin(behavior)?;
    if candidates.is_empty() {
        return Some(Vec::new());
    }
    if mode == 3 {
        let hand_index = *candidates.first()?;
        return Some(vec![RuleOp::Command(BattleCommand::Card(
            CardCommand::RankUpHand(HandCardRankUp {
                origin,
                owner_uid: context.target_uid,
                hand_index,
            }),
        ))]);
    }
    let mut ops = Vec::new();
    for _ in 0..usize::try_from(count).ok()? {
        let hand_index = context
            .determinism
            .take_hand_rank_choice(behavior.spec.key.opcode, context.target_uid, &candidates)
            .or_else(|| {
                context
                    .determinism
                    .lua_random_index(candidates.len())
                    .map(|chosen| candidates[chosen])
            })?;
        let chosen = candidates
            .iter()
            .position(|candidate| *candidate == hand_index)?;
        ops.push(RuleOp::Command(BattleCommand::Card(
            CardCommand::RankUpHand(HandCardRankUp {
                origin,
                owner_uid: context.target_uid,
                hand_index,
            }),
        )));
        candidates.swap_remove(chosen);
        if candidates.is_empty() {
            break;
        }
    }
    Some(ops)
}

fn deck_top_rank_correct_ops(
    _context: BehaviorOpContext<'_>,
    behavior: &ParsedBehavior,
) -> Option<Vec<RuleOp>> {
    let [from, to, rank_delta] = behavior.args.as_slice() else {
        return None;
    };
    let from = usize::try_from(*from).ok()?;
    let to = usize::try_from(*to).ok()?;
    Some(vec![RuleOp::Command(BattleCommand::Card(
        CardCommand::RankUpDeckRange(crate::engine::manager::card::CardDeckRankUpRange {
            origin: super::command_origin(behavior)?,
            from,
            to,
            rank_delta: *rank_delta,
        }),
    ))])
}

fn power_card_upgrade_ops(
    context: BehaviorOpContext<'_>,
    behavior: &ParsedBehavior,
) -> Option<Vec<RuleOp>> {
    let [rank_one_cost, rank_two_cost] = behavior.args.as_slice() else {
        return None;
    };
    if *rank_one_cost <= 0 || *rank_two_cost <= 0 {
        return None;
    }
    let owner = context.pool.entity(context.source_uid)?;
    let mut hand = context.managers.card.hand().to_vec();
    let mut power = context
        .managers
        .eureka
        .get(context.source_uid, EUREKA_RESOURCE_ID)
        .current;
    let origin = super::command_origin(behavior)?;
    let mut ops = Vec::new();

    loop {
        let mut candidates = hand
            .iter()
            .enumerate()
            .filter(|(_, card)| {
                card.uid == Some(context.source_uid) && !card.temp_card.unwrap_or_default()
            })
            .filter_map(|(hand_index, card)| {
                let skill_id = card.skill_id?;
                let rank = context.managers.catalog().skill_rank(skill_id);
                let cost = match rank {
                    1 => *rank_one_cost,
                    2 => *rank_two_cost,
                    _ => return None,
                };
                let next_skill_id = next_skill(owner, skill_id)?;
                (cost <= power).then_some((hand_index, rank, cost, next_skill_id))
            })
            .collect::<Vec<_>>();
        let Some(lowest_rank) = candidates.iter().map(|(_, rank, _, _)| *rank).min() else {
            break;
        };
        candidates.retain(|(_, rank, _, _)| *rank == lowest_rank);
        let candidate_indices = candidates
            .iter()
            .map(|(hand_index, _, _, _)| *hand_index)
            .collect::<Vec<_>>();
        let hand_index = context
            .determinism
            .take_hand_rank_choice(
                behavior.spec.key.opcode,
                context.source_uid,
                &candidate_indices,
            )
            .or_else(|| {
                context
                    .determinism
                    .lua_random_index(candidates.len())
                    .map(|chosen| candidates[chosen].0)
            })?;
        let (_, _, cost, next_skill_id) = candidates
            .iter()
            .find(|(candidate_index, _, _, _)| *candidate_index == hand_index)
            .copied()?;

        ops.push(RuleOp::Command(BattleCommand::Eureka(
            EurekaCommand::Change(EurekaChange {
                origin,
                source_uid: context.source_uid,
                target_uid: context.source_uid,
                power_id: EUREKA_RESOURCE_ID,
                delta: -cost,
                effect_type: sonettobuf::effect_type_enum::EffectType::Powerchange as i32,
            }),
        )));
        ops.push(RuleOp::Command(BattleCommand::Card(
            CardCommand::RankUpHand(HandCardRankUp {
                origin,
                owner_uid: context.source_uid,
                hand_index,
            }),
        )));
        hand[hand_index].skill_id = Some(next_skill_id);
        power -= cost;
    }

    Some(ops)
}

fn next_skill(owner: &crate::engine::skill::target::TargetEntity, skill_id: i32) -> Option<i32> {
    owner
        .skill_group1
        .windows(2)
        .chain(owner.skill_group2.windows(2))
        .find_map(|pair| (pair[0] == skill_id).then_some(pair[1]))
}

pub(super) fn supports_around_change_rank(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [ahead, behind] if *ahead != 0 || *behind != 0)
}

pub(super) fn supports_enchant_hand(behavior: &ParsedBehavior) -> bool {
    behavior.args.as_slice() == [10003, -1, 1, 2]
        || matches!(
            behavior.args.as_slice(),
            [enchant_id, _, 3, count]
                if EnchantedType::try_from(*enchant_id).is_ok() && *count > 0
        )
        || matches!(behavior.args.as_slice(), [enchant_id, _, 1, -1]
        if EnchantedType::try_from(*enchant_id).is_ok())
}

pub(super) fn supports_remove_buff_to_enchant(behavior: &ParsedBehavior) -> bool {
    (behavior.raw_args.is_empty() || behavior.raw_args.len() == 3)
        && matches!(
            behavior.args.as_slice(),
            [buff_id, enchant_id, duration]
                if *buff_id > 0
                    && *enchant_id == EnchantedType::Ramona.id()
                    && matches!(*duration, 1 | 2)
        )
}

pub(super) fn supports_mark_hand_temporary(behavior: &ParsedBehavior) -> bool {
    behavior.args.as_slice() == [3, 0]
}

pub(super) fn supports_card_level_change(behavior: &ParsedBehavior) -> bool {
    match behavior.args.as_slice() {
        [1, count, 1] => *count > 0,
        [3, 1, 1] => true,
        _ => false,
    }
}

pub(super) fn supports_deck_top_rank_correct(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [1, 1, 1] | [2, 3, 1] | [4, 4, 1])
}

pub(super) fn supports_power_card_upgrade(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [rank_one_cost, rank_two_cost] if *rank_one_cost > 0 && *rank_two_cost > 0)
}

pub(super) fn supports_queued_skill_card(behavior: &ParsedBehavior) -> bool {
    queued_skill_card_arguments(behavior).is_some()
}

pub(super) fn supports_temporary_skill_card(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [skill_id] if *skill_id > 0)
}

pub(crate) fn allows_recorded_skill(
    catalog: crate::catalog::BattleCatalog,
    feature: &crate::engine::manager::buff::ActiveBuffFeature,
    skill_id: i32,
) -> bool {
    if catalog.skill_is_big(skill_id) {
        return false;
    }
    let effect_tag = catalog.skill_effect_tag(skill_id);
    feature
        .values
        .get(3..)
        .is_some_and(|allowed| allowed.contains(&effect_tag))
}

pub(super) fn supports_rank_by_effect_tag(behavior: &ParsedBehavior) -> bool {
    behavior.arg_list(0).is_some() && behavior.arg(1).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storm_enchant_selects_rightmost_eligible_cards_in_hand_order() {
        use crate::engine::{
            manager::card::CardManager, packet::card::CardPacket,
            runtime::determinism::RoundDeterminism,
        };
        use sonettobuf::{CardEnchant, CardInfo, Fight, FightEntityInfo, FightTeam};

        crate::test_support::init_config();
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(10),
                    team_type: Some(1),
                    current_hp: Some(100),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = crate::engine::skill::target::TargetPool::from_fight(&fight);
        let behavior = ParsedBehavior::new(60041, "Enchant", vec![10003, -1, 1, 2]);
        assert!(supports_enchant_hand(&behavior));
        // Other mode-1 combinations need separate evidence before being enabled.
        assert!(!supports_enchant_hand(&ParsedBehavior::new(
            60041,
            "Enchant",
            vec![10003, -1, 1, 1]
        )));
        assert!(supports_enchant_hand(&ParsedBehavior::new(
            60041,
            "Enchant",
            vec![10002, -1, 3, 2]
        )));

        let cases = [
            (vec![], vec![]),
            (vec![false], vec![0]),
            (vec![false, false], vec![0, 1]),
            (vec![false, false, false, false], vec![2, 3]),
            // Temporary-card exclusion follows existing mode 3, pending a
            // capture that covers a temporary rightmost incantation.
            (vec![false, false, false, true], vec![1, 2]),
            (vec![true, true], vec![]),
        ];
        for (temporary, expected) in cases {
            let mut hand = temporary
                .iter()
                .enumerate()
                .map(|(index, temp)| CardInfo {
                    uid: Some(10),
                    skill_id: Some(100 + index as i32),
                    temp_card: Some(*temp),
                    ..Default::default()
                })
                .collect::<Vec<_>>();
            if let Some(&index) = expected.last() {
                // Reapplying Variable uses the shared merge behavior, without
                // manufacturing a second copy of the same enchantment.
                hand[index].enchants.push(CardEnchant {
                    enchant_id: Some(10003),
                    duration: Some(2),
                    ..Default::default()
                });
            }
            let mut managers = crate::engine::manager::BattleManagers::seeded(&fight);
            managers.card = CardManager::new(hand);
            let mut determinism = RoundDeterminism::default();
            let mut modifiers = crate::engine::skill::action::SkillModifiers::default();
            let mut target = crate::engine::skill::target::TargetContext::default();
            let ops = Handler::emit_ops(
                BehaviorOpContext {
                    source_uid: 0,
                    source_team: 1,
                    target_uid: 0,
                    active_skill_id: 8018104,
                    transfer_count: 1,
                    event: None,
                    managers: &managers,
                    pool: &pool,
                    determinism: &mut determinism,
                    modifiers: &mut modifiers,
                    target: &mut target,
                },
                &behavior,
            );
            if expected.is_empty() {
                assert!(matches!(ops.as_deref(), Some([])));
                let random_behavior = ParsedBehavior::new(60041, "Enchant", vec![10003, -1, 3, 2]);
                let random_ops = Handler::emit_ops(
                    BehaviorOpContext {
                        source_uid: 0,
                        source_team: 1,
                        target_uid: 0,
                        active_skill_id: 8018104,
                        transfer_count: 1,
                        event: None,
                        managers: &managers,
                        pool: &pool,
                        determinism: &mut determinism,
                        modifiers: &mut modifiers,
                        target: &mut target,
                    },
                    &random_behavior,
                );
                assert!(matches!(random_ops.as_deref(), Some([])));
            } else {
                let Some([RuleOp::Command(BattleCommand::Card(CardCommand::EnchantHand(command)))]) =
                    ops.as_deref()
                else {
                    panic!("expected one card enchant command");
                };
                assert_eq!(command.indices, expected);
                assert_eq!(command.enchant, EnchantedType::Chaos);
                assert_eq!(command.duration, -1);
                let changed = managers
                    .card
                    .execute_command(CardCommand::EnchantHand(command.clone()))
                    .unwrap();
                for (index, card) in managers.card.hand().iter().enumerate() {
                    assert_eq!(card.enchants.len(), expected.contains(&index) as usize);
                    if expected.contains(&index) {
                        assert_eq!(card.enchants[0].enchant_id, Some(10003));
                        assert_eq!(card.enchants[0].duration, Some(-1));
                    }
                }
                let packet = CardPacket::from_change(changed.operation.unwrap());
                let positions = expected
                    .iter()
                    .map(|index| (index + 1).to_string())
                    .collect::<Vec<_>>()
                    .join("#");
                assert_eq!(packet.reserve_str.as_deref(), Some(positions.as_str()));
                assert_eq!(packet.card_info_list.len(), expected.len());
            }
            // A positional choice must not advance the random stream.
            assert_eq!(
                determinism.lua_random_index(7),
                RoundDeterminism::default().lua_random_index(7)
            );
        }
    }

    #[test]
    fn enchant_all_mode_targets_nontemporary_cards_and_accepts_empty_hand() {
        use crate::engine::runtime::determinism::RoundDeterminism;
        use crate::engine::skill::behavior::classify::BehaviorSpec;
        use sonettobuf::{CardInfo, Fight, FightEntityInfo, FightTeam};
        crate::test_support::init_config();
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(10),
                    current_hp: Some(100),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut managers = crate::engine::manager::BattleManagers::seeded(&fight);
        managers.card = crate::engine::manager::card::CardManager::new(vec![
            CardInfo {
                uid: Some(10),
                skill_id: Some(101),
                temp_card: Some(false),
                ..Default::default()
            },
            CardInfo {
                uid: Some(10),
                skill_id: Some(102),
                temp_card: Some(true),
                ..Default::default()
            },
            CardInfo {
                uid: Some(10),
                skill_id: Some(103),
                temp_card: Some(false),
                ..Default::default()
            },
        ]);
        let pool = crate::engine::skill::target::TargetPool::from_fight(&fight);
        let behavior = ParsedBehavior::from_spec(
            BehaviorSpec::new(60041, "Enchant"),
            vec![10011, 1, 1, -1],
            Vec::new(),
        );
        assert!(supports_enchant_hand(&behavior));
        let mut determinism = RoundDeterminism::default();
        let mut modifiers = crate::engine::skill::action::SkillModifiers::default();
        let mut target = crate::engine::skill::target::TargetContext::default();
        let ops = Handler::emit_ops(
            BehaviorOpContext {
                source_uid: 10,
                source_team: 1,
                target_uid: 10,
                active_skill_id: 31420151,
                transfer_count: 1,
                event: None,
                managers: &managers,
                pool: &pool,
                determinism: &mut determinism,
                modifiers: &mut modifiers,
                target: &mut target,
            },
            &behavior,
        )
        .unwrap();
        assert!(
            matches!(ops.as_slice(), [RuleOp::Command(BattleCommand::Card(CardCommand::EnchantHand(value)))] if value.indices == [0, 2])
        );
        managers.card = crate::engine::manager::card::CardManager::new(Vec::new());
        let ops = Handler::emit_ops(
            BehaviorOpContext {
                source_uid: 10,
                source_team: 1,
                target_uid: 10,
                active_skill_id: 31420151,
                transfer_count: 1,
                event: None,
                managers: &managers,
                pool: &pool,
                determinism: &mut determinism,
                modifiers: &mut modifiers,
                target: &mut target,
            },
            &behavior,
        )
        .unwrap();
        assert!(ops.is_empty());
    }

    #[test]
    fn buff_layers_enchant_owned_basic_cards_before_allied_cards() {
        use crate::engine::runtime::determinism::{HandCardChoice, RoundDeterminism};
        use sonettobuf::{BuffInfo, CardInfo, Fight, FightEntityInfo, FightTeam};

        crate::test_support::init_config();
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![
                    FightEntityInfo {
                        uid: Some(10),
                        model_id: Some(3142),
                        team_type: Some(1),
                        current_hp: Some(100),
                        buffs: vec![BuffInfo {
                            uid: Some(30),
                            buff_id: Some(31420001),
                            from_uid: Some(10),
                            layer: Some(2),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                    FightEntityInfo {
                        uid: Some(20),
                        model_id: Some(3104),
                        team_type: Some(1),
                        current_hp: Some(100),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            ..Default::default()
        };
        let card = |uid, skill_id, temp_card| CardInfo {
            uid: Some(uid),
            skill_id: Some(skill_id),
            temp_card: Some(temp_card),
            ..Default::default()
        };
        let mut managers = crate::engine::manager::BattleManagers::seeded(&fight);
        managers.card = crate::engine::manager::card::CardManager::new(vec![
            card(10, 31420131, false),
            card(20, 31040121, false),
            card(10, 31420111, false),
            card(20, 31040111, true),
            card(20, 31040111, false),
        ]);
        let pool = crate::engine::skill::target::TargetPool::from_fight(&fight);
        let behavior = ParsedBehavior::new(60285, "RemoveBuffToEnchant", vec![31420001, 10011, 1]);
        let mut determinism = RoundDeterminism::default();
        determinism.enqueue_hand_card_choices([HandCardChoice {
            skill_id: 31420151,
            opcode: 60285,
            hand_index: 1,
        }]);
        let mut modifiers = crate::engine::skill::action::SkillModifiers::default();
        let mut target = crate::engine::skill::target::TargetContext::default();

        let ops = Handler::emit_ops(
            BehaviorOpContext {
                source_uid: 10,
                source_team: 1,
                target_uid: 10,
                active_skill_id: 31420151,
                transfer_count: 1,
                event: None,
                managers: &managers,
                pool: &pool,
                determinism: &mut determinism,
                modifiers: &mut modifiers,
                target: &mut target,
            },
            &behavior,
        )
        .unwrap();

        assert!(matches!(
            ops.as_slice(),
            [
                RuleOp::Command(BattleCommand::Buff(BuffCommand::Consume(consume))),
                RuleOp::Command(BattleCommand::Card(CardCommand::EnchantHand(enchant)))
            ] if consume.target_uid == 10
                && consume.selector == BuffSelector::ExactId(31420001)
                && consume.amount == 2
                && consume.depleted == DepletedBuff::Remove
                && enchant.indices == [2, 1]
                && enchant.enchant == EnchantedType::Ramona
                && enchant.duration == 1
                && enchant.team_type == 1
        ));
        assert_eq!(Handler::references(&behavior).buffs, vec![31420001]);

        for op in ops {
            match op {
                RuleOp::Command(BattleCommand::Buff(command)) => {
                    managers.execute_buff(command).unwrap();
                }
                RuleOp::Command(BattleCommand::Card(command)) => {
                    managers.card.execute_command(command).unwrap();
                }
                _ => unreachable!("opcode emits only buff and card commands"),
            }
        }
        assert_eq!(managers.buff.buff_id_amount(10, 31420001), 0);
        for index in [1, 2] {
            assert!(matches!(
                managers.card.hand()[index].enchants.as_slice(),
                [enchant]
                    if enchant.enchant_id == Some(EnchantedType::Ramona.id())
                        && enchant.duration == Some(1)
            ));
        }
        for index in [0, 3, 4] {
            assert!(managers.card.hand()[index].enchants.is_empty());
        }
    }

    #[test]
    fn special_temporary_card_uses_the_source_identity_as_reserve_id() {
        use sonettobuf::{Fight, FightEntityInfo, FightTeam};

        crate::test_support::init_config();
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(10),
                    model_id: Some(3149),
                    team_type: Some(1),
                    current_hp: Some(100),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let managers = crate::engine::manager::BattleManagers::seeded(&fight);
        let pool = crate::engine::skill::target::TargetPool::from_fight(&fight);
        let behavior = ParsedBehavior::new(60300, "AddSpTempCard2", vec![31446013]);

        for (source_uid, reserve_id) in [
            (10, Some(3149)),
            (crate::engine::fight::rules::ATTACKER_SIDE_UID, Some(0)),
            (999, None),
        ] {
            let mut determinism = crate::engine::runtime::determinism::RoundDeterminism::default();
            let mut modifiers = crate::engine::skill::action::SkillModifiers::default();
            let mut target = crate::engine::skill::target::TargetContext::default();
            let ops = Handler::emit_ops(
                BehaviorOpContext {
                    source_uid,
                    source_team: 1,
                    target_uid: 10,
                    active_skill_id: 0,
                    transfer_count: 1,
                    event: None,
                    managers: &managers,
                    pool: &pool,
                    determinism: &mut determinism,
                    modifiers: &mut modifiers,
                    target: &mut target,
                },
                &behavior,
            );

            let Some(reserve_id) = reserve_id else {
                assert!(ops.is_none());
                continue;
            };
            let ops = ops.unwrap();

            assert!(matches!(
                ops.as_slice(),
                [RuleOp::Command(BattleCommand::Card(CardCommand::AddTemporary(add)))]
                    if add.target_uid == 10
                        && add.skill_id == 31446013
                        && add.reserve_id == reserve_id
                        && add.team_type == 1
                        && add.kind
                            == crate::engine::manager::card::TemporaryCardKind::PrecastSkill
            ));
        }
        assert_eq!(Handler::references(&behavior).skills, vec![31446013]);
    }

    #[test]
    fn generic_temporary_card_keeps_target_metadata_but_is_unowned() {
        use sonettobuf::{Fight, FightEntityInfo, FightTeam};

        crate::test_support::init_config();
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(10),
                    model_id: Some(3149),
                    team_type: Some(1),
                    current_hp: Some(100),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let managers = crate::engine::manager::BattleManagers::seeded(&fight);
        let pool = crate::engine::skill::target::TargetPool::from_fight(&fight);
        let mut determinism = crate::engine::runtime::determinism::RoundDeterminism::default();
        let mut modifiers = crate::engine::skill::action::SkillModifiers::default();
        let mut target = crate::engine::skill::target::TargetContext::default();
        let behavior = ParsedBehavior::new(50031, "AddSpTempCard", vec![31446013]);

        let ops = Handler::emit_ops(
            BehaviorOpContext {
                source_uid: 10,
                source_team: 1,
                target_uid: 10,
                active_skill_id: 0,
                transfer_count: 1,
                event: None,
                managers: &managers,
                pool: &pool,
                determinism: &mut determinism,
                modifiers: &mut modifiers,
                target: &mut target,
            },
            &behavior,
        )
        .unwrap();

        assert!(matches!(
            ops.as_slice(),
            [RuleOp::Command(BattleCommand::Card(CardCommand::AddTemporary(add)))]
                if add.target_uid == 10
                    && add.skill_id == 31446013
                    && add.reserve_id == 3149
                    && add.team_type == 1
                    && add.kind
                        == crate::engine::manager::card::TemporaryCardKind::GenericSkill
        ));
        assert_eq!(Handler::references(&behavior).skills, vec![31446013]);
    }

    #[test]
    fn queued_skill_card_uses_committed_rank_threshold_and_next_queue_index() {
        use sonettobuf::{CardInfo, Fight, FightEntityInfo, FightTeam};

        crate::test_support::init_config();
        let fight = Fight {
            attacker: Some(FightTeam {
                assist_boss: Some(FightEntityInfo {
                    uid: Some(-1),
                    model_id: Some(1),
                    team_type: Some(1),
                    current_hp: Some(100),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(-2),
                    team_type: Some(2),
                    current_hp: Some(100),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut managers = crate::engine::manager::BattleManagers::seeded(&fight);
        managers.card = crate::engine::manager::card::CardManager::new(
            [30970111, 30970111, 30970111, 30970112]
                .into_iter()
                .map(|skill_id| CardInfo {
                    uid: Some(10),
                    skill_id: Some(skill_id),
                    ..Default::default()
                })
                .collect(),
        );
        for _ in 0..4 {
            managers.card.play_card(0, None, None, None).unwrap();
        }
        let pool = crate::engine::skill::target::TargetPool::from_fight(&fight);
        let event = crate::engine::event::payload::BattleEvent::ActionQueueCommitted {
            team: 1,
            emitter_uid: 1,
            cards: vec![
                CardInfo {
                    skill_id: Some(30970111),
                    ..Default::default()
                },
                CardInfo {
                    skill_id: Some(30970111),
                    ..Default::default()
                },
                CardInfo {
                    skill_id: Some(30970111),
                    ..Default::default()
                },
                CardInfo {
                    skill_id: Some(30970112),
                    ..Default::default()
                },
            ],
        };
        let behavior = ParsedBehavior::from_spec(
            crate::engine::skill::behavior::classify::BehaviorSpec::new(60070, "AddUseSkillCard"),
            vec![3, 30970171, 1, 1],
            vec![
                "3,5,7,99".into(),
                "30970171,30970172,30970173".into(),
                "1".into(),
                "1,30970111".into(),
            ],
        );
        let mut determinism = crate::engine::runtime::determinism::RoundDeterminism::default();
        let mut modifiers = crate::engine::skill::action::SkillModifiers::default();
        let mut target = crate::engine::skill::target::TargetContext::default();

        let ops = Handler::emit_ops(
            BehaviorOpContext {
                source_uid: -1,
                source_team: 1,
                target_uid: -1,
                active_skill_id: 30970161,
                transfer_count: 1,
                event: Some(&event),
                managers: &managers,
                pool: &pool,
                determinism: &mut determinism,
                modifiers: &mut modifiers,
                target: &mut target,
            },
            &behavior,
        )
        .unwrap();

        assert!(matches!(
            ops.as_slice(),
            [RuleOp::Command(BattleCommand::Card(CardCommand::QueueUseCard(
                CardQueueUse {
                    card_index: 5,
                    card,
                    team_type: 1,
                    action: Some(SkillInvocation {
                        plan: SkillRequest {
                            source_uid: -1,
                            skill_id: 30970172,
                        },
                        mode: SkillExecutionMode::Active,
                        target: crate::engine::skill::action::SkillTarget::Configured,
                        ..
                    }),
                    ..
                }
            )))] if card.skill_id == Some(30970172) && card.hero_id == Some(1)
        ));
    }

    #[test]
    fn around_change_rank_prepares_both_neighbor_mutations() {
        let behavior = ParsedBehavior::new(60075, "AroundChangeRank", vec![1, -1]);

        let ops = <Handler as BehaviorHandler>::collect_queue_preparation(6, &behavior).unwrap();

        let [
            RuleOp::Command(BattleCommand::Card(CardCommand::ChangeQueuedRanks {
                changes, ..
            })),
        ] = ops.as_slice()
        else {
            panic!("AroundChangeRank must emit one owned card command")
        };
        assert_eq!(
            changes,
            &vec![
                crate::engine::manager::card::QueuedCardRankChange {
                    card_index: 5,
                    levels: 1,
                },
                crate::engine::manager::card::QueuedCardRankChange {
                    card_index: 7,
                    levels: -1,
                },
            ]
        );
    }

    #[test]
    fn power_card_upgrade_spends_the_rank_cost_before_upgrading_one_owned_card() {
        use sonettobuf::{CardInfo, Fight, FightEntityInfo, FightTeam, PowerInfo};

        crate::test_support::init_config();
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(10),
                    model_id: Some(3065),
                    entity_type: Some(1),
                    team_type: Some(1),
                    current_hp: Some(100),
                    skill_group1: vec![30650211, 30650212, 30650213],
                    skill_group2: vec![30650221, 30650222, 30650223],
                    power_infos: vec![PowerInfo {
                        power_id: Some(EUREKA_RESOURCE_ID),
                        num: Some(2),
                        max: Some(6),
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut managers = crate::engine::manager::BattleManagers::seeded(&fight);
        managers
            .execute_card(CardCommand::Setup(
                crate::engine::manager::card::CardSetup {
                    hand: vec![
                        CardInfo {
                            uid: Some(10),
                            skill_id: Some(30650211),
                            ..Default::default()
                        },
                        CardInfo {
                            uid: Some(10),
                            skill_id: Some(30650221),
                            ..Default::default()
                        },
                    ],
                    draw_pile: Vec::new(),
                    deck_num: 2,
                },
            ))
            .unwrap();
        let pool = crate::engine::skill::target::TargetPool::from_fight(&fight);
        let behavior = ParsedBehavior::new(50034, "ConsumePowerUpgradeSkillCard", vec![2, 3]);
        let mut determinism = crate::engine::runtime::determinism::RoundDeterminism::default();
        determinism.enqueue_hand_rank_choices([
            crate::engine::runtime::determinism::HandRankChoice {
                opcode: 50034,
                owner_uid: 10,
                hand_index: 1,
            },
        ]);
        let mut modifiers = crate::engine::skill::action::SkillModifiers::default();
        let mut target = crate::engine::skill::target::TargetContext::default();

        let ops = super::super::rule_ops(
            BehaviorOpContext {
                source_uid: 10,
                source_team: 1,
                target_uid: 10,
                active_skill_id: 30650243,
                transfer_count: 1,
                event: None,
                managers: &managers,
                pool: &pool,
                determinism: &mut determinism,
                modifiers: &mut modifiers,
                target: &mut target,
            },
            &behavior,
        )
        .unwrap();

        assert!(matches!(
            ops.as_slice(),
            [
                RuleOp::Command(BattleCommand::Eureka(EurekaCommand::Change(EurekaChange {
                    delta: -2,
                    ..
                }))),
                RuleOp::Command(BattleCommand::Card(CardCommand::RankUpHand(
                    HandCardRankUp {
                        owner_uid: 10,
                        hand_index: 1,
                        ..
                    }
                )))
            ]
        ));
    }

    #[test]
    fn card_level_change_mode_three_selects_visual_rightmost_owned_card() {
        use crate::engine::runtime::determinism::{HandRankChoice, RoundDeterminism};
        use sonettobuf::{CardInfo, Fight, FightEntityInfo, FightTeam};

        crate::test_support::init_config();
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![
                    FightEntityInfo {
                        uid: Some(10),
                        team_type: Some(1),
                        current_hp: Some(100),
                        skill_group1: vec![100, 101, 102],
                        ..Default::default()
                    },
                    FightEntityInfo {
                        uid: Some(20),
                        team_type: Some(1),
                        current_hp: Some(100),
                        skill_group1: vec![200, 201],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            ..Default::default()
        };
        let card = |uid, skill_id, temp_card| CardInfo {
            uid: Some(uid),
            skill_id: Some(skill_id),
            temp_card: Some(temp_card),
            ..Default::default()
        };
        let mut managers = crate::engine::manager::BattleManagers::seeded(&fight);
        managers.card = crate::engine::manager::card::CardManager::new(vec![
            card(10, 100, false),
            card(20, 200, false),
            card(10, 101, true),
            card(10, 999, false),
            card(10, 101, false),
            card(20, 200, false),
            card(10, 101, false),
            card(10, 100, true),
        ]);
        let pool = crate::engine::skill::target::TargetPool::from_fight(&fight);
        let behavior = ParsedBehavior::new(50011, "CardLevelChange", vec![3, 1, 1]);
        let mut determinism = RoundDeterminism::default();
        determinism.enqueue_hand_rank_choices([HandRankChoice {
            opcode: 50011,
            owner_uid: 10,
            hand_index: 0,
        }]);
        let mut modifiers = crate::engine::skill::action::SkillModifiers::default();
        let mut target = crate::engine::skill::target::TargetContext::default();

        let ops = Handler::emit_ops(
            BehaviorOpContext {
                source_uid: 10,
                source_team: 1,
                target_uid: 10,
                active_skill_id: 0,
                transfer_count: 1,
                event: None,
                managers: &managers,
                pool: &pool,
                determinism: &mut determinism,
                modifiers: &mut modifiers,
                target: &mut target,
            },
            &behavior,
        )
        .unwrap();

        assert!(matches!(
            ops.as_slice(),
            [RuleOp::Command(BattleCommand::Card(
                CardCommand::RankUpHand(HandCardRankUp {
                    owner_uid: 10,
                    hand_index: 0,
                    ..
                })
            ))]
        ));
        assert_eq!(determinism.take_hand_rank_choice(50011, 10, &[0]), Some(0));
        let mut expected = RoundDeterminism::default();
        assert_eq!(
            determinism.lua_random_index(4),
            expected.lua_random_index(4)
        );

        let mode_one = ParsedBehavior::new(50011, "CardLevelChange", vec![1, 1, 1]);
        let mut determinism = RoundDeterminism::default();
        determinism.enqueue_hand_rank_choices([HandRankChoice {
            opcode: 50011,
            owner_uid: 10,
            hand_index: 4,
        }]);
        let mut modifiers = crate::engine::skill::action::SkillModifiers::default();
        let mut target = crate::engine::skill::target::TargetContext::default();

        let ops = Handler::emit_ops(
            BehaviorOpContext {
                source_uid: 10,
                source_team: 1,
                target_uid: 10,
                active_skill_id: 0,
                transfer_count: 1,
                event: None,
                managers: &managers,
                pool: &pool,
                determinism: &mut determinism,
                modifiers: &mut modifiers,
                target: &mut target,
            },
            &mode_one,
        )
        .unwrap();

        assert!(matches!(
            ops.as_slice(),
            [RuleOp::Command(BattleCommand::Card(
                CardCommand::RankUpHand(HandCardRankUp {
                    owner_uid: 10,
                    hand_index: 4,
                    ..
                })
            ))]
        ));
    }

    #[test]
    fn card_level_change_rejects_unsupported_mode_three_variants() {
        for args in [
            vec![3, 0, 1],
            vec![3, 2, 1],
            vec![3, 1, 0],
            vec![3, 1, 2],
            vec![2, 1, 1],
            vec![3, 1],
            vec![3, 1, 1, 1],
        ] {
            let behavior = ParsedBehavior::new(50011, "CardLevelChange", args);
            assert!(!supports_card_level_change(&behavior));
            assert!(!crate::engine::skill::behavior::is_supported(&behavior));
        }
    }

    #[test]
    fn deck_top_rank_correct_selects_absolute_spellbox_positions() {
        use sonettobuf::{CardInfo, Fight, FightEntityInfo, FightTeam};

        crate::test_support::init_config();
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![
                    FightEntityInfo {
                        uid: Some(10),
                        team_type: Some(1),
                        current_hp: Some(100),
                        skill_group1: vec![30650211, 30650212, 30650213],
                        ..Default::default()
                    },
                    FightEntityInfo {
                        uid: Some(20),
                        team_type: Some(1),
                        current_hp: Some(100),
                        skill_group1: vec![30870121, 30870122, 30870123],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut managers = crate::engine::manager::BattleManagers::seeded(&fight);
        managers
            .execute_card(CardCommand::Setup(
                crate::engine::manager::card::CardSetup {
                    hand: Vec::new(),
                    draw_pile: vec![
                        CardInfo {
                            uid: Some(10),
                            skill_id: Some(30650211),
                            ..Default::default()
                        },
                        CardInfo {
                            uid: Some(20),
                            skill_id: Some(30870121),
                            ..Default::default()
                        },
                        CardInfo {
                            uid: Some(10),
                            skill_id: Some(30650211),
                            ..Default::default()
                        },
                        CardInfo {
                            uid: Some(20),
                            skill_id: Some(30870121),
                            ..Default::default()
                        },
                    ],
                    deck_num: 4,
                },
            ))
            .unwrap();
        let pool = crate::engine::skill::target::TargetPool::from_fight(&fight);
        let behavior = ParsedBehavior::new(60116, "CardDeckTopRankCorrect", vec![2, 3, 1]);
        let mut determinism = crate::engine::runtime::determinism::RoundDeterminism::default();
        let mut modifiers = crate::engine::skill::action::SkillModifiers::default();
        let mut target = crate::engine::skill::target::TargetContext::default();

        let ops = Handler::emit_ops(
            BehaviorOpContext {
                source_uid: 10,
                source_team: 1,
                target_uid: 20,
                active_skill_id: 0,
                transfer_count: 1,
                event: None,
                managers: &managers,
                pool: &pool,
                determinism: &mut determinism,
                modifiers: &mut modifiers,
                target: &mut target,
            },
            &behavior,
        )
        .unwrap();

        assert!(matches!(
            ops.as_slice(),
            [RuleOp::Command(BattleCommand::Card(
                CardCommand::RankUpDeckRange(crate::engine::manager::card::CardDeckRankUpRange {
                    from: 2,
                    to: 3,
                    rank_delta: 1,
                    ..
                })
            ))]
        ));
    }

    #[test]
    fn deck_top_rank_correct_accepts_only_observed_argument_shape() {
        for args in [vec![1, 1, 1], vec![2, 3, 1], vec![4, 4, 1]] {
            let behavior = ParsedBehavior::new(60116, "CardDeckTopRankCorrect", args);
            assert!(supports_deck_top_rank_correct(&behavior));
            assert!(crate::engine::skill::behavior::is_supported(&behavior));
        }
        for args in [
            vec![0, 1, 1],
            vec![1, 2, 1],
            vec![2, 2, 1],
            vec![3, 3, 1],
            vec![3, 2, 1],
            vec![1, 1, 0],
            vec![1, 1, 2],
            vec![1, 1],
            vec![1, 1, 1, 1],
        ] {
            let behavior = ParsedBehavior::new(60116, "CardDeckTopRankCorrect", args);
            assert!(!supports_deck_top_rank_correct(&behavior));
            assert!(!crate::engine::skill::behavior::is_supported(&behavior));
        }
    }

    #[test]
    fn butterfly_records_basic_incantations_by_effect_tag() {
        crate::test_support::init_config();
        let catalog = crate::catalog::BattleCatalog::new(crate::test_support::game_data());
        let feature = crate::engine::manager::buff::ActiveBuffFeature {
            owner_uid: 10,
            source_uid: 10,
            buff_uid: 20,
            buff_id: 235002,
            amount: 1,
            team_type: 1,
            owner_alive: true,
            act_type: "ButterflyRecordSkill".to_owned(),
            effect_time: 105,
            effect_condition: 0,
            raw: "1104#3#10010#1,2,3,4,5,6,9,13".to_owned(),
            values: vec![1104, 3, 10010, 1, 2, 3, 4, 5, 6, 9, 13],
        };

        assert_eq!(
            crate::engine::skill::effect::catalog::configured_skill_type(31390111),
            0
        );
        assert_eq!(
            crate::engine::skill::effect::catalog::configured_effect_tag(31390111),
            3
        );
        assert!(allows_recorded_skill(catalog, &feature, 31390111));
        assert!(allows_recorded_skill(catalog, &feature, 31390121));
        assert!(!allows_recorded_skill(catalog, &feature, 31390131));
    }

    #[test]
    fn lorentz_card_rank_counts_other_normal_cards_but_not_ultimates() {
        use crate::engine::{
            manager::{BattleManagers, card::{CardPlay, CardSetup}},
            runtime::determinism::RoundDeterminism,
            skill::{action::SkillModifiers, behavior::BehaviorOpContext, target::{TargetContext, TargetPool}},
        };
        use sonettobuf::{CardInfo, Fight, FightEntityInfo, FightTeam};

        crate::test_support::init_config();
        for (include_normal, expected) in [(false, 0), (true, 1)] {
            let fight = Fight {
                attacker: Some(FightTeam { entitys: vec![
                    FightEntityInfo { uid: Some(10), model_id: Some(3139), team_type: Some(1),
                        current_hp: Some(100), ex_skill: Some(31390131), skill_group2: vec![31390121],
                        ..Default::default() },
                    FightEntityInfo { uid: Some(11), model_id: Some(3134), team_type: Some(1),
                        current_hp: Some(100), skill_group2: vec![31340121], ..Default::default() },
                ], ..Default::default() }), ..Default::default()
            };
            let pool = TargetPool::from_fight(&fight);
            let mut managers = BattleManagers::seeded(&fight);
            let mut hand = vec![
                CardInfo { uid: Some(10), skill_id: Some(31390121), ..Default::default() },
                CardInfo { uid: Some(10), skill_id: Some(31390131), ..Default::default() },
            ];
            if include_normal {
                hand.push(CardInfo { uid: Some(11), skill_id: Some(31340121), ..Default::default() });
            }
            let count = hand.len();
            managers.execute_card(CardCommand::Setup(CardSetup { hand, draw_pile: vec![], deck_num: 0 })).unwrap();
            for _ in 0..count {
                managers.execute_card(CardCommand::Play(CardPlay {
                    origin: crate::engine::manager::card::CARD_PLAY_ORIGIN,
                    hand_index: 0, target_uid: None, chosen_skill_id: None, choice: None, recorded_skill: None,
                })).unwrap();
            }
            let behavior = ParsedBehavior::new(60281, "AddCardRankByEffectTag", vec![4, 2]);
            let mut random = RoundDeterminism::default();
            let mut modifiers = SkillModifiers::default();
            let mut target = TargetContext::default();
            let ops = Handler::emit_ops(BehaviorOpContext {
                source_uid: 10, source_team: 1, target_uid: 10, active_skill_id: 31390141,
                transfer_count: 1, event: None, managers: &managers, pool: &pool,
                determinism: &mut random, modifiers: &mut modifiers, target: &mut target,
            }, &behavior).unwrap();
            if expected == 0 {
                assert!(ops.is_empty(), "the ultimate must not count as another ordinary card");
            } else {
                assert!(matches!(ops.as_slice(),
                    [RuleOp::Command(BattleCommand::Card(CardCommand::RankUpQueuedCards { upgrades, .. }))]
                        if upgrades.len() == 1 && upgrades[0].levels == expected));
            }
        }
    }

    #[test]
    fn butterfly_records_the_queue_validated_skill_after_hand_removal() {
        use sonettobuf::{BuffInfo, Fight, FightEntityInfo, FightTeam};

        crate::test_support::init_config();
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(10),
                    team_type: Some(1),
                    current_hp: Some(100),
                    buffs: vec![BuffInfo {
                        uid: Some(20),
                        buff_id: Some(235002),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let managers = crate::engine::manager::BattleManagers::seeded(&fight);
        let pool = crate::engine::skill::target::TargetPool::from_fight(&fight);
        let behavior = ParsedBehavior::from_spec(
            crate::engine::skill::behavior::classify::BehaviorSpec::new(
                60283,
                "BufferflyRecordSkill",
            ),
            Vec::new(),
            Vec::new(),
        );
        let mut determinism = crate::engine::runtime::determinism::RoundDeterminism::default();
        let mut modifiers = crate::engine::skill::action::SkillModifiers::default();
        let mut target = crate::engine::skill::target::TargetContext {
            recorded_skill_id: 31390111,
            recorded_skill_source_uid: 10,
            ..Default::default()
        };

        let ops = Handler::emit_ops(
            BehaviorOpContext {
                source_uid: 10,
                source_team: 1,
                target_uid: 10,
                active_skill_id: 31390131,
                transfer_count: 1,
                event: None,
                managers: &managers,
                pool: &pool,
                determinism: &mut determinism,
                modifiers: &mut modifiers,
                target: &mut target,
            },
            &behavior,
        )
        .unwrap();

        assert!(matches!(
            ops.as_slice(),
            [RuleOp::Command(BattleCommand::Buff(BuffCommand::SetState(state)))]
                if state.act_info.as_ref().and_then(|info| info.first())
                    .and_then(|info| info.str_param.as_deref()) == Some("3,31390111")
                    && state.act_info.as_ref().unwrap()[0].param == [1, 2, 3, 4, 5, 6, 9, 13]
        ));
    }
}
