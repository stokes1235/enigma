use crate::engine::{
    event::payload::BattleEvent,
    manager::{
        BattleManagers,
        eureka::{EUREKA_RESOURCE_ID, EurekaChange, EurekaCommand},
    },
    skill::{
        rule::output::{BattleCommand, RuleOp},
        subscriber::BuffActSubscriber,
    },
};
use sonettobuf::effect_type_enum::EffectType;

pub fn supports(args: &[i32]) -> bool {
    matches!(args, [amount, limit] if *amount > 0 && *limit > 0)
}

pub fn rule_ops(
    managers: &BattleManagers,
    subscriber: &BuffActSubscriber,
    event: &BattleEvent,
) -> Option<Vec<RuleOp>> {
    let BattleEvent::SkillAction(action) = event else {
        return None;
    };
    let [amount, limit] = subscriber.args.as_slice() else {
        return None;
    };
    let owner_uid = subscriber.owner_uid;
    let source_uid = subscriber.source_uid;
    let buff_uid = subscriber.buff_uid;
    let key = subscriber.key.definition;
    if action.source_uid != owner_uid
        || !action.mode.publishes_completion()
        || !subscriber.owner_alive
        || managers.hp.current(source_uid) <= 0
        || !managers.can_fire_buff_act(owner_uid, buff_uid, key, *limit)
    {
        return Some(Vec::new());
    }
    Some(vec![
        RuleOp::MarkBuffActFired {
            owner_uid,
            buff_uid,
            key,
        },
        RuleOp::Command(BattleCommand::Eureka(EurekaCommand::Change(EurekaChange {
            origin: super::command_origin(subscriber)?,
            source_uid,
            target_uid: source_uid,
            power_id: EUREKA_RESOURCE_ID,
            delta: *amount,
            effect_type: EffectType::Powerchange as i32,
        }))),
    ])
}

#[cfg(test)]
mod tests {
    use crate::engine::{
        manager::{BattleManagers, eureka::EUREKA_RESOURCE_ID},
        runtime::{determinism::RoundDeterminism, drain},
        skill::{
            action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
            effect::SkillEffectCatalog,
            target::{TargetContext, TargetPool},
        },
    };
    use sonettobuf::{BuffInfo, Fight, FightEntityInfo, FightTeam, HeroAttribute, PowerInfo};

    #[test]
    fn marcus_annotation_rewards_the_applier_only_three_times_per_round() {
        crate::test_support::init_config();
        let entity = |uid, team_type, position| FightEntityInfo {
            uid: Some(uid),
            team_type: Some(team_type),
            position: Some(position),
            current_hp: Some(100_000),
            attr: Some(HeroAttribute {
                hp: Some(100_000),
                attack: Some(1_000),
                ..Default::default()
            }),
            skill_group1: vec![30030111],
            ..Default::default()
        };
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    model_id: Some(3065),
                    power_infos: vec![PowerInfo {
                        power_id: Some(EUREKA_RESOURCE_ID),
                        num: Some(0),
                        max: Some(5),
                    }],
                    ..entity(10, 1, 1)
                }],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![
                    FightEntityInfo {
                        buffs: vec![BuffInfo {
                            uid: Some(20),
                            buff_id: Some(30650104),
                            from_uid: Some(10),
                            ..Default::default()
                        }],
                        ..entity(-1, 2, 1)
                    },
                    entity(-2, 2, 2),
                ],
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut managers = BattleManagers::seeded(&fight);
        let mut random = RoundDeterminism::with_seed(42);
        for (round, actor, expected) in [
            (1, -2, 0),
            (1, -1, 1),
            (1, -1, 2),
            (1, -1, 3),
            (1, -1, 3),
            (2, -1, 4),
        ] {
            if round == 2 {
                managers.begin_round();
            }
            let mut action = SkillInvocation::from(SkillRequest {
                source_uid: actor,
                skill_id: 30030111,
            });
            action.mode = SkillExecutionMode::Active;
            action.target = SkillTarget::Explicit(10);
            drain::run_action(
                &mut managers,
                &pool,
                &catalog,
                &mut random,
                TargetContext {
                    current_round: round,
                    ..Default::default()
                },
                [],
                action,
            )
            .unwrap();
            assert_eq!(
                managers.eureka.get(10, EUREKA_RESOURCE_ID).current,
                expected
            );
        }
    }
}
