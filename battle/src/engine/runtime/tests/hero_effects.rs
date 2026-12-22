use super::*;
use crate::dungeon::{BattleFighter, BattleRoster, FightOptions, HeroBuildInput};
use crate::engine::{
    entity::destiny::Destiny,
    manager::card::{
        CardCommand,
        pool::{card_for, device_draw_bag},
    },
};
use sonettobuf::{AutoRoundRequest, FightGroup, FightStep};

const OWNER: i64 = 30_000_001;

pub(super) fn opening(hero: HeroBuildInput) -> Result<BattleRuntime, String> {
    let catalog = BattleCatalog::new(crate::test_support::game_data());
    let roster = BattleRoster {
        user_id: 1,
        fighters: vec![BattleFighter {
            hero,
            equips: vec![],
        }],
        ..Default::default()
    };
    let group = FightGroup {
        hero_list: vec![OWNER],
        ..Default::default()
    };
    let mut built = crate::dungeon::build_fight(
        catalog,
        &roster,
        90001003,
        9000103,
        &group,
        FightOptions::default(),
        None,
    )
    .map_err(|error| error.to_string())?;
    for entity in &mut built.fight.defender.as_mut().unwrap().entitys {
        entity.current_hp = Some(1_000_000);
        if let Some(attr) = &mut entity.attr {
            attr.hp = entity.current_hp;
        }
    }
    let mut runtime = BattleRuntime::new_with_attributes(
        catalog,
        built.fight,
        built.ex_attributes,
        built.sp_attributes,
    )
    .map_err(|error| error.to_string())?;
    runtime.extend_battle_rule_skills(built.battle_rule_skills);
    runtime
        .start_round_with_determinism(RoundDeterminism::with_seed(43))
        .map_err(|error| error.to_string())?;
    Ok(runtime)
}

fn has_cast(step: &FightStep, skill: i32) -> bool {
    (step.from_id == Some(OWNER) && step.act_id == Some(skill))
        || step
            .act_effect
            .iter()
            .filter_map(|effect| effect.fight_step.as_ref())
            .any(|child| has_cast(child, skill))
}

fn play(mut runtime: BattleRuntime, skill: i32) -> Result<Option<i32>, String> {
    // Healing a full-health team or recasting Tennant's identical opening
    // shield may produce no visible step. Exercise both on a wounded target.
    if matches!(skill, 30240121 | 30240124 | 30430121 | 30430124) {
        use crate::engine::{
            manager::hp::{
                DamageEffectKind, HpCommand, HpDamage, HurtDamageFromType, HurtInfoData,
            },
            skill::rule::{CommandOrigin, DefinitionKey, RuleDomain},
        };
        let source = runtime.fight.defender.as_ref().unwrap().entitys[0]
            .uid
            .unwrap();
        let amount = runtime.managers.hp.shield(OWNER) + runtime.managers.hp.current(OWNER) / 2;
        runtime
            .managers
            .execute_hp(HpCommand::Damage(HpDamage {
                origin: CommandOrigin {
                    domain: RuleDomain::Behavior,
                    key: DefinitionKey::new(1, "Test"),
                },
                source_uid: source,
                target_uid: OWNER,
                amount,
                config_effect: 1,
                effect_kind: DamageEffectKind::Normal,
                assassinate: false,
                ignore_riposte: false,
                hurt: HurtInfoData {
                    from_uid: source,
                    is_crit: false,
                    career_restraint: false,
                    reduce_hp: 0,
                    effect_id: 1,
                    skill_id: 101,
                    damage_from: HurtDamageFromType::Skill,
                    buff_act_id: 0,
                    buff_uid: 0,
                    hurt_effect_type: 0,
                    display_amount: None,
                },
            }))
            .map_err(|e| format!("wound setup {e:?}"))?;
    }
    let hero = &runtime.fight.attacker.as_ref().unwrap().entitys[0];
    // White Rum cannot cast her ultimate before starting her channel. Play
    // the equipped prerequisite so that portrait replacements are respected.
    if hero.model_id == Some(3101) && hero.ex_skill == Some(skill) {
        use crate::engine::skill::{
            action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
            target::{TargetContext, TargetPool},
        };
        let mut channel = SkillInvocation::from(SkillRequest {
            source_uid: OWNER,
            skill_id: hero.skill_group2[0],
        });
        channel.mode = SkillExecutionMode::Active;
        channel.target = SkillTarget::Explicit(OWNER);
        crate::engine::runtime::drain::run_action(
            &mut runtime.managers,
            &TargetPool::from_fight(&runtime.fight),
            &runtime.catalog,
            &mut RoundDeterminism::with_seed(43),
            TargetContext {
                current_round: 1,
                ..Default::default()
            },
            [],
            channel,
        )
        .map_err(|error| format!("channel setup {error:?}"))?;
    }
    let higher = [&hero.skill_group1, &hero.skill_group2]
        .into_iter()
        .find_map(|group| {
            group
                .iter()
                .position(|id| *id == skill)
                .map(|pos| group[pos + 1..].to_vec())
        })
        .unwrap_or_default();
    let card = card_for(hero, Some(skill)).ok_or_else(|| format!("no card for {skill}"))?;
    if hero.ex_skill == Some(skill) {
        let max = runtime.managers.ex_point.maximum(OWNER).unwrap_or(5);
        runtime.managers.ex_point.set(OWNER, OWNER, max, 0);
    }
    runtime
        .managers
        .execute_card(CardCommand::Setup(CardSetup {
            hand: vec![card],
            draw_pile: vec![],
            deck_num: 0,
        }))
        .map_err(|error| format!("{error:?}"))?;
    let mut plan = runtime.plan_auto_round(&AutoRoundRequest::default());
    let chosen = plan
        .opers
        .first()
        .and_then(|op| op.param3)
        .filter(|id| *id > 0);
    if plan.opers.is_empty() {
        let target = if runtime.catalog.is_attack(skill) {
            runtime.fight.defender.as_ref().unwrap().entitys[0].uid
        } else {
            Some(OWNER)
        };
        plan.opers.push(BeginRoundOper {
            oper_type: Some(2),
            param1: Some(1),
            to_id: target,
            ..Default::default()
        });
    }
    let round = runtime
        .build_begin_round_from_schedule(&BeginRoundRequest {
            opers: plan.opers,
            devices_opers: plan.devices_opers,
            auto_oper: Some(true),
            ..Default::default()
        })
        .map_err(|error| error.to_string())?;
    let cast = std::iter::once(skill)
        .chain(chosen)
        .chain(higher)
        .find(|id| round.fight_step.iter().any(|step| has_cast(step, *id)));
    if cast.is_none() {
        eprintln!(
            "NO_STEP|{skill}|{:?}",
            round
                .fight_step
                .iter()
                .filter_map(|s| Some((s.from_id?, s.act_id?)))
                .collect::<Vec<_>>()
        );
    }
    Ok(cast)
}

/// Expensive data-driven smoke test. A cast receipt checks the execution path,
/// not the numeric result of every conditional effect. Test those separately.
#[test]
#[ignore = "full roster battle audit with the matching data snapshot"]
fn configured_roster_battle_audit() {
    let game = crate::test_support::game_data();
    let mut heroes = game
        .character
        .iter()
        .filter(|hero| hero.is_online == "1")
        .collect::<Vec<_>>();
    heroes.sort_by_key(|hero| (std::cmp::Reverse(hero.rare), hero.id));
    let mut errors = Vec::new();
    let mut total = 0;
    let mut observed = 0;
    let stars = std::env::var("BATTLE_AUDIT_STARS")
        .ok()
        .map(|stars| stars.parse::<i32>().unwrap());
    let shard = std::env::var("BATTLE_AUDIT_SHARD").ok().map(|pair| {
        let (index, total) = pair.split_once('/').expect("shard index/total");
        let (index, total) = (
            index.parse::<usize>().unwrap(),
            total.parse::<usize>().unwrap(),
        );
        assert!(index < total);
        (index, total)
    });
    for hero in heroes {
        if stars.is_some_and(|stars| hero.rare + 1 != stars) {
            continue;
        }
        let rank = game
            .character_rank
            .iter()
            .filter(|row| row.hero_id == hero.id)
            .map(|row| row.rank)
            .max()
            .unwrap();
        let level = game.character_rank_level_limit(hero.id, rank).unwrap();
        let mut variants = vec![(0, 0)];
        for stone in Destiny::stones(game, hero.id) {
            variants.extend((1..=Destiny::rank_limit(game, stone)).map(|tier| (stone, tier)));
        }
        for (stone, tier) in variants {
            for portrait in 0..=5 {
                if shard.is_some_and(|(index, total)| portrait as usize % total != index) {
                    continue;
                }
                let key = format!("{}|{stone}|{tier}|{portrait}", hero.id);
                let build = HeroBuildInput {
                    uid: OWNER,
                    user_id: 1,
                    hero_id: hero.id,
                    skin: hero.skin_id,
                    level,
                    rank,
                    ex_skill_level: portrait,
                    destiny_stone: stone,
                    destiny_rank: tier,
                    ..Default::default()
                };
                let runtime = match opening(build) {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        eprintln!("OPEN_ERROR|{key}|{error}");
                        errors.push(key);
                        continue;
                    }
                };
                let actor = &runtime.fight.attacker.as_ref().unwrap().entitys[0];
                let mut skills = actor.skill_group1.clone();
                skills.extend_from_slice(&actor.skill_group2);
                skills.extend(actor.ex_skill.filter(|id| *id > 0));
                if skills.is_empty() {
                    skills.extend(
                        device_draw_bag(game, &runtime.fight)
                            .into_iter()
                            .filter_map(|card| card.skill_id),
                    );
                    skills.sort_unstable();
                    skills.dedup();
                }
                eprintln!("OPEN|{key}|{:?}|{:?}", skills, actor.passive_skill);
                for skill in skills {
                    total += 1;
                    match play(runtime.clone(), skill) {
                        Ok(Some(actual)) => {
                            observed += 1;
                            eprintln!("CAST|{key}|{skill}|{actual}");
                        }
                        Ok(None) => eprintln!("UNOBSERVED|{key}|{skill}"),
                        Err(error) => {
                            eprintln!("CAST_ERROR|{key}|{skill}|{error}");
                            errors.push(format!("{key}|{skill}"));
                        }
                    }
                }
            }
        }
    }
    eprintln!("Observed {observed}/{total} casts");
    assert!(observed > 0);
    assert_eq!(observed, total, "unobserved roster actions");
    assert!(errors.is_empty(), "battle errors: {errors:?}");
}
