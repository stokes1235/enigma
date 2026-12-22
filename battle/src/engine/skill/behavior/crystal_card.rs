use crate::engine::{
    manager::card::{CardAddCrystal, CardCommand},
    skill::{
        behavior::{BehaviorOpContext, registry::BehaviorHandler},
        effect::ParsedBehavior,
        rule::{
            RuleReferences,
            output::{BattleCommand, RuleOp},
        },
    },
};

pub(super) struct Handler;

impl BehaviorHandler for Handler {
    fn emit_ops(context: BehaviorOpContext<'_>, behavior: &ParsedBehavior) -> Option<Vec<RuleOp>> {
        let groups = candidate_groups(behavior);
        let candidates = groups.iter().flatten().copied().collect::<Vec<_>>();
        if candidates.is_empty() {
            return Some(Vec::new());
        }
        let captured = context.determinism.take_crystal_card(&candidates);
        let emanations = context.managers.emanation.counts(context.source_uid).iter().sum();
        let weights = rank_weights(behavior, emanations);
        let rank_roll = context
            .determinism
            .condition_random_roll(context.active_skill_id, behavior.spec.key.opcode);
        let crystal_roll = context
            .determinism
            .condition_random_roll(context.active_skill_id, behavior.spec.key.opcode);
        let skill_id = captured
            .as_ref()
            .and_then(|card| card.skill_id)
            .or_else(|| {
                let rank = weighted_index(&weights, rank_roll).min(groups.len().saturating_sub(1));
                let crystal = context
                    .managers
                    .emanation
                    .choose(context.source_uid, crystal_roll)?;
                groups.get(rank)?.get(crystal).copied()
            });
        let Some(skill_id) = skill_id else {
            return Some(Vec::new());
        };
        let crystal = groups
            .iter()
            .find_map(|group| group.iter().position(|candidate| *candidate == skill_id))?;
        let rank_group = groups
            .iter()
            .filter_map(|group| group.get(crystal).copied())
            .collect();
        let card = generated_card(context.managers, context.source_uid, skill_id);
        let origin = super::command_origin(behavior)?;
        Some(vec![RuleOp::Command(BattleCommand::Card(
            CardCommand::AddCrystal(CardAddCrystal {
                origin,
                card,
                rank_group,
            }),
        ))])
    }

    fn references(behavior: &ParsedBehavior) -> RuleReferences {
        RuleReferences {
            skills: candidate_groups(behavior).into_iter().flatten().collect(),
            buffs: Vec::new(),
            models: Vec::new(),
            summons: Vec::new(),
        }
    }
}

fn rank_weights(behavior: &ParsedBehavior, emanations: i32) -> Vec<i32> {
    behavior
        .raw_args
        .iter()
        .take(3)
        .map(|raw| {
            let mut values = raw.split(',');
            let base = values.next()
                .and_then(|value| value.trim().parse::<i32>().ok())
                .unwrap_or_default();
            let per_crystal = values.next()
                .and_then(|value| value.trim().parse::<i32>().ok())
                .unwrap_or_default();
            (base + per_crystal * emanations).max(0)
        })
        .collect()
}

fn weighted_index(weights: &[i32], roll: i32) -> usize {
    let total = weights.iter().sum::<i32>().max(1);
    let mut point = roll.clamp(0, 999) * total / 1000;
    for (index, weight) in weights.iter().enumerate() {
        if point < *weight {
            return index;
        }
        point -= *weight;
    }
    weights.len().saturating_sub(1)
}

fn generated_card(
    managers: &crate::engine::manager::BattleManagers,
    source_uid: i64,
    skill_id: i32,
) -> sonettobuf::CardInfo {
    crate::engine::manager::card::temp::runtime_precast_card(managers, source_uid, skill_id)
}

fn candidate_groups(behavior: &ParsedBehavior) -> Vec<Vec<i32>> {
    behavior
        .raw_args
        .iter()
        .skip(3)
        .map(|raw| {
            raw.split(',')
                .filter_map(|value| value.trim().parse().ok())
                .collect()
        })
        .filter(|group: &Vec<i32>| !group.is_empty())
        .collect()
}

pub(super) fn supports_arguments(behavior: &ParsedBehavior) -> bool {
    rank_weights(behavior, 0).len() == 3 && !candidate_groups(behavior).is_empty()
}

#[cfg(test)]
mod tests {
    use sonettobuf::CardInfo;

    use super::*;
    use crate::engine::{
        manager::BattleManagers,
        runtime::determinism::RoundDeterminism,
        skill::{
            action::SkillModifiers,
            behavior::classify::BehaviorSpec,
            target::{TargetContext, TargetPool},
        },
    };

    #[test]
    fn generated_crystal_is_an_owner_bound_precast_card() {
        let card = generated_card(&crate::engine::manager::BattleManagers::default(), 10, 101);

        assert_eq!(card.uid, Some(10));
        assert_eq!(card.temp_card, Some(true));
        assert_eq!(
            card.card_type,
            Some(sonettobuf::card_info::CardType::Skill3 as i32)
        );
    }

    #[test]
    fn emanation_count_shifts_rank_probability_by_the_configured_coefficients() {
        let behavior = ParsedBehavior::from_spec(
            BehaviorSpec::new(60245, "CrystalAddCard"), Vec::new(),
            ["400,-100", "500,0", "100,100", "101,201,301", "102,202,302", "103,203,303"]
                .into_iter().map(str::to_owned).collect(),
        );
        for (count, expected) in [(0, [400, 500, 100]), (2, [200, 500, 300]),
            (3, [100, 500, 400]), (4, [0, 500, 500])] {
            let weights = rank_weights(&behavior, count);
            let mut distribution = [0; 3];
            for roll in 0..1000 {
                distribution[weighted_index(&weights, roll)] += 1;
            }
            assert_eq!(distribution, expected, "Emanations {count}");
        }
    }

    #[test]
    fn four_emanations_never_generate_a_rank_one_precast() {
        let mut managers = BattleManagers::default();
        assert!(managers.emanation.select(10, 211));
        let pool = TargetPool::default();
        let behavior = ParsedBehavior::from_spec(
            BehaviorSpec::new(60245, "CrystalAddCard"), Vec::new(),
            ["400,-100", "500,0", "100,100", "101,201,301", "102,202,302", "103,203,303"]
                .into_iter().map(str::to_owned).collect(),
        );
        for seed in 0..128 {
            let mut determinism = RoundDeterminism::with_seed(seed);
            let mut modifiers = SkillModifiers::default();
            let mut target = TargetContext::default();
            let ops = Handler::emit_ops(BehaviorOpContext {
                source_uid: 10, source_team: 1, target_uid: 10, active_skill_id: 1,
                transfer_count: 1, event: None, managers: &managers, pool: &pool,
                determinism: &mut determinism, modifiers: &mut modifiers, target: &mut target,
            }, &behavior).unwrap();
            let [RuleOp::Command(BattleCommand::Card(CardCommand::AddCrystal(add)))] = ops.as_slice()
                else { panic!("expected a crystal card") };
            assert!(![101, 201, 301].contains(&add.card.skill_id.unwrap()),
                "four Emanations reduce rank-one probability to zero, seed {seed}");
        }
    }

    #[test]
    fn crystal_card_adds_the_captured_owner_bound_card() {
        let managers = BattleManagers::default();
        let pool = TargetPool::default();
        let mut determinism = RoundDeterminism::default();
        determinism.enqueue_crystal_cards([CardInfo {
            uid: Some(999),
            skill_id: Some(102),
            temp_card: Some(false),
            card_type: Some(123),
            ..Default::default()
        }]);
        let mut modifiers = SkillModifiers::default();
        let mut target = TargetContext::default();
        let behavior = ParsedBehavior::from_spec(
            BehaviorSpec::new(60245, "CrystalAddCard"),
            Vec::new(),
            vec![
                "400,-100".into(),
                "500,0".into(),
                "100,100".into(),
                "101,201".into(),
                "102,202".into(),
                "103,203".into(),
            ],
        );

        let ops = Handler::emit_ops(
            BehaviorOpContext {
                source_uid: 10,
                source_team: 1,
                target_uid: 10,
                active_skill_id: 1,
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

        assert_eq!(ops.len(), 1);
        assert!(matches!(
            &ops[0],
            RuleOp::Command(BattleCommand::Card(CardCommand::AddCrystal(add)))
                if add.rank_group == vec![101, 102, 103]
                    && add.card.uid == Some(10)
                    && add.card.skill_id == Some(102)
                    && add.card.temp_card == Some(true)
                    && add.card.card_type
                        == Some(sonettobuf::card_info::CardType::Skill3 as i32)
        ));
    }
}
