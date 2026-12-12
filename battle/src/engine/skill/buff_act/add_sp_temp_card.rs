use crate::engine::{
    event::{kind::EventKind, payload::BattleEvent},
    manager::{
        buff::{ActiveBuffFeature, BuffCommand, BuffConsume, BuffRemove, BuffRemoveSelector, BuffSelector, DepletedBuff},
        card::{CardAddTemporary, CardCommand, CardEnchantHand, EnchantedType, TemporaryCardKind},
    },
    skill::{
        rule::output::{BattleCommand, RuleOp},
        subscriber::BuffActSubscriber,
        target::TargetPool,
    },
};

use super::{is_kind, registry::BuffActKind};

pub fn skill_id(feature: &ActiveBuffFeature) -> Option<i32> {
    if !is_kind(feature, BuffActKind::AddSpTempCard) {
        return None;
    }
    let [_, skill_id, ..] = feature.values.as_slice() else {
        return None;
    };
    (*skill_id > 0).then_some(*skill_id)
}

pub fn rule_op(feature: &ActiveBuffFeature, target_uid: i64, reserve_id: i64) -> Option<RuleOp> {
    Some(RuleOp::Command(BattleCommand::Card(
        CardCommand::AddTemporary(CardAddTemporary {
            origin: super::feature_command_origin(feature)?,
            target_uid,
            skill_id: skill_id(feature)?,
            hero_id: None,
            reserve_id,
            team_type: feature.team_type,
            kind: TemporaryCardKind::ConfiguredSkill,
        }),
    )))
}

pub fn subscriber_rule_ops(
    subscriber: &BuffActSubscriber,
    event: &BattleEvent,
    reserve_id: i64,
) -> Option<Vec<super::BuffActRuleOp>> {
    if !super::subscriber_is_kind(subscriber, BuffActKind::AddSpTempCard)
        || !matches!(event, BattleEvent::Kind(EventKind::RoundStartCard))
    {
        return None;
    }
    let [skill_id, ..] = subscriber.args.as_slice() else {
        return None;
    };
    if *skill_id <= 0 || reserve_id <= 0 {
        return None;
    }
    temporary_card_rule_ops(
        subscriber,
        *skill_id,
        None,
        reserve_id,
        TemporaryCardKind::ConfiguredSkill,
        subscriber.amount,
    )
}

pub fn supports_fixed_precast(args: &[i32]) -> bool {
    matches!(args, [skill, 1] if *skill > 0)
}

pub fn supports_missing_precast(args: &[i32]) -> bool {
    matches!(args, [skill, 1, first, second, third]
        if *skill == *first && *first > 0 && *second > 0 && *third > 0)
}

pub fn preparation_rule_ops(
    context: &mut super::registry::RuntimeContext<'_>,
) -> Option<Vec<super::BuffActRuleOp>> {
    let subscriber = context.subscriber;
    if !matches!(context.event?, BattleEvent::Kind(EventKind::RoundStartCard)) {
        return None;
    }
    if !subscriber.owner_alive || subscriber.team_type != 1 {
        return Some(Vec::new());
    }
    let [skill, 1, ranks @ ..] = subscriber.args.as_slice() else {
        return None;
    };
    let owner = context.pool.entity(subscriber.owner_uid)?;
    let count = match super::subscriber_kind(subscriber)? {
        BuffActKind::CreateTempCard if supports_fixed_precast(&subscriber.args) => {
            let catalog = context.pool.catalog();
            let buffs = &catalog.game_data().skill_buff;
            let family = buffs.get(subscriber.buff_id)?.type_id;
            // Spathodea and Marcus can each prepare only one card. Multiple
            // tiers can coexist as distinct buff IDs, so retain the highest.
            if matches!(family, 4150004 | 30650103) {
                let chosen = context
                    .managers
                    .buff
                    .active_features_of_kind_matching(
                        &context.managers.hp,
                        BuffActKind::CreateTempCard,
                        |uid| uid == subscriber.owner_uid,
                    )
                    .into_iter()
                    .filter(|feature| {
                        buffs
                            .get(feature.buff_id)
                            .is_some_and(|row| row.type_id == family)
                    })
                    .max_by_key(|feature| {
                        (catalog.skill_rank(feature.values[1]), feature.buff_uid)
                    });
                if chosen?.buff_uid != subscriber.buff_uid {
                    return Some(Vec::new());
                }
                1
            } else {
                subscriber.amount
            }
        }
        BuffActKind::AddCardByNoCard if supports_missing_precast(&subscriber.args) => {
            if context.managers.card.hand().iter().any(|card| {
                card.uid == Some(subscriber.owner_uid)
                    && card.skill_id.is_some_and(|id| ranks.contains(&id))
            }) {
                return Some(Vec::new());
            }
            1
        }
        _ => return None,
    };
    // Stage 106 expires the preparation after all of its stage 105 features
    // have run, including Windsong's optional second incantation.
    let add = CardAddTemporary {
        origin: super::command_origin(subscriber)?,
        target_uid: owner.uid,
        skill_id: *skill,
        hero_id: Some(owner.model_id),
        reserve_id: i64::from(owner.model_id),
        team_type: subscriber.team_type,
        kind: TemporaryCardKind::HeroSkill,
    };
    Some(
        (0..count)
            .map(|_| {
                super::BuffActRuleOp::subscriber_from_owner(RuleOp::Command(BattleCommand::Card(
                    CardCommand::AddTemporary(add),
                )))
            })
            .collect(),
    )
}

pub fn supports_hero_skill(args: &[i32]) -> bool {
    matches!(args, [group, rank, 1] if matches!(group, 0 | 1 | 2) && (1..=3).contains(rank))
}

pub fn supports_enchanted_hero_skill(args: &[i32]) -> bool {
    matches!(args, [group, rank, 1, enchant, 1] if matches!(group, 1 | 2)
        && (1..=3).contains(rank) && EnchantedType::try_from(*enchant).is_ok())
}

pub fn enchanted_hero_skill_rule_ops(
    managers: &crate::engine::manager::BattleManagers,
    pool: &TargetPool,
    subscriber: &BuffActSubscriber,
    event: &BattleEvent,
) -> Option<Vec<super::BuffActRuleOp>> {
    if !super::subscriber_is_kind(subscriber, BuffActKind::AddTempEnchantCard)
        || !matches!(event, BattleEvent::Kind(EventKind::RoundStartCard))
        || !supports_enchanted_hero_skill(&subscriber.args)
    {
        return None;
    }
    let [group, rank, _, enchant, duration] = subscriber.args.as_slice() else {
        return None;
    };
    let owner = pool.entity(subscriber.owner_uid)?;
    let skills = if *group == 1 {
        &owner.skill_group1
    } else {
        &owner.skill_group2
    };
    let skill_id = skills
        .iter()
        .copied()
        .find(|id| pool.catalog().skill_rank(*id) == *rank)?;
    let origin = super::command_origin(subscriber)?;
    let index = managers.card.hand().len();
    Some(vec![
        super::BuffActRuleOp::subscriber_from_owner(RuleOp::Command(BattleCommand::Card(
            CardCommand::AddTemporary(CardAddTemporary {
                origin,
                target_uid: subscriber.owner_uid,
                skill_id,
                hero_id: None,
                reserve_id: i64::from(owner.model_id),
                team_type: subscriber.team_type,
                kind: TemporaryCardKind::HeroSkill,
            }),
        ))),
        super::BuffActRuleOp::subscriber_from_owner(RuleOp::Command(BattleCommand::Card(
            CardCommand::EnchantHand(CardEnchantHand {
                origin,
                indices: vec![index],
                enchant: EnchantedType::try_from(*enchant).ok()?,
                duration: *duration,
                team_type: subscriber.team_type,
            }),
        ))),
    ])
}

pub fn supports_configured_skill3(args: &[i32]) -> bool {
    matches!(args, [skill_id, 1] if *skill_id > 0)
}

pub fn supports_cold_saturday_round_end(args: &[i32]) -> bool {
    matches!(args, [skill, amount] if *skill > 0 && *amount > 0 && *amount <= 8)
}

pub fn cold_saturday_round_end(
    subscriber: &BuffActSubscriber, event: &BattleEvent, hero_id: i32,
) -> Option<Vec<super::BuffActRuleOp>> {
    if !super::subscriber_is_kind(subscriber, BuffActKind::AddSelfSkill3Card)
        || !matches!(event, BattleEvent::Kind(EventKind::RoundEnd))
        || !supports_cold_saturday_round_end(&subscriber.args) { return None; }
    temporary_card_rule_ops(subscriber, subscriber.args[0], Some(hero_id), 0,
        TemporaryCardKind::ConfiguredSkill3, subscriber.args[1].saturating_mul(subscriber.amount.max(1)))
}

pub fn supports_cold_saturday_round_start(args: &[i32]) -> bool {
    matches!(args, [buff, amount, skill] if *buff > 0 && *amount > 0 && *skill > 0)
}

pub fn cold_saturday_round_start(
    managers: &crate::engine::manager::BattleManagers,
    subscriber: &BuffActSubscriber, event: &BattleEvent, hero_id: i32,
) -> Option<Vec<super::BuffActRuleOp>> {
    if !super::subscriber_is_kind(subscriber, BuffActKind::ConsumeBuffAddSelfSkill3Card)
        || !matches!(event, BattleEvent::Kind(EventKind::RoundStartCard))
        || !supports_cold_saturday_round_start(&subscriber.args) { return None; }
    let [buff_id, cost, skill_id] = subscriber.args.as_slice() else { return None; };
    let available = managers.buff.buff_id_or_type_amount(subscriber.owner_uid, *buff_id);
    let count = (available / *cost).min(subscriber.amount.max(1));
    if count <= 0 { return Some(Vec::new()); }
    let origin = super::command_origin(subscriber)?;
    let mut ops = vec![super::BuffActRuleOp::subscriber_from_owner(RuleOp::Command(
        BattleCommand::Buff(BuffCommand::Consume(BuffConsume { origin,
            target_uid: subscriber.owner_uid, selector: BuffSelector::IdOrType(*buff_id),
            amount: count * *cost, depleted: DepletedBuff::Remove,
        }))))];
    for _ in 0..count {
        ops.push(super::BuffActRuleOp::subscriber_from_owner(RuleOp::Command(BattleCommand::Card(
            CardCommand::AddTemporary(CardAddTemporary { origin, target_uid: subscriber.owner_uid,
                skill_id: *skill_id, hero_id: Some(hero_id), reserve_id: 0,
                team_type: subscriber.team_type, kind: TemporaryCardKind::ConfiguredSkill3,
            })))));
    }
    Some(ops)
}

pub fn configured_skill3_subscriber_rule_ops(
    subscriber: &BuffActSubscriber,
    event: &BattleEvent,
    hero_id: i32,
) -> Option<Vec<super::BuffActRuleOp>> {
    if !super::subscriber_is_kind(subscriber, BuffActKind::CreateTempSkill3Card)
        || !matches!(event, BattleEvent::Kind(EventKind::RoundStartCard))
        || !supports_configured_skill3(&subscriber.args)
    {
        return None;
    }
    temporary_card_rule_ops(
        subscriber,
        subscriber.args[0],
        Some(hero_id),
        0,
        TemporaryCardKind::ConfiguredSkill3,
        1,
    )
}

pub fn hero_skill_subscriber_rule_ops(
    pool: &TargetPool,
    subscriber: &BuffActSubscriber,
    event: &BattleEvent,
    determinism: &mut crate::engine::runtime::determinism::RoundDeterminism,
) -> Option<Vec<super::BuffActRuleOp>> {
    if !super::subscriber_is_kind(subscriber, BuffActKind::CreateHeroTempCards)
        || !matches!(event, BattleEvent::Kind(EventKind::RoundStartCard))
        || !supports_hero_skill(&subscriber.args)
    {
        return None;
    }
    let [group, rank, 1] = subscriber.args.as_slice() else {
        return None;
    };
    let owner = pool.entity(subscriber.owner_uid)?;
    let candidates = [(1, &owner.skill_group1), (2, &owner.skill_group2)]
        .into_iter()
        .filter(|(id, _)| *group == 0 || *id == *group)
        .filter_map(|(_, skills)| {
            skills
                .iter()
                .copied()
                .find(|id| pool.catalog().skill_rank(*id) == *rank)
        })
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        return None;
    }
    let mut result = Vec::new();
    let mut removal = None;
    // Preserve the existing fixed-group route; only the newly supported
    // random-group anticipation expands its stack count here.
    let count = if *group == 0 {
        subscriber.amount.max(0)
    } else {
        1
    };
    for _ in 0..count {
        let index = if *group == 0 {
            determinism.lua_random_index(candidates.len())?
        } else {
            0
        };
        let mut ops = temporary_card_rule_ops(
            subscriber,
            candidates[index],
            None,
            i64::from(owner.model_id),
            TemporaryCardKind::HeroSkill,
            1,
        )?;
        removal = ops.pop();
        result.extend(ops);
    }
    result.push(removal?);
    Some(result)
}

fn temporary_card_rule_ops(
    subscriber: &BuffActSubscriber,
    skill_id: i32,
    hero_id: Option<i32>,
    reserve_id: i64,
    kind: TemporaryCardKind,
    count: i32,
) -> Option<Vec<super::BuffActRuleOp>> {
    let origin = super::command_origin(subscriber)?;
    let count = usize::try_from(count).ok().filter(|count| *count > 0)?;
    let mut ops = Vec::with_capacity(count + 1);
    ops.extend((0..count).map(|_| {
        super::BuffActRuleOp::subscriber_from_owner(RuleOp::Command(BattleCommand::Card(
            CardCommand::AddTemporary(CardAddTemporary {
                origin,
                target_uid: subscriber.owner_uid,
                skill_id,
                hero_id,
                reserve_id,
                team_type: subscriber.team_type,
                kind,
            }),
        )))
    }));
    ops.push(super::BuffActRuleOp::separate_independent_command(
        RuleOp::Command(BattleCommand::Buff(BuffCommand::RemoveAfterTrigger(
            BuffRemove {
                origin,
                target_uid: subscriber.owner_uid,
                selector: BuffRemoveSelector::Uid(subscriber.buff_uid),
            },
        ))),
    ));
    Some(ops)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        engine::{event::subscription::SubscriptionKey, skill::rule::DefinitionKey},
        test_support::init_config,
    };
    use sonettobuf::{Fight, FightEntityInfo, FightTeam};

    #[test]
    fn preparation_uses_the_configured_card_layers_and_expires_once() {
        use crate::engine::{
            manager::{BattleManagers, card::CardManager},
            runtime::{determinism::RoundDeterminism, drain},
            skill::{effect::SkillEffectCatalog, target::TargetContext},
        };
        use sonettobuf::{BuffInfo, CardInfo};
        init_config();
        for (hero_id, buff_id, layers, held, skill_id, copies, extra) in [
            (3073, 4150036, 1, 0, 30730112, 1, 0),
            (3073, 30730249, 1, 0, 30730229, 1, 0),
            (3065, 30650103, 1, 0, 30650111, 1, 0),
            (3065, 30650206, 1, 0, 30650212, 1, 0),
            (3095, 309501111, 1, 0, 309501121, 1, 0),
            (3151, 31510123, 2, 0, 31510113, 2, 0),
            (3077, 30770121, 3, 0, 30770111, 3, 30770121),
            (3077, 30770121, 2, 30770123, 30770111, 2, 0),
            (3077, 307701243, 2, 307701623, 307701173, 2, 0),
            (3077, 307701243, 2, 0, 307701173, 2, 307701613),
        ] {
            let mut fight = Fight {
                version: Some(7),
                attacker: Some(FightTeam {
                    entitys: vec![FightEntityInfo {
                        uid: Some(10),
                        model_id: Some(hero_id),
                        team_type: Some(1),
                        position: Some(1),
                        current_hp: Some(1000),
                        buffs: vec![BuffInfo {
                            uid: Some(20),
                            buff_id: Some(buff_id),
                            from_uid: Some(10),
                            layer: Some(layers),
                            duration: Some(1),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                ..Default::default()
            };
            if buff_id == 4150036 {
                // The lower tier must not add a second card or replace the higher one.
                fight.attacker.as_mut().unwrap().entitys[0]
                    .buffs
                    .push(BuffInfo {
                        uid: Some(21),
                        buff_id: Some(4150004),
                        from_uid: Some(10),
                        duration: Some(1),
                        ..Default::default()
                    });
            }
            let pool = TargetPool::from_fight(&fight);
            let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
            let mut managers = BattleManagers::seeded(&fight);
            if held != 0 {
                managers.card = CardManager::new(vec![CardInfo {
                    uid: Some(10),
                    skill_id: Some(held),
                    ..Default::default()
                }]);
            }
            for current_round in [2, 3] {
                drain::run_round_start_card_event(
                    &mut managers,
                    &pool,
                    &catalog,
                    &mut RoundDeterminism::with_seed(42),
                    TargetContext {
                        current_round,
                        ..Default::default()
                    },
                    &[10],
                )
                .unwrap();
                let mut expected = Vec::new();
                if current_round == 2 {
                    expected.resize(copies, skill_id);
                    if extra != 0 {
                        expected.push(extra);
                    }
                }
                let actual = managers
                    .card
                    .hand()
                    .iter()
                    .filter(|card| card.temp_card == Some(true))
                    .map(|card| {
                        assert_eq!(card.uid, Some(10));
                        assert_eq!(card.hero_id, Some(hero_id));
                        card.skill_id.unwrap()
                    })
                    .collect::<Vec<_>>();
                assert_eq!(
                    actual, expected,
                    "buff {buff_id} held {held}, round {current_round}"
                );
                assert_eq!(managers.buff.buff_id_amount(10, buff_id), 0);
                managers
                    .execute_card(CardCommand::ExpireTemporary {
                        origin: crate::engine::manager::card::CARD_PLAY_ORIGIN,
                    })
                    .unwrap();
                assert_eq!(managers.card.hand().len(), usize::from(held != 0));
            }
        }
    }

    #[test]
    fn windsong_preparation_from_real_attack_deals_next_round_only() {
        use crate::engine::{
            manager::BattleManagers,
            runtime::{determinism::RoundDeterminism, drain},
            skill::{
                action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
                effect::SkillEffectCatalog,
                target::TargetContext,
            },
        };
        use sonettobuf::HeroAttribute;
        init_config();
        let entity = |uid, team_type| FightEntityInfo {
            uid: Some(uid),
            team_type: Some(team_type),
            position: Some(1),
            current_hp: Some(100_000),
            attr: Some(HeroAttribute {
                attack: Some(1_000),
                hp: Some(100_000),
                ..Default::default()
            }),
            ..Default::default()
        };
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    model_id: Some(3077),
                    entity_type: Some(1),
                    skill_group1: vec![30770111, 30770112, 30770113],
                    skill_group2: vec![30770121, 30770122, 30770123],
                    ..entity(10, 1)
                }],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![entity(-1, 2)],
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut managers = BattleManagers::seeded(&fight);
        let pool = TargetPool::from_fight(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut random = RoundDeterminism::with_seed(42);
        let mut action = SkillInvocation::from(SkillRequest {
            source_uid: 10,
            skill_id: 30770123,
        });
        action.mode = SkillExecutionMode::Active;
        action.target = SkillTarget::Explicit(-1);
        drain::run_action(
            &mut managers,
            &pool,
            &catalog,
            &mut random,
            TargetContext {
                current_round: 1,
                ..Default::default()
            },
            [],
            action,
        )
        .unwrap();
        assert!(managers.card.hand().is_empty());
        assert_eq!(managers.buff.buff_id_amount(10, 30770121), 3);
        drain::run_round_start_card_event(
            &mut managers,
            &pool,
            &catalog,
            &mut random,
            TargetContext {
                current_round: 2,
                ..Default::default()
            },
            &[10],
        )
        .unwrap();
        let cards = managers
            .card
            .hand()
            .iter()
            .filter_map(|card| card.skill_id)
            .collect::<Vec<_>>();
        assert_eq!(cards, [30770111, 30770111, 30770111, 30770121]);
    }

    #[test]
    fn exact_feature_emits_a_configured_temporary_card_command() {
        let feature = ActiveBuffFeature {
            owner_uid: 10,
            source_uid: 10,
            buff_uid: 20,
            buff_id: 30,
            amount: 1,
            team_type: 1,
            owner_alive: true,
            act_type: "AddSpTempCard".to_owned(),
            effect_time: 0,
            effect_condition: 0,
            raw: "815#999".to_owned(),
            values: vec![815, 999],
        };

        assert!(matches!(
            rule_op(&feature, 10, 40),
            Some(RuleOp::Command(BattleCommand::Card(
                CardCommand::AddTemporary(CardAddTemporary {
                    target_uid: 10,
                    skill_id: 999,
                    reserve_id: 40,
                    team_type: 1,
                    ..
                })
            )))
        ));
    }

    #[test]
    fn round_start_card_adds_one_card_per_layer_before_consuming_the_buff() {
        let subscriber = BuffActSubscriber {
            owner_uid: 10,
            source_uid: 10,
            buff_uid: 20,
            buff_id: 30,
            team_type: 1,
            owner_alive: true,
            amount: 2,
            key: SubscriptionKey::new(
                EventKind::RoundStartCard,
                DefinitionKey::new(815, "AddSpTempCard"),
            ),
            act_type: "AddSpTempCard".to_owned(),
            effect_time: 105,
            effect_condition: 0,
            args: vec![999],
            raw: "815#999".to_owned(),
        };

        let ops = subscriber_rule_ops(
            &subscriber,
            &BattleEvent::Kind(EventKind::RoundStartCard),
            3114,
        )
        .unwrap();

        assert!(matches!(
            &ops[0].op,
            RuleOp::Command(BattleCommand::Card(CardCommand::AddTemporary(add)))
                if add.skill_id == 999 && add.target_uid == 10 && add.reserve_id == 3114
        ));
        assert!(matches!(
            &ops[1].op,
            RuleOp::Command(BattleCommand::Card(CardCommand::AddTemporary(add)))
                if add.skill_id == 999 && add.target_uid == 10 && add.reserve_id == 3114
        ));
        assert!(matches!(
            &ops[2].op,
            RuleOp::Command(BattleCommand::Buff(BuffCommand::RemoveAfterTrigger(remove)))
                if remove.target_uid == 10
                    && remove.selector == BuffRemoveSelector::Uid(20)
        ));
        assert_eq!(
            ops[0].scope,
            super::super::BuffActFrameScope::SubscriberFrame
        );
        assert_eq!(ops[0].source, super::super::BuffActFrameSource::Owner);
        assert_eq!(ops[1].source, super::super::BuffActFrameSource::Owner);
        assert!(!ops[2].group_with_siblings);
        assert_eq!(ops[2].frame_owner, super::super::BuffActFrameOwner::Command);
    }

    #[test]
    fn hero_card_group_and_rank_select_the_captured_precast() {
        init_config();
        let pool = TargetPool::from_fight(&Fight {
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(10),
                    model_id: Some(3070),
                    skill_group1: vec![307001172, 307001182, 307001192],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        });
        let subscriber = BuffActSubscriber {
            owner_uid: 10,
            source_uid: 10,
            buff_uid: 20,
            buff_id: 307002612,
            team_type: 1,
            owner_alive: true,
            amount: 1,
            key: SubscriptionKey::new(
                EventKind::RoundStartCard,
                DefinitionKey::new(739, "CreateHeroTempCards"),
            ),
            act_type: "CreateHeroTempCards".to_owned(),
            effect_time: 105,
            effect_condition: 0,
            args: vec![1, 2, 1],
            raw: "739#1#2#1".to_owned(),
        };

        let ops = hero_skill_subscriber_rule_ops(
            &pool,
            &subscriber,
            &BattleEvent::Kind(EventKind::RoundStartCard),
            &mut crate::engine::runtime::determinism::RoundDeterminism::with_seed(42),
        )
        .unwrap();

        assert!(matches!(
            &ops[0].op,
            RuleOp::Command(BattleCommand::Card(CardCommand::AddTemporary(add)))
                if add.skill_id == 307001182
                    && add.target_uid == 10
                    && add.reserve_id == 3070
        ));
        assert!(supports_hero_skill(&[0, 2, 1]));
        assert!(!supports_hero_skill(&[1, 2, 2]));
    }

    #[test]
    fn ramona_enchanted_temporary_card_targets_the_generated_card() {
        init_config();
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(10),
                    model_id: Some(3142),
                    team_type: Some(1),
                    current_hp: Some(100),
                    skill_group2: vec![31420121, 31420122, 31420123],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut managers = crate::engine::manager::BattleManagers::seeded(&fight);
        managers
            .execute_card(CardCommand::Setup(
                crate::engine::manager::card::CardSetup {
                    hand: vec![sonettobuf::CardInfo {
                        uid: Some(10),
                        skill_id: Some(31420121),
                        ..Default::default()
                    }],
                    draw_pile: Vec::new(),
                    deck_num: 0,
                },
            ))
            .unwrap();
        let subscriber = BuffActSubscriber {
            owner_uid: 10,
            source_uid: 10,
            buff_uid: 20,
            buff_id: 31423004,
            team_type: 1,
            owner_alive: true,
            amount: 1,
            key: SubscriptionKey::new(
                EventKind::RoundStartCard,
                DefinitionKey::new(1106, "AddTempEnchantCard"),
            ),
            act_type: "AddTempEnchantCard".to_owned(),
            effect_time: 105,
            effect_condition: 0,
            args: vec![2, 3, 1, 10011, 1],
            raw: "1106#2#3#1#10011#1".to_owned(),
        };
        let ops = enchanted_hero_skill_rule_ops(
            &managers,
            &pool,
            &subscriber,
            &BattleEvent::Kind(EventKind::RoundStartCard),
        )
        .unwrap();
        assert_eq!(ops.len(), 2);
        for op in ops {
            let RuleOp::Command(BattleCommand::Card(command)) = op.op else {
                panic!("expected card command")
            };
            managers.execute_card(command).unwrap();
        }
        let hand = managers.card.hand();
        assert!(hand[0].enchants.is_empty());
        assert_eq!(hand[1].skill_id, Some(31420123));
        assert_eq!(hand[1].uid, Some(10));
        assert_eq!(hand[1].temp_card, Some(true));
        assert!(
            hand[1]
                .enchants
                .iter()
                .any(|item| item.enchant_id == Some(10011) && item.duration == Some(1))
        );
    }

    #[test]
    fn configured_skill3_card_uses_the_hero_temporary_lane_and_consumes_its_carrier() {
        let subscriber = BuffActSubscriber {
            owner_uid: 237352626,
            source_uid: 237352626,
            buff_uid: 1622,
            buff_id: 312451467,
            team_type: 1,
            owner_alive: true,
            amount: 1,
            key: SubscriptionKey::new(
                EventKind::RoundStartCard,
                DefinitionKey::new(10015, "CreateTempSkill3Card"),
            ),
            act_type: "CreateTempSkill3Card".to_owned(),
            effect_time: 105,
            effect_condition: 0,
            args: vec![312451036, 1],
            raw: "10015#312451036#1".to_owned(),
        };

        let ops = configured_skill3_subscriber_rule_ops(
            &subscriber,
            &BattleEvent::Kind(EventKind::RoundStartCard),
            3124,
        )
        .unwrap();

        assert!(matches!(
            &ops[0].op,
            RuleOp::Command(BattleCommand::Card(CardCommand::AddTemporary(add)))
                if add.target_uid == 237352626
                    && add.skill_id == 312451036
                    && add.hero_id == Some(3124)
                    && add.reserve_id == 0
                    && add.team_type == 1
                    && add.kind == TemporaryCardKind::ConfiguredSkill3
        ));
        assert!(matches!(
            &ops[1].op,
            RuleOp::Command(BattleCommand::Buff(BuffCommand::RemoveAfterTrigger(remove)))
                if remove.target_uid == 237352626
                    && remove.selector == BuffRemoveSelector::Uid(1622)
        ));
        assert!(!supports_configured_skill3(&[312451036, 2]));
        assert_eq!(ops[0].source, super::super::BuffActFrameSource::Owner);
        assert!(!ops[1].group_with_siblings);
    }
}
