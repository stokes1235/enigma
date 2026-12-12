use super::*;
use crate::engine::manager::buff::{BuffChangeDuration, BuffCommand, BuffSelector};

fn song_duration(arena: &arena::Arena, uid: i64, buff_id: i32) -> Option<i32> {
    arena
        .managers
        .buff
        .active_for(uid)
        .find(|buff| buff.buff_id == Some(buff_id))
        .and_then(|buff| buff.duration)
}

#[test]
fn vila_songs_convert_all_ranks_and_portraits_only_on_existing_holders() {
    for (portrait, ordinary, enhanced) in [
        (0, 30870111, 30870121),
        (1, 30870114, 30870124),
        (2, 30870114, 30870127),
        (3, 30870117, 30870141),
        (4, 30870117, 30870142),
        (5, 30870117, 30870142),
    ] {
        for facet in 0..=4 {
            let mut arena = arena::Arena::with_destiny_stone(
                3087,
                portrait,
                if facet == 0 { 0 } else { 308701 },
                facet,
            );
            let opening = arena.managers.clone();
            let song = if facet == 4 { ordinary + 200 } else { ordinary };
            let fervor = if facet == 4 { enhanced + 200 } else { enhanced };
            let ultimate = arena.hero.ex_skill.unwrap();
            assert_eq!(
                ultimate,
                if facet >= 3 { 30870331 } else { 30870131 } + portrait
            );
            assert_eq!(arena.hero.skill_group1.len(), 3);
            for rank in 0..3 {
                arena.managers = opening.clone();
                let card = arena.hero.skill_group1[rank];
                let context = format!("portrait {portrait}, facet {facet}, card {card}");
                arena.cast(10, card, 11);
                assert_eq!(song_duration(&arena, 11, song), Some(2), "{context}");
                assert_eq!(song_duration(&arena, 11, fervor), None, "{context}");
                arena
                    .managers
                    .execute_buff(BuffCommand::ChangeDuration(BuffChangeDuration {
                        origin: CommandOrigin {
                            domain: RuleDomain::Behavior,
                            key: DefinitionKey::new(20005, "AddBuffRound"),
                        },
                        target_uid: 11,
                        selector: BuffSelector::IdOrType(song),
                        delta: -1,
                    }))
                    .unwrap();
                assert_eq!(song_duration(&arena, 11, song), Some(1), "{context}");
                arena.cast(10, ultimate, 10);
                assert_eq!(song_duration(&arena, 11, song), None, "{context}");
                assert_eq!(song_duration(&arena, 11, fervor), Some(2), "{context}");
                assert_eq!(song_duration(&arena, 10, fervor), None, "{context}");
                assert_eq!(song_duration(&arena, -1, fervor), None, "{context}");
                // A fresh cast under Rusalka should grant the same upgraded song.
                arena.cast(10, card, 10);
                assert_eq!(song_duration(&arena, 10, fervor), Some(2), "{context}");
                assert_eq!(song_duration(&arena, 10, song), None, "{context}");
                assert_eq!(
                    arena.managers.buff.has_active_buff_id(11, fervor),
                    facet == 4,
                    "{context}"
                );
            }
        }
    }
}

#[test]
fn vila_song_changes_holder_only_for_the_same_team_before_full_euphoria() {
    for facet in [0, 3, 4] {
        let mut arena = arena::Arena::configured(3087, 0, 308701, facet, |fight| {
            fight.defender.as_mut().unwrap().entitys[0]
                .buffs
                .push(BuffInfo {
                    uid: Some(999),
                    buff_id: Some(30870111),
                    from_uid: Some(-1),
                    duration: Some(2),
                    ..Default::default()
                });
        });
        let card = arena.hero.skill_group1[0];
        let (song, fervor) = if facet == 4 {
            (30870311, 30870321)
        } else {
            (30870111, 30870121)
        };
        arena.cast(10, card, 11);
        arena.cast(10, card, 10);
        assert!(arena.managers.buff.has_active_buff_id(10, song));
        assert_eq!(arena.managers.buff.has_active_buff_id(11, song), facet == 4);
        assert!(arena.managers.buff.has_active_buff_id(-1, 30870111));
        arena.cast(10, arena.hero.ex_skill.unwrap(), 10);
        assert!(arena.managers.buff.has_active_buff_id(10, fervor));
        assert_eq!(
            arena.managers.buff.has_active_buff_id(11, fervor),
            facet == 4
        );
        assert!(arena.managers.buff.has_active_buff_id(-1, 30870111));
    }
}
