//! Round-start resolution for the three nightmare armours.

use super::*;
use crate::engine::manager::{
    buff::{BuffGrant, BuffRemove, BuffRemoveSelector},
    hp::{HpCommand, HpKill},
};

const PASSIVE: i32 = 901401041;
const NIGHTMARE: i32 = 901401041;
const FINAL_DEATH: i32 = 901401042;
const ORIGIN: CommandOrigin = CommandOrigin {
    domain: RuleDomain::Lifecycle,
    key: DefinitionKey::new(550103, "NightmareArmours"),
};

pub(super) fn resolve(
    managers: &mut BattleManagers,
    pool: &TargetPool,
    catalog: &SkillEffectCatalog,
    determinism: &mut RoundDeterminism,
    context: TargetContext,
) -> Result<DrainResult, DrainError> {
    let armours: Vec<i64> = pool
        .defender_main
        .iter()
        .filter(|entity| entity.passive_skills.contains(&PASSIVE))
        .filter(|entity| managers.hp.current(entity.uid) > 0)
        .map(|entity| entity.uid)
        .collect();
    if armours.len() != 3
        || !armours
            .iter()
            .all(|uid| managers.buff.has_active_buff_id(*uid, NIGHTMARE))
    {
        return Ok(DrainResult::default());
    }

    // Mark all three first: deaths can publish reactions before the next
    // command, and none of them may re-enter its revive passive.
    let marks = armours
        .iter()
        .map(|uid| {
            RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(BuffGrant {
                origin: ORIGIN,
                source_uid: *uid,
                target_uid: *uid,
                buff_id: FINAL_DEATH,
                amount: Some(1),
                occurrences: 1,
                child_uid_reservations: 0,
            })))
        })
        .collect::<Vec<_>>();
    let mut result = drain::run(managers, pool, catalog, determinism, context, marks)?;
    let ops = armours
        .iter()
        .flat_map(|uid| {
            [
                RuleOp::Command(BattleCommand::Buff(BuffCommand::Remove(BuffRemove {
                    origin: ORIGIN,
                    target_uid: *uid,
                    selector: BuffRemoveSelector::ExactId(NIGHTMARE),
                }))),
                RuleOp::Command(BattleCommand::Hp(HpCommand::Kill(HpKill {
                    origin: ORIGIN,
                    source_uid: *uid,
                    target_uid: *uid,
                    config_effect: 60019,
                }))),
            ]
        })
        .collect::<Vec<_>>();
    append(
        &mut result,
        drain::run(managers, pool, catalog, determinism, context, ops)?,
    );
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::manager::hp::{
        DamageEffectKind, HpDamage, HpLoss, HurtDamageFromType, HurtInfoData,
    };
    use sonettobuf::{BuffInfo, Fight, FightEntityInfo, FightTeam, HeroAttribute};

    fn fixture(nightmares: usize) -> (BattleManagers, TargetPool, SkillEffectCatalog) {
        crate::test_support::init_config();
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(10),
                    team_type: Some(1),
                    current_hp: Some(100),
                    attr: Some(HeroAttribute {
                        hp: Some(100),
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: (0..3)
                    .map(|i| FightEntityInfo {
                        uid: Some(100 + i),
                        team_type: Some(2),
                        position: Some(i as i32 + 1),
                        current_hp: Some(25),
                        passive_skill: vec![PASSIVE],
                        attr: Some(HeroAttribute {
                            hp: Some(100),
                            ..Default::default()
                        }),
                        buffs: if (i as usize) < nightmares {
                            vec![BuffInfo {
                                uid: Some(200 + i),
                                from_uid: Some(100 + i),
                                buff_id: Some(NIGHTMARE),
                                duration: Some(2),
                                ..Default::default()
                            }]
                        } else {
                            Vec::new()
                        },
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let catalog = SkillEffectCatalog::from_fight(crate::test_support::game_data(), &fight);
        (BattleManagers::seeded(&fight), pool, catalog)
    }

    #[test]
    fn nightmares_only_die_together_when_all_three_are_in_the_state() {
        for count in [0, 1, 2, 3] {
            let (mut managers, pool, catalog) = fixture(count);
            resolve(
                &mut managers,
                &pool,
                &catalog,
                &mut RoundDeterminism::default(),
                TargetContext::default(),
            )
            .unwrap();
            for uid in 100..103 {
                assert_eq!(
                    managers.hp.current(uid),
                    if count == 3 { 0 } else { 25 },
                    "number in nightmare state: {count}, uid: {uid}"
                );
                if count == 3 {
                    assert!(!managers.buff.has_active_buff_id(uid, NIGHTMARE));
                }
            }
        }
    }

    #[test]
    fn nightmare_armour_cannot_take_an_action() {
        let (managers, _, catalog) = fixture(2);
        assert!(super::super::card_skill_is_blocked(
            &managers, &catalog, 100, 901401011
        ));
        assert!(super::super::card_skill_is_blocked(
            &managers, &catalog, 101, 901401011
        ));
        assert!(!super::super::card_skill_is_blocked(
            &managers, &catalog, 102, 901401011
        ));
    }

    #[test]
    fn lethal_damage_first_revives_each_armour_at_quarter_health_then_all_die() {
        let (mut managers, pool, catalog) = fixture(0);
        let mut determinism = RoundDeterminism::default();
        for uid in 100..103 {
            drain::run(
                &mut managers,
                &pool,
                &catalog,
                &mut determinism,
                TargetContext::default(),
                [RuleOp::Command(BattleCommand::Hp(HpCommand::Lose(
                    HpLoss {
                        origin: ORIGIN,
                        source_uid: 10,
                        target_uid: uid,
                        amount: 100,
                        config_effect: 0,
                        hurt: None,
                    },
                )))],
            )
            .unwrap();
            assert_eq!(managers.hp.current(uid), 25, "revival health for {uid}");
            assert!(
                managers.buff.has_active_buff_id(uid, NIGHTMARE),
                "state for {uid}"
            );
        }
        drain::run(
            &mut managers,
            &pool,
            &catalog,
            &mut determinism,
            TargetContext::default(),
            [RuleOp::Command(BattleCommand::Hp(HpCommand::Damage(
                HpDamage {
                    origin: ORIGIN,
                    source_uid: 10,
                    target_uid: 100,
                    amount: 100,
                    config_effect: 0,
                    effect_kind: DamageEffectKind::Normal,
                    assassinate: false,
                    ignore_riposte: false,
                    hurt: HurtInfoData {
                        from_uid: 10,
                        is_crit: false,
                        career_restraint: false,
                        reduce_hp: 0,
                        effect_id: 0,
                        skill_id: 0,
                        damage_from: HurtDamageFromType::Skill,
                        buff_act_id: 0,
                        buff_uid: 0,
                        hurt_effect_type: 0,
                        display_amount: None,
                    },
                },
            )))],
        )
        .unwrap();
        assert_eq!(
            managers.hp.current(100),
            25,
            "nightmare state prevents damage"
        );
        resolve(
            &mut managers,
            &pool,
            &catalog,
            &mut determinism,
            TargetContext::default(),
        )
        .unwrap();
        for uid in 100..103 {
            assert_eq!(managers.hp.current(uid), 0, "final death for {uid}");
        }
    }
}
