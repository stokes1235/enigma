use crate::engine::{entity::attr::AttrId, manager::BattleManagers};

use super::{attr_only_cal_damage_attack, is_kind, registry::BuffActKind};

pub fn supports(args: &[i32]) -> bool {
    matches!(args, [raw_attr, value]
        if matches!(AttrId::from_raw(*raw_attr), Some(
            AttrId::CriticalRate | AttrId::CriticalDmg | AttrId::Attack
            | AttrId::Penetration | AttrId::DmgBonus | AttrId::FinalDmgBonus
        ))
            && *value != 0)
}

pub fn attributes(
    managers: &BattleManagers,
    source_uid: i64,
    ultimate: bool,
) -> Vec<(AttrId, i32)> {
    if !ultimate {
        return Vec::new();
    }
    managers
        .buff
        .active_features(&managers.hp)
        .iter()
        .filter(|feature| {
            feature.owner_uid == source_uid && is_kind(feature, BuffActKind::UltimateAttribute)
        })
        .filter_map(|feature| {
            let attr = AttrId::from_raw(*feature.values.get(1)?)?;
            Some((
                attr,
                attr_only_cal_damage_attack::attribute_delta(feature, attr),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{
        runtime::{determinism::RoundDeterminism, drain},
        skill::{
            action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
            effect::SkillEffectCatalog,
            target::{TargetContext, TargetPool},
        },
    };
    use sonettobuf::{BuffInfo, Fight, FightEntityInfo, FightTeam, HeroAttribute};

    #[test]
    fn spathodea_fired_up_stacks_attack_and_crit_for_the_next_ultimate() {
        crate::test_support::init_config();
        let entity = |uid, team_type| FightEntityInfo {
            uid: Some(uid),
            team_type: Some(team_type),
            position: Some(1),
            current_hp: Some(100_000),
            attr: Some(HeroAttribute {
                hp: Some(100_000),
                attack: Some(1_000),
                ..Default::default()
            }),
            ..Default::default()
        };
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    model_id: Some(3073),
                    skill_group1: vec![30730111],
                    ex_skill: Some(30730131),
                    buffs: vec![BuffInfo {
                        uid: Some(20),
                        buff_id: Some(30730211),
                        from_uid: Some(10),
                        layer: Some(2),
                        count: Some(1),
                        ..Default::default()
                    }],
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
        let pool = TargetPool::from_fight(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut managers = BattleManagers::seeded(&fight);
        let mut random = RoundDeterminism::with_seed(42);
        let buffs = attributes(&managers, 10, true);
        assert!(buffs.contains(&(AttrId::CriticalRate, 100)));
        assert!(buffs.contains(&(AttrId::Attack, 60)));
        managers.attribute.add(10, AttrId::CriticalRate, -1000);
        for (skill_id, damage, layers) in [
            (30730111, 2000, 2),
            (30730131, 7420, 0),
            (30730131, 7000, 0),
        ] {
            let before = managers.hp.current(-1);
            let mut action = SkillInvocation::from(SkillRequest {
                source_uid: 10,
                skill_id,
            });
            action.mode = SkillExecutionMode::Active;
            action.target = SkillTarget::Explicit(-1);
            drain::run_action(
                &mut managers,
                &pool,
                &catalog,
                &mut random,
                TargetContext::default(),
                [],
                action,
            )
            .unwrap();
            assert_eq!(before - managers.hp.current(-1), damage, "skill {skill_id}");
            assert_eq!(managers.buff.buff_id_amount(10, 30730211), layers);
        }
    }
}
