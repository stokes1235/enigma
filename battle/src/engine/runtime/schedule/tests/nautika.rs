use super::{arena::Arena, *};
use crate::engine::{
    fight::defender::Defender,
    manager::gauge::{GaugeCommand, GaugeOperation},
    mechanic::bloodtithe,
};

fn mane_team(portrait: i32, euphoria: i32, bond: i32, single_boss: bool) -> Arena {
    Arena::configured(3120, portrait, 312001, euphoria, |fight| {
        for member in &mut fight.attacker.as_mut().unwrap().entitys {
            member.passive_skill.push(bond);
            let attrs = HeroAttribute {
                hp: Some(16_000),
                attack: Some(1_000),
                ..Default::default()
            };
            member.attr = Some(attrs);
            member.base_attr = Some(attrs);
            member.current_hp = attrs.hp;
        }
        if single_boss {
            fight.episode_id = Some(13500427);
            fight.battle_id = Some(120395301);
            fight.defender = Some(Defender::get(120395301, 0).unwrap().team);
        }
    })
}

fn gain(arena: &mut Arena, delta: i32) -> DrainResult {
    let command = GaugeCommand::new(
        CommandOrigin {
            domain: RuleDomain::Behavior,
            key: DefinitionKey::new(60191, "BloodPoolValueChange"),
        },
        bloodtithe::rule::key(1),
        GaugeOperation::ChangeValue { delta },
    )
    .attributed_to(11, 0);
    drain::run(
        &mut arena.managers,
        &arena.pool,
        &arena.catalog,
        &mut arena.random,
        TargetContext::default(),
        [RuleOp::Command(BattleCommand::Gauge(command))],
    )
    .unwrap()
}

fn marks(arena: &Arena) -> [i32; 4] {
    [10, 11, -1, -2].map(|uid| arena.managers.buff.buff_id_amount(uid, 7111))
}

#[test]
fn nautika_earth_mother_mouth_marks_every_enemy_on_the_actual_bloodtithe_trigger() {
    for (portrait, euphoria, stance, counter, threshold, bond, stacks) in [
        (0, 0, 31200151, 31200191, 8, 120390146, 1),
        (5, 0, 31200231, 31200192, 6, 120390147, 1),
        (0, 4, 31201151, 31201191, 8, 120390148, 2),
        (5, 4, 31201231, 31201192, 6, 120390148, 2),
    ] {
        let mut arena = mane_team(portrait, euphoria, bond, false);
        arena.catalog.extend_roots(config::get(), [stance], []);
        arena.cast(10, stance, 10);
        gain(&mut arena, threshold - 1);
        assert_eq!(marks(&arena), [0; 4]);

        // The paid card's HP cost crosses the threshold. Let BloodValueUseSkill
        // schedule the actual extra action, without overriding its mode or target.
        let card_index = arena.managers.card.hand().len();
        arena.managers.card.add_to_hand(CardInfo {
            uid: Some(10),
            skill_id: Some(arena.hero.skill_group1[0]),
            ..Default::default()
        });
        let result = run_player_commands(
            &mut arena.managers,
            &arena.pool,
            &arena.catalog,
            &mut arena.random,
            TargetContext {
                current_round: 1,
                ..Default::default()
            },
            [RoundCommand::PlayCard {
                card_index,
                target_uid: Some(-1),
                chosen_skill_id: None,
                recorded_skill: None,
            }],
            1,
            crate::engine::manager::emitter::UID,
        )
        .unwrap();
        let steps =
            crate::engine::packet::timeline::project_for_version(&result.frames, 7).unwrap();
        for uid in [-1, -2] {
            assert!(
                result.events.iter().any(|event| matches!(
                    event,
                    BattleEvent::Hit(hit) if hit.source_uid == 10
                        && hit.skill_id == counter && hit.target_uid == uid && hit.amount > 0
                )),
                "missing {counter} hit on {uid}"
            );
            assert!(
                has_effect(&steps, &|effect| {
                    effect.target_id == Some(uid)
                        && effect.buff.as_ref().is_some_and(|buff| {
                            buff.buff_id == Some(7111) && buff.layer == Some(stacks)
                        })
                }),
                "missing live mark on {uid} after {counter}"
            );
        }
        assert_eq!(marks(&arena), [0, 0, stacks, stacks], "{counter}, {bond}");
    }
}

#[test]
fn nautika_earth_mother_mouth_stacks_again_on_the_same_mane_boss_before_reconnect() {
    let mut arena = mane_team(5, 4, 120390148, true);
    arena.catalog.extend_roots(config::get(), [31201231], []);
    arena.cast(10, 31201231, 10);
    for expected in [2, 4, 6] {
        let result = gain(&mut arena, 6);
        assert_eq!(arena.managers.buff.buff_id_amount(-1, 7111), expected);
        let steps =
            crate::engine::packet::timeline::project_for_version(&result.frames, 7).unwrap();
        assert!(
            has_effect(&steps, &|effect| {
                effect.target_id == Some(-1)
                    && effect.buff.as_ref().is_some_and(|buff| {
                        buff.buff_id == Some(7111)
                            && buff.layer == Some(expected)
                            && buff.duration == Some(1)
                    })
            }),
            "missing live mark at {expected} stacks"
        );
    }
}
