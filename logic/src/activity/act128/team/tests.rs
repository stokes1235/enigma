use super::*;
use database::{
    db::game::{friends, player_infos},
    models::game::heros::UserHeroModel,
};
use sqlx::sqlite::SqlitePoolOptions;

#[tokio::test]
async fn validates_assists_identity_bonds_and_persisted_state() {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);
    let tables = config::configs::get();
    let activity_id = 13919;
    let special = tables.character.get(3146).unwrap();
    let boost = tables.character.get(3134).unwrap();
    let boost_group = tables
        .activity128_bond_groups(activity_id)
        .unwrap()
        .into_iter()
        .find(|group| group.group_id == 10007)
        .unwrap();
    let career_group = tables
        .activity128_bond_groups(activity_id)
        .unwrap()
        .into_iter()
        .find(|group| group.group_id == 10001)
        .unwrap();
    let boss_id = tables
        .activity128_episode
        .iter()
        .find(|row| row.activity_id == activity_id)
        .unwrap()
        .stage;
    let other = tables.character.get(3084).unwrap();
    let db = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    database::run_migrations(&db).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at)
         VALUES (90, 'act128-owner', 0, 0), (91, 'act128-assist', 0, 0)",
    )
    .execute(&db)
    .await
    .unwrap();
    player_infos::create_player_info(&db, 91, 0).await.unwrap();
    friends::add_friend(&db, 90, 91).await.unwrap();
    let owned_special = UserHeroModel::new(90, db.clone())
        .create_hero(special.id)
        .await
        .unwrap();
    let owned_boost = UserHeroModel::new(90, db.clone())
        .create_hero(boost.id)
        .await
        .unwrap();
    let assisted_special = UserHeroModel::new(91, db.clone())
        .create_hero(special.id)
        .await
        .unwrap();
    let lender = UserHeroModel::new(91, db.clone());
    let assisted_other = lender.create_hero(other.id).await.unwrap();
    lender
        .update_destiny_stone(other.id, 308401)
        .await
        .unwrap();

    let mut owned = empty_slots();
    owned[0] = local_slot(owned_special);
    owned[1] = local_slot(owned_boost);
    let reply = set(
        &db,
        90,
        activity_id,
        boss_id,
        owned.clone(),
        empty_slots(),
        boost_group.group_id,
    )
    .await
    .unwrap();
    assert_eq!(
        reply.act_mode_team.unwrap().add_bond_group_id,
        Some(boost_group.group_id)
    );

    let skills = battle_bond_skills(&db,90,13500425,120395101).await.unwrap();
    assert!(skills.contains(&120390119));
    assert!(!skills.contains(&120390120));
    assert!(battle_bond_skills(&db,90,13500426,120395201).await.unwrap().is_empty());

    let mut assisted = empty_slots();
    assisted[0] = assist_slot(assisted_other, 91);
    let reply = set(&db, 90, activity_id, boss_id, assisted, empty_slots(), 0)
        .await
        .unwrap();
    let team = reply.act_mode_team.unwrap();
    let borrowed = &team.front_hero_infos[0];
    assert_eq!(borrowed.tag1s, [4]);
    assert_eq!(borrowed.tag2s, [102, 108, 126, 128, 129]);
    assert!(
        team.back_hero_infos
            .iter()
            .all(|slot| slot.tag1s.is_empty() && slot.tag2s.is_empty())
    );
    let assist = borrowed.assist_hero_info.as_ref().unwrap();
    assert_eq!(assist.hero_uid, Some(assisted_other));
    assert_eq!(assist.is_friend, Some(true));

    let mut duplicate = owned.clone();
    duplicate[1] = assist_slot(assisted_special, 91);
    assert!(
        set(&db, 90, activity_id, boss_id, duplicate, empty_slots(), 0,)
            .await
            .is_err()
    );
    let mut self_assist = empty_slots();
    self_assist[0] = assist_slot(owned_special, 90);
    assert!(
        set(&db, 90, activity_id, boss_id, self_assist, empty_slots(), 0,)
            .await
            .is_err()
    );
    assert!(
        set(
            &db,
            90,
            activity_id,
            boss_id,
            owned.clone(),
            empty_slots(),
            career_group.group_id,
        )
        .await
        .is_err()
    );
    assert!(
        set(
            &db,
            90,
            activity_id,
            boss_id,
            vec![Act128ActModeHeroSlot::default(); 3],
            empty_slots(),
            0,
        )
        .await
        .is_err()
    );
    assert!(matches!(
        from_state(&db, 90, activity_id, boss_id, "{").await,
        Err(AppError::Serde(_))
    ));
    let invalid_stored = serde_json::to_string(&StoredTeam {
        front: vec![Act128ActModeHeroSlot::default(); 3],
        back: empty_slots(),
        add_bond_group_id: 0,
    })
    .unwrap();
    assert!(matches!(
        from_state(&db, 90, activity_id, boss_id, &invalid_stored).await,
        Err(AppError::InvalidRequest)
    ));
    let invalid_bond = serde_json::to_string(&StoredTeam {
        front: owned,
        back: empty_slots(),
        add_bond_group_id: career_group.group_id,
    })
    .unwrap();
    assert!(matches!(
        from_state(&db, 90, activity_id, boss_id, &invalid_bond).await,
        Err(AppError::InvalidRequest)
    ));
}

#[test]
fn added_bond_requires_the_exact_special_owner_and_highest_non_full_group() {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);
    let tables = config::configs::get();
    let hero = |id, stone| tables.activity128_bond_hero(id, stone).unwrap();
    let activity_id = 13919;

    assert!(validate_add_bond(activity_id, 10007, &[hero(3146, 0), hero(3134, 0)]).is_ok());
    assert!(validate_add_bond(activity_id, 10007, &[hero(3051, 0), hero(3134, 0)]).is_err());
    assert!(
        validate_add_bond(
            activity_id,
            10008,
            &[hero(3146, 0), hero(3134, 0), hero(3139, 0), hero(3120, 0),],
        )
        .is_err()
    );
    assert!(
        validate_add_bond(
            activity_id,
            10011,
            &[
                hero(3146, 0),
                hero(3073, 0),
                hero(3076, 0),
                hero(3081, 0),
                hero(3094, 0),
            ],
        )
        .is_err()
    );
    let groups = tables.activity128_bond_groups(activity_id).unwrap();
    let damage = groups.iter().find(|group| group.group_id == 10019).unwrap();
    let support = groups.iter().find(|group| group.group_id == 10020).unwrap();
    assert!(damage.matches(&hero(3051, 0)));
    assert!(!support.matches(&hero(3051, 0)));
    assert!(damage.matches(&hero(3051, 305101)));
    assert!(support.matches(&hero(3051, 305101)));
}

fn empty_slots() -> Vec<Act128ActModeHeroSlot> {
    vec![Act128ActModeHeroSlot::default(); SLOTS_PER_LINE]
}

fn local_slot(uid: i64) -> Act128ActModeHeroSlot {
    Act128ActModeHeroSlot {
        uid: Some(uid),
        is_friend: Some(false),
        friend_user_id: Some(0),
    }
}

fn assist_slot(uid: i64, owner_id: i64) -> Act128ActModeHeroSlot {
    Act128ActModeHeroSlot {
        uid: Some(uid),
        is_friend: Some(true),
        friend_user_id: Some(owner_id),
    }
}

#[tokio::test]
async fn faith_lineup_keeps_field_tags_and_updates_ge_tian_ritual_on_load() {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);
    let db = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    database::run_migrations(&db).await.unwrap();
    let player_id = 92;
    let activity_id = 13919;
    let boss_id = 2;
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at)
         VALUES (?, 'faith-lineup', 0, 0)",
    )
    .bind(player_id)
    .execute(&db)
    .await
    .unwrap();
    let model = UserHeroModel::new(player_id, db.clone());
    let mut slots = Vec::new();
    for hero_id in [3141, 3053, 3146, 3117, 3108, 3084, 3100, 3123] {
        slots.push(local_slot(model.create_hero(hero_id).await.unwrap()));
    }
    model.update_destiny_stone(3053, 305301).await.unwrap();
    let team = set(
        &db,
        player_id,
        activity_id,
        boss_id,
        slots[..4].to_vec(),
        slots[4..].to_vec(),
        10010,
    )
    .await
    .unwrap()
    .act_mode_team
    .unwrap();
    assert_eq!(team.front_hero_infos[0].tag1s, [3]);
    assert_eq!(team.back_hero_infos[1].tag1s, [4]);
    assert_eq!(team.back_hero_infos[1].tag2s, [102, 126, 128, 129]);
    let count_tag = |team: &Act128ActModeTeam, tag| {
        team.front_hero_infos
            .iter()
            .chain(&team.back_hero_infos)
            .filter(|hero| hero.tag2s.contains(&tag))
            .count()
    };
    assert_eq!(count_tag(&team, 108), 2);
    assert_eq!(count_tag(&team, 129), 2);
    let skills = battle_bond_skills(&db, player_id, 13500426, 120395201)
        .await
        .unwrap();
    assert!(skills.contains(&120390137) && skills.contains(&120390161));
    assert!(!skills.contains(&120390138));

    model.update_destiny_stone(3084, 308401).await.unwrap();
    let state = activity_state::get(&db, player_id, activity_id, ActivityStateKind::Act128ModeTeam)
        .await
        .unwrap();
    let (_, _, stored) = state.get(&boss_id).unwrap();
    let reloaded = from_state(&db, player_id, activity_id, boss_id, stored)
        .await
        .unwrap();
    assert_eq!(reloaded.back_hero_infos[1].tag2s, [102, 108, 126, 128, 129]);
    assert_eq!(count_tag(&reloaded, 108), 3);
    assert_eq!(count_tag(&reloaded, 129), 2);
    let skills = battle_bond_skills(&db, player_id, 13500426, 120395201)
        .await
        .unwrap();
    assert!(skills.contains(&120390138) && skills.contains(&120390161));
    assert!(!skills.contains(&120390137));
}

#[tokio::test]
async fn saved_inspiration_team_enables_both_halves_of_only_its_highest_tier() {
    let _ = config::init(&format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR")));
    let tables = config::get();
    let db = SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&db).await.unwrap();
    sqlx::query("INSERT INTO users (id,username,created_at,updated_at) VALUES(27,'inspiration',0,0)").execute(&db).await.unwrap();
    let model = UserHeroModel::new(27, db.clone());
    let mut slots = vec![Act128ActModeHeroSlot::default(); 8];
    for (i, hero) in tables.character.iter().filter(|r| r.is_online == "1" && r.battle_tag.split('#').any(|tag| tag == "113")).take(4).enumerate() {
        slots[i] = local_slot(model.create_hero(hero.id).await.unwrap());
        set(&db, 27, 13919, 2, slots[..4].to_vec(), slots[4..].to_vec(), 0).await.unwrap();
        let selected = battle_bond_skills(&db, 27, 13500426, 120395201).await.unwrap();
        let bonus: Vec<_> = selected.into_iter().filter(|id| (120390128..=120390130).contains(id) || (120391128..=120391130).contains(id)).collect();
        let expected = match i + 1 {
            1 => vec![],
            2 => vec![120390128,120391128],
            3 | 4 => vec![120390129,120391129],
            _ => unreachable!(),
        };
        assert_eq!(bonus, expected);
    }
    slots[4] = local_slot(model.create_hero(3146).await.unwrap());
    set(&db, 27, 13919, 2, slots[..4].to_vec(), slots[4..].to_vec(), 10010).await.unwrap();
    let skills = battle_bond_skills(&db, 27, 13500426, 120395201).await.unwrap();
    assert!(skills.contains(&120390130) && skills.contains(&120391130));
    assert!(!skills.contains(&120390129) && !skills.contains(&120391129));
}
