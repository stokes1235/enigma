use super::*;
use crate::engine::{
    entity::attr::AttrId,
    skill::action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
};

fn cast(
    hero: i32,
    skill_id: i32,
    songs: &[i32],
    left: &[i32],
    right: &[i32],
) -> (BattleManagers, DrainResult) {
    init_config();
    let entity = |uid: i64, model, position, buffs: &[i32]| {
        let attrs = HeroAttribute {
            hp: Some(100_000),
            attack: Some(1_000),
            ..Default::default()
        };
        FightEntityInfo {
            uid: Some(uid),
            team_type: Some(if uid > 0 { 1 } else { 2 }),
            model_id: model,
            position: Some(position),
            current_hp: attrs.hp,
            attr: Some(attrs),
            base_attr: Some(attrs),
            buffs: buffs
                .iter()
                .enumerate()
                .map(|(index, &buff_id)| BuffInfo {
                    uid: Some(uid.unsigned_abs() as i64 * 10 + index as i64),
                    buff_id: Some(buff_id),
                    from_uid: Some(11),
                    duration: Some(2),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    };
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![
                entity(10, Some(hero), 1, songs),
                entity(11, Some(3087), 2, &[]),
            ],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![entity(-1, None, 1, left), entity(-2, None, 2, right)],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    for target in [-1, -2] {
        managers
            .attribute
            .add(target, AttrId::CriticalResistRate, 2_000);
    }
    let mut action = SkillInvocation::from(SkillRequest {
        source_uid: 10,
        skill_id,
    });
    action.mode = SkillExecutionMode::Active;
    action.target = SkillTarget::Explicit(-2);
    let result = drain::run_action(
        &mut managers,
        &pool,
        crate::engine::skill::effect::catalog::global(),
        &mut RoundDeterminism::with_seed(42),
        TargetContext::default(),
        [],
        action,
    )
    .unwrap();
    crate::engine::packet::timeline::project(&result.frames).unwrap();
    (managers, result)
}

#[test]
fn an_an_lee_euphoria_rolls_once_per_enemy_with_a_negative_status() {
    for skill in 30390150..=30390153 {
        for (left, right, rolls) in [
            (&[4011][..], &[][..], 0),
            (&[5112, 7111], &[4011], 1),
            (&[5112], &[7111], 2),
        ] {
            let (managers, result) = cast(3039, skill, &[], left, right);
            let recipients = result
                .events
                .iter()
                .filter_map(|event| match event {
                    BattleEvent::BuffAdded(change) if change.buff_id == 5022 => {
                        Some(change.target_uid)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(
                recipients.len(),
                rolls,
                "skill {skill}, {left:?}, {right:?}"
            );
            assert!(recipients.iter().all(|uid| [10, 11].contains(uid)));
            if rolls > 0 {
                assert!(managers.buff.has_active_buff_id(11, 5022));
            }
            assert!(managers.buff.has_active_buff_id(10, 5025));
        }
    }
}

#[test]
fn vila_song_adds_rank_rate_to_the_main_hit_only() {
    for (song, rates) in [
        (30870121, [500, 1200, 2000]),
        (30870124, [500, 1200, 2000]),
        (30870127, [800, 1500, 2300]),
        (30870141, [800, 1500, 2300]),
        (30870142, [1100, 1800, 2600]),
    ] {
        for buff_id in [song, song + 200] {
            for (rank, base) in [1100, 1650, 2850].into_iter().enumerate() {
                let (managers, result) = cast(3077, 30770121 + rank as i32, &[buff_id], &[], &[]);
                assert_eq!(
                    100_000 - managers.hp.current(-2),
                    base + rates[rank],
                    "buff {buff_id}, rank {}",
                    rank + 1
                );
                assert_eq!(100_000 - managers.hp.current(-1), base);
                assert_eq!(
                    result
                        .events
                        .iter()
                        .filter(|event| matches!(event, BattleEvent::Hit(_)))
                        .count(),
                    2
                );
            }
        }
    }
}

#[test]
fn vila_song_skips_rankless_ultimate() {
    let (managers, _) = cast(3039, 30390150, &[30870342], &[], &[]);
    assert_eq!(100_000 - managers.hp.current(-2), 4000);
}

#[test]
fn vila_euphoria_treats_rankless_ultimates_as_rank_three_only_for_marked_allies() {
    let (managers, result) = cast(3039, 30390150, &[30870342, 30870303], &[], &[]);
    assert_eq!(100_000 - managers.hp.current(-2), 6600);
    assert_eq!(100_000 - managers.hp.current(-1), 4000);
    assert!(result.events.iter().any(|event| matches!(event,
        BattleEvent::SkillAction(action) if action.skill_id == 30390150 && action.rank == 3
    )));
    let (managers, _) = cast(3077, 30770121, &[30870342, 30870303], &[], &[]);
    assert_eq!(100_000 - managers.hp.current(-2), 2200);
}

#[test]
fn vila_euphoria_assigns_rank_substitution_to_eligible_careers_on_ultimate() {
    let mut arena = super::arena::Arena::new(3087, 0, 4);
    let ultimate = arena.hero.ex_skill.unwrap();
    arena.cast(10, ultimate, 10);
    assert!(arena.managers.buff.has_active_buff_id(10, 30870303));
    assert!(!arena.managers.buff.has_active_buff_id(11, 30870303));
}

#[test]
fn vila_euphoria_heals_wounded_allies_with_a_shared_two_cast_quota() {
    let mut arena = super::arena::Arena::new(3087, 0, 1);
    for uid in [10, 11] {
        assert!(arena.managers.buff.has_active_buff_id(uid, 30870301));
    }
    let healed =
        |arena: &mut super::arena::Arena, target: i64| {
            let result = arena.cast(-1, 30700111, target);
            result.events.iter().any(|event| matches!(
            event,
            BattleEvent::HpHealed { source_uid: 10, target_uid, .. } if *target_uid == target
        ))
        };
    for target in [11, 10] {
        assert!(!healed(&mut arena, target));
        arena.managers.hp.lose(target, 400_000, 0);
    }
    assert!(healed(&mut arena, 11));
    assert!(healed(&mut arena, 10));
    assert!(!healed(&mut arena, 11));
    arena.managers.begin_round();
    assert!(healed(&mut arena, 11));
}

#[test]
fn mercuria_tuning_changes_vila_song_without_changing_the_attack_itself() {
    for (tuning, skill, base, bonus) in [
        (30950121, 30770121, 1100, 1200),
        (30950122, 30770122, 1650, 2000),
        (309501211, 30770123, 2850, 2000),
        (384123411, 30770122, 1650, 500),
        (30950121, 30390150, 4000, 0),
    ] {
        let source = if skill == 30390150 { 3039 } else { 3077 };
        let (managers, _) = cast(source, skill, &[30870121, tuning], &[], &[]);
        assert_eq!(100_000 - managers.hp.current(-1), base, "skill {skill}");
        assert_eq!(
            100_000 - managers.hp.current(-2),
            base + bonus,
            "tuning {tuning}"
        );
    }
}

#[test]
fn mercuria_ultimate_increases_energy_earned_by_ranked_ally_casts() {
    let mut arena = super::arena::Arena::new(3095, 0, 0);
    let ultimate = arena.hero.ex_skill.unwrap();
    arena.cast(10, ultimate, -1);
    assert!(arena.managers.buff.has_active_buff_id(11, 30950121));
    let energy = |arena: &super::arena::Arena| arena.managers.buff.buff_id_amount(10, 30950111);
    for (skill, reward) in [(30700111, 3), (30700112, 4), (30700113, 4)] {
        let before = energy(&arena);
        arena.cast(11, skill, -1);
        assert_eq!(energy(&arena) - before, reward, "skill {skill}");
    }
}
