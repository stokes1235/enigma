use super::*;
use crate::engine::skill::action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget};

#[test]
fn tower_robot_ultimate_reduces_only_the_highest_enemy_moxie_when_buffed() {
    init_config();
    for (skill_id, reduction) in [(41240131, 3), (41240132, 3), (41240133, 4)] {
        for buffed in [false, true] {
            let hero = |uid, position, ex_point| FightEntityInfo {
                uid: Some(uid), team_type: Some(1), position: Some(position),
                current_hp: Some(100_000), ex_point: Some(ex_point),
                attr: Some(HeroAttribute { hp: Some(100_000), ..Default::default() }),
                ..Default::default()
            };
            let fight = Fight {
                version: Some(7),
                attacker: Some(FightTeam { entitys: vec![hero(10, 1, 2), hero(11, 2, 5), hero(12, 3, 4)], ..Default::default() }),
                defender: Some(FightTeam { entitys: vec![FightEntityInfo {
                    uid: Some(-1), model_id: Some(901022101), team_type: Some(2), position: Some(1),
                    current_hp: Some(100_000), ex_skill: Some(skill_id),
                    attr: Some(HeroAttribute { hp: Some(100_000), attack: Some(1_000), ..Default::default() }),
                    buffs: if buffed { vec![BuffInfo { uid: Some(100), buff_id: Some(400901),
                        from_uid: Some(-1), duration: Some(2), ..Default::default() }] } else { vec![] },
                    ..Default::default()
                }], ..Default::default() }),
                ..Default::default()
            };
            let pool = TargetPool::from_fight(&fight);
            let mut managers = BattleManagers::seeded(&fight);
            let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
            assert!(catalog.issues(skill_id).iter().all(|issue| !issue.reason.is_blocking()),
                "skill {skill_id}: {:?}", catalog.issues(skill_id));
            let mut action: SkillInvocation = SkillRequest { source_uid: -1, skill_id }.into();
            action.mode = SkillExecutionMode::Active;
            action.target = SkillTarget::Explicit(10);
            drain::run_action(&mut managers, &pool, &catalog, &mut RoundDeterminism::with_seed(42),
                TargetContext { current_round: 5, ..Default::default() }, [], action).unwrap();
            for uid in [10, 11, 12] { assert!(managers.hp.current(uid) < 100_000, "skill {skill_id}, target {uid}"); }
            assert_eq!(managers.ex_point.get(10), 2);
            assert_eq!(managers.ex_point.get(11), if buffed { 5 - reduction } else { 5 });
            assert_eq!(managers.ex_point.get(12), 4, "the effect must not retarget on every hit");
        }
    }
}
