//! Exercise the actual server adapter, card execution and settlement transaction.
//! Enemy HP/attack are controlled fixtures; artefact growth is never fabricated.

use super::*;
use crate::logic::rouge::{bag::RunBag, flow, map::MapNode};
use battle::dungeon::{BuiltFight, FightOptions};
use database::{
    db::game::{battle as battle_db, rouge},
    models::game::{heros::UserHeroModel, rouge::RougeRun},
};
use sonettobuf::{
    BeginRoundOper, BeginRoundRequest, BuffInfo, FightGroup, FightTeam, HeroAttribute,
};
use sqlx::sqlite::SqlitePoolOptions;

const USER: i64 = 188;
const HERO: i32 = 3003;
const EVENT: i32 = 101101;
const NODE: i32 = 10;
const SCARAB: i32 = 8320310;

#[path = "opening_hand_tests.rs"]
mod opening_hand_tests;

struct Fixture {
    db: SqlitePool,
    group: FightGroup,
    actor: i64,
    item: i64,
    episode: i32,
    battle: i32,
}

#[tokio::test]
async fn rouge_battle_loads_saved_psychube_when_the_request_omits_it() {
    let mut fixture = Fixture::new().await;
    let default = database::db::game::equipment::add_equipment(&fixture.db, USER, 1501, 1)
        .await
        .unwrap()[0];
    let chosen = database::db::game::equipment::add_equipment(&fixture.db, USER, 1541, 1)
        .await
        .unwrap()[0];
    sqlx::query("UPDATE heroes SET default_equip_uid = ? WHERE uid = ?")
        .bind(default)
        .bind(fixture.actor)
        .execute(&fixture.db)
        .await
        .unwrap();
    let mut team: RougeTeamInfo = serde_json::from_str(&fixture.run().await.team).unwrap();
    team.battle_hero_list[0].equip_uid = Some(chosen);
    sqlx::query("UPDATE user_rouge_run SET team = ? WHERE user_id = ? AND season = 1")
        .bind(serde_json::to_string(&team).unwrap())
        .bind(USER)
        .execute(&fixture.db)
        .await
        .unwrap();

    let fight = fixture.build().await.fight;
    assert_eq!(fight.attacker.unwrap().entitys[0].equip_uid, Some(chosen));
    fixture.group.equips.push(sonettobuf::FightEquip {
        hero_uid: Some(fixture.actor),
        equip_uid: vec![default],
        ..Default::default()
    });
    let fight = fixture.build().await.fight;
    assert_eq!(
        fight.attacker.unwrap().entitys[0].equip_uid,
        Some(default),
        "an explicit fight selection wins"
    );
    fixture.group.equips.clear();
    team.battle_hero_list[0].equip_uid = Some(0);
    sqlx::query("UPDATE user_rouge_run SET team = ? WHERE user_id = ? AND season = 1")
        .bind(serde_json::to_string(&team).unwrap())
        .bind(USER)
        .execute(&fixture.db)
        .await
        .unwrap();
    let fight = fixture.build().await.fight;
    assert_eq!(
        fight.attacker.unwrap().entitys[0]
            .equip_uid
            .unwrap_or_default(),
        0,
        "an explicit empty Rouge slot stays empty"
    );
}

impl Fixture {
    async fn new() -> Self {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/excel2json");
        config::init(data.to_str().unwrap()).unwrap();
        let db = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        database::run_migrations(&db).await.unwrap();
        sqlx::query(
            "INSERT INTO users (id, username, created_at, updated_at)
             VALUES (?, 'rouge-real-growth', 0, 0)",
        )
        .bind(USER)
        .execute(&db)
        .await
        .unwrap();
        let actor = UserHeroModel::new(USER, db.clone())
            .create_hero(HERO)
            .await
            .unwrap();
        rouge::get_or_create_start(&db, USER, 1).await.unwrap();
        sqlx::query(
            "UPDATE user_rouge_start SET state = 4, difficulty = 1, style = 1,
             hero_ids = '[3003]' WHERE user_id = ? AND season = 1",
        )
        .bind(USER)
        .execute(&db)
        .await
        .unwrap();
        let graph = LayerMap {
            layer_id: 111,
            stages: 3,
            nodes: vec![
                MapNode {
                    stage: 0,
                    node_id: 1,
                    last: vec![],
                    next: vec![NODE],
                    event_id: 0,
                    node_type: 0,
                },
                MapNode {
                    stage: 1,
                    node_id: NODE,
                    last: vec![1],
                    next: vec![20],
                    event_id: EVENT,
                    node_type: 2,
                },
                MapNode {
                    stage: 2,
                    node_id: 20,
                    last: vec![NODE],
                    next: vec![],
                    event_id: 108101,
                    node_type: 8,
                },
            ],
        };
        let team = RougeTeamInfo {
            battle_hero_list: vec![RougeBattleHero {
                index: Some(1),
                hero_id: Some(HERO),
                ..Default::default()
            }],
            hero_life_list: vec![RougeHeroLife {
                hero_id: Some(HERO),
                life: Some(1000),
            }],
            hero_info_list: vec![RougeHeroInfo {
                hero_id: Some(HERO),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut bag = RunBag {
            rows: 8,
            cols: 8,
            items: vec![],
            uid_counter: 0,
        };
        let item = bag.add(SCARAB).unwrap().uid;
        bag.place(item, -1, -1, 0).unwrap();
        sqlx::query(
            "INSERT INTO user_rouge_run
             (user_id, season, layer_index, layer_id, stage, node_id, seed, graph,
              coin, power, power_limit, team, bag, middle_state, details, updated_at)
             VALUES (?, 1, 0, 111, 1, ?, 41, ?, 0, 40, 40, ?, ?, '{}', ?, 0)",
        )
        .bind(USER)
        .bind(NODE)
        .bind(serde_json::to_string(&graph).unwrap())
        .bind(serde_json::to_string(&team).unwrap())
        .bind(serde_json::to_string(&bag).unwrap())
        .bind(serde_json::to_string(&flow::Details::default()).unwrap())
        .execute(&db)
        .await
        .unwrap();
        let episode = config::configs::get().rouge_fight_episode(EVENT).unwrap();
        let battle = config::configs::get()
            .episode
            .get(episode)
            .unwrap()
            .battle_id;
        Self {
            db,
            group: FightGroup {
                hero_list: vec![actor],
                ..Default::default()
            },
            actor,
            item,
            episode,
            battle,
        }
    }

    async fn run(&self) -> RougeRun {
        rouge::get_run(&self.db, USER, 1).await.unwrap().unwrap()
    }

    async fn build(&self) -> BuiltFight {
        crate::logic::battle_setup::dungeon::build_fight(
            &self.db,
            USER,
            self.episode,
            self.battle,
            &self.group,
            FightOptions::default(),
            None,
        )
        .await
        .unwrap()
    }

    async fn store_bag(&self, bag: &RunBag) {
        sqlx::query("UPDATE user_rouge_run SET bag = ? WHERE user_id = ? AND season = 1")
            .bind(serde_json::to_string(bag).unwrap())
            .bind(USER)
            .execute(&self.db)
            .await
            .unwrap();
    }

    async fn fight_id(&self) -> i64 {
        battle_db::create_fight_instance(
            &self.db,
            battle_db::NewFightInstance {
                user_id: USER,
                episode_id: self.episode,
                battle_id: self.battle,
                multiplication: 1,
                entry_cost: "{}",
                checkpoint: "{}",
                created_at: 0,
            },
        )
        .await
        .unwrap()
    }
}

#[tokio::test]
async fn incantation_unlock_is_returned_by_a_real_battle_round() {
    let f = Fixture::new().await;
    let mut details = flow::details(&f.run().await);
    // The player activated the core after this exploration run was created.
    // Its old snapshot must not silently suppress the now-unlocked mechanic.
    details.outside_genius = Some(vec![]);
    sqlx::query("UPDATE user_rouge_run SET details = ? WHERE user_id = ? AND season = 1")
        .bind(serde_json::to_string(&details).unwrap())
        .bind(USER)
        .execute(&f.db)
        .await
        .unwrap();
    rouge::insert_genius(&f.db, USER, 1, 401).await.unwrap();
    let built = f.build().await;
    assert!(built.rouge.as_ref().unwrap().incantation_rules.is_some());
    assert_eq!(
        flow::details(&f.run().await).outside_genius,
        Some(vec![]),
        "preparing a battle must not rewrite the exploration's frozen map and drop snapshot"
    );
    let mut fight = start_controlled_with_actions(built, f.actor, 1_000_000, 0, 2);
    assert!(fight.card_info_push().act_point.unwrap_or_default() >= 3);
    let reply = battle::dungeon::begin_round(
        &mut fight,
        BeginRoundRequest {
            opers: (0..3)
                .map(|_| BeginRoundOper {
                    oper_type: Some(2),
                    param1: Some(1),
                    to_id: Some(-1),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        },
    )
    .unwrap();
    let round = reply.round.unwrap();
    let effects = round
        .fight_step
        .iter()
        .flat_map(|s| &s.act_effect)
        .filter_map(|e| {
            e.effect_type
                .filter(|id| matches!(id, 183 | 184))
                .map(|id| (id, e.effect_num, e.config_effect))
        })
        .collect::<Vec<_>>();
    assert!(
        effects
            .iter()
            .any(|(id, level, _)| *id == 183 && level.unwrap_or_default() > 0)
    );
}

#[tokio::test]
async fn incantation_core_and_caps_read_both_old_snapshot_and_paid_growth() {
    let f = Fixture::new().await;
    assert!(f.build().await.rouge.unwrap().incantation_rules.is_none());
    rouge::insert_genius(&f.db, USER, 1, 411).await.unwrap();
    rouge::insert_genius(&f.db, USER, 1, 416).await.unwrap();
    assert!(
        f.build().await.rouge.unwrap().incantation_rules.is_none(),
        "cap upgrades alone must not unlock the core"
    );
    rouge::insert_genius(&f.db, USER, 1, 401).await.unwrap();
    let rules = f.build().await.rouge.unwrap().incantation_rules.unwrap();
    assert_eq!(
        (rules.syntony_level_limit, rules.resonance_level_limit),
        (6, 6)
    );

    // A stored snapshot remains usable if the outside list is missing in an
    // older save; never require a duplicate row for already frozen unlocks.
    sqlx::query("DELETE FROM user_rouge_genius WHERE user_id = ? AND season = 1")
        .bind(USER)
        .execute(&f.db)
        .await
        .unwrap();
    let mut details = flow::details(&f.run().await);
    details.outside_genius = Some(vec![401, 411]);
    sqlx::query("UPDATE user_rouge_run SET details = ? WHERE user_id = ? AND season = 1")
        .bind(serde_json::to_string(&details).unwrap())
        .bind(USER)
        .execute(&f.db)
        .await
        .unwrap();
    let rules = f.build().await.rouge.unwrap().incantation_rules.unwrap();
    assert_eq!(
        (rules.syntony_level_limit, rules.resonance_level_limit),
        (6, 5)
    );
}

#[tokio::test]
async fn incantation_legacy_catalyst_has_its_core_effect_without_modifying_growth() {
    let f = Fixture::new().await;
    for style in [5, 6] {
        sqlx::query("UPDATE user_rouge_start SET style = ? WHERE user_id = ? AND season = 1")
            .bind(style)
            .bind(USER)
            .execute(&f.db)
            .await
            .unwrap();
        let rules = f.build().await.rouge.unwrap().incantation_rules.unwrap();
        assert_eq!(
            (rules.syntony_level_limit, rules.resonance_level_limit),
            (5, 5)
        );
        assert!(rouge::list_genius(&f.db, USER, 1).await.unwrap().is_empty());
        assert!(flow::details(&f.run().await).outside_genius.is_none());
    }
    sqlx::query("UPDATE user_rouge_start SET style = 4 WHERE user_id = ? AND season = 1")
        .bind(USER)
        .execute(&f.db)
        .await
        .unwrap();
    assert!(f.build().await.rouge.unwrap().incantation_rules.is_none());

    // Exercise the actual battle reply with the old catalyst-only save.
    sqlx::query("UPDATE user_rouge_start SET style = 5 WHERE user_id = ? AND season = 1")
        .bind(USER)
        .execute(&f.db)
        .await
        .unwrap();
    let mut fight = start_controlled_with_actions(f.build().await, f.actor, 1_000_000, 0, 2);
    assert!(fight.card_info_push().act_point.unwrap_or_default() >= 3);
    let reply = battle::dungeon::begin_round(
        &mut fight,
        BeginRoundRequest {
            opers: (0..3)
                .map(|_| BeginRoundOper {
                    oper_type: Some(2),
                    param1: Some(1),
                    to_id: Some(-1),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        reply
            .round
            .unwrap()
            .fight_step
            .iter()
            .flat_map(|step| &step.act_effect)
            .any(|effect| effect.effect_type == Some(183) && effect.effect_num == Some(2))
    );
}

#[tokio::test]
async fn golden_firefly_and_syntony_resonance_disks_use_the_real_bag_and_battle_entry() {
    let f = Fixture::new().await;
    let mut bag = RunBag {
        rows: 8,
        cols: 8,
        items: vec![],
        uid_counter: 0,
    };
    for (id, row, col) in [
        (8320408, 3, 3),
        (8140401, 2, 3),
        (8140401, 2, 4),
        (8140401, 3, 2),
        (8140401, 4, 2),
        (8140501, 6, 4),
        (8240502, 6, 5),
    ] {
        let item = bag.add(id).unwrap();
        bag.place(item.uid, row, col, 0).unwrap();
    }
    f.store_bag(&bag).await;
    let built = f.build().await;
    let context = built.rouge.as_ref().unwrap();
    let firefly = context
        .artefacts
        .iter()
        .find(|item| item.item_id == 8320408)
        .unwrap();
    assert_eq!(firefly.syntony_in_range_count, 4);
    assert_eq!(
        context
            .artefacts
            .iter()
            .filter(|item| item.item_id == 8140401)
            .count(),
        4
    );
    let fight = start_controlled_with_actions(built, f.actor, 1_000_000, 0, 0);
    let ally = fight.entity_info(f.actor).unwrap();
    assert_eq!(
        ally.buffs
            .iter()
            .find(|buff| buff.buff_id == Some(90001))
            .unwrap()
            .layer,
        Some(4)
    );
    let enemy = fight.entity_info(-1).unwrap();
    assert_eq!(
        enemy
            .buffs
            .iter()
            .find(|buff| buff.buff_id == Some(90101))
            .unwrap()
            .layer,
        Some(12)
    );
}

#[tokio::test]
async fn inlaid_syntony_and_resonance_disks_enhance_holders_without_triggering_as_placed_disks() {
    let f = Fixture::new().await;
    let mut bag = RunBag {
        rows: 8,
        cols: 8,
        items: vec![],
        uid_counter: 0,
    };
    let horn = bag.add(8310405).unwrap();
    bag.place(horn.uid, -1, -1, 0).unwrap();
    let claw = bag.add(8310510).unwrap();
    bag.place(claw.uid, -1, -1, 0).unwrap();
    let syntony = bag.add(8140401).unwrap();
    let resonance = bag.add(8240502).unwrap();
    bag.inlay(horn.uid, 0, syntony.uid, 1).unwrap();
    bag.inlay(claw.uid, 0, resonance.uid, 3).unwrap();
    f.store_bag(&bag).await;
    let built = f.build().await;
    let context = built.rouge.as_ref().unwrap();
    assert_eq!(
        context
            .artefacts
            .iter()
            .find(|item| item.uid == horn.uid)
            .unwrap()
            .count2,
        5
    );
    assert_eq!(
        context
            .artefacts
            .iter()
            .find(|item| item.uid == claw.uid)
            .unwrap()
            .count2,
        2
    );
    assert!(
        !context
            .artefacts
            .iter()
            .any(|item| matches!(item.item_id, 8140401 | 8240502))
    );
    let fight = start_controlled_with_actions(built, f.actor, 1_000_000, 0, 0);
    assert!(
        !fight
            .entity_info(f.actor)
            .unwrap()
            .buffs
            .iter()
            .any(|buff| buff.buff_id == Some(90001))
    );
    assert!(
        !fight
            .entity_info(-1)
            .unwrap()
            .buffs
            .iter()
            .any(|buff| buff.buff_id == Some(90101))
    );
}

fn incantation_rate(built: &BuiltFight, actor: i64) -> i32 {
    built
        .sp_attributes
        .iter()
        .find(|(uid, _)| *uid == actor)
        .and_then(|(_, attr)| attr.normal_skill_rate)
        .unwrap_or_default()
}

fn start_controlled(built: BuiltFight, actor: i64, enemy_hp: i32) -> battle::Battle {
    start_controlled_with_goldfinches(built, actor, enemy_hp, 0)
}

fn start_controlled_with_goldfinches(
    built: BuiltFight,
    actor: i64,
    enemy_hp: i32,
    coins: i32,
) -> battle::Battle {
    start_controlled_with_actions(built, actor, enemy_hp, coins, 1)
}

fn start_controlled_with_actions(
    mut built: BuiltFight,
    actor: i64,
    enemy_hp: i32,
    coins: i32,
    bonus_actions: usize,
) -> battle::Battle {
    // Preserve the production adapter's ex/sp attributes and frozen context.
    // Remove unrelated waves/AI. Real rank-one draws are moved and composed
    // into a rank-two ordinary card, never replaced by a fabricated counter.
    built.fight.battle_id = Some(0);
    let attacker = built.fight.attacker.as_mut().unwrap();
    assert_eq!(attacker.entitys.len(), 1);
    let hero = &mut attacker.entitys[0];
    assert_eq!(hero.uid, Some(actor));
    hero.attr.as_mut().unwrap().attack = Some(10_000);
    hero.passive_skill.clear();
    // Verified plain 709#1 carrier supplies one extra action point, making
    // the single hero's move+play sequence legal without free-card semantics.
    hero.buffs = (0..bonus_actions)
        .map(|index| BuffInfo {
            uid: Some(900 + index as i64),
            buff_id: Some(2_137_001),
            from_uid: Some(actor),
            layer: Some(1),
            ..Default::default()
        })
        .collect();
    built.fight.defender = Some(FightTeam {
        entitys: vec![FightEntityInfo {
            uid: Some(-1),
            team_type: Some(2),
            level: Some(1),
            current_hp: Some(enemy_hp),
            attr: Some(HeroAttribute {
                hp: Some(enemy_hp),
                attack: Some(1),
                ..Default::default()
            }),
            buffs: (coins > 0)
                .then(|| BuffInfo {
                    uid: Some(901),
                    buff_id: Some(4_190_006),
                    from_uid: Some(-1),
                    count: Some(1),
                    layer: Some(coins),
                    ..Default::default()
                })
                .into_iter()
                .collect(),
            ..Default::default()
        }],
        ..Default::default()
    });
    battle::Battle::start(
        battle::catalog::BattleCatalog::new(config::configs::get()),
        built,
        42,
    )
    .unwrap()
}

#[tokio::test]
async fn monster_goldfinches_survive_victory_settlement_without_double_award() {
    let f = Fixture::new().await;
    let built = f.build().await;
    let fight_id = f.fight_id().await;
    let mut active = ActiveBattle {
        fight_id: Some(fight_id),
        chapter_id: ROUGE_CHAPTER_ID,
        episode_id: f.episode,
        battle_id: f.battle,
        runtime: start_controlled_with_goldfinches(built, f.actor, 1, 35),
        fight_group: Some(f.group.clone()),
        ..Default::default()
    };
    cast_rank_two(&mut active.runtime);
    assert_eq!(active.runtime.outcome(), battle::BattleOutcome::Victory);
    assert_eq!(active.runtime.rouge_resources().unwrap().coin, 35);
    settle_active(&f.db, USER, &active).await.unwrap();
    let after = f.run().await.coin;
    assert!(
        after >= 35,
        "the event may also award its normal victory reward"
    );
    assert!(settle_active(&f.db, USER, &active).await.is_err());
    assert_eq!(f.run().await.coin, after);
}

fn cast_rank_two(battle: &mut battle::Battle) -> i32 {
    assert!(battle.card_info_push().act_point.unwrap_or_default() >= 2);
    let hand = battle.card_info_push().card_group;
    let (left, right) = hand
        .iter()
        .enumerate()
        .find_map(|(left, card)| {
            hand.iter()
                .enumerate()
                .skip(left + 2)
                .find_map(|(right, other)| {
                    (card.uid == other.uid
                        && card.skill_id == other.skill_id
                        && !card.temp_card.unwrap_or_default()
                        && !other.temp_card.unwrap_or_default()
                        && matches!(card.card_type, None | Some(0)))
                    .then_some((left, right))
                })
        })
        .expect("same-seed real draws must contain a movable pair of ordinary rank-one cards");
    assert_eq!(
        left, 0,
        "keep the controlled pair's post-composition position explicit"
    );
    let actor = battle.entity_info(hand[left].uid.unwrap()).unwrap();
    let rank_one = hand[left].skill_id.unwrap();
    let skill_id = [&actor.skill_group1, &actor.skill_group2]
        .into_iter()
        .find_map(|group| {
            group
                .iter()
                .position(|id| *id == rank_one)
                .and_then(|index| group.get(index + 1))
                .copied()
        })
        .expect("the character's real basic skill group supplies its next rank");
    assert_eq!(
        config::configs::get()
            .skill
            .get(skill_id)
            .unwrap()
            .skill_rank,
        2
    );
    let reply = battle::dungeon::begin_round(
        battle,
        BeginRoundRequest {
            opers: vec![
                BeginRoundOper {
                    oper_type: Some(1),
                    param1: Some(right as i32 + 1),
                    param2: Some(left as i32 + 2),
                    ..Default::default()
                },
                BeginRoundOper {
                    oper_type: Some(2),
                    param1: Some(left as i32 + 1),
                    to_id: Some(-1),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    )
    .unwrap();
    fn contains_skill(steps: &[sonettobuf::FightStep], skill_id: i32) -> bool {
        steps.iter().any(|step| {
            step.act_id == Some(skill_id)
                || step.act_effect.iter().any(|effect| {
                    effect
                        .fight_step
                        .as_ref()
                        .is_some_and(|step| contains_skill(std::slice::from_ref(step), skill_id))
                })
        })
    }
    assert!(contains_skill(&reply.round.unwrap().fight_step, skill_id));
    let summary = battle.rouge_summary().unwrap();
    assert_eq!((summary.casts, summary.rank2_casts), (1, 1));
    skill_id
}

#[tokio::test]
async fn antique_scythe_bonus_reaches_real_battle_damage_and_counts_nearby_weapons() {
    let f = Fixture::new().await;
    let mut bag = RunBag {
        rows: 8,
        cols: 8,
        items: vec![],
        uid_counter: 0,
    };
    f.store_bag(&bag).await;
    let without = f.build().await;
    let damage_rate = |built: &BuiltFight| {
        built
            .ex_attributes
            .iter()
            .find(|(uid, _)| *uid == f.actor)
            .and_then(|(_, attr)| attr.add_dmg)
            .unwrap_or_default()
    };
    let base = damage_rate(&without);

    let scythe = bag.add(8310022).unwrap().uid;
    bag.place(scythe, 2, 2, 0).unwrap();
    f.store_bag(&bag).await;
    let with_scythe = f.build().await;
    assert_eq!(damage_rate(&with_scythe), base + 200);

    let weapon = bag.add(8110021).unwrap().uid;
    bag.place(weapon, 1, 2, 0).unwrap();
    f.store_bag(&bag).await;
    let with_neighbor = f.build().await;
    assert_eq!(damage_rate(&with_neighbor), base + 400);

    let mut without = start_controlled(without, f.actor, 1_000_000);
    let mut with = start_controlled(with_scythe, f.actor, 1_000_000);
    assert_eq!(cast_rank_two(&mut without), cast_rank_two(&mut with));
    let plain = without.rouge_summary().unwrap().damage_dealt;
    let boosted = with.rouge_summary().unwrap().damage_dealt;
    assert!(
        boosted > plain,
        "the applied bonus must alter real damage: {plain} -> {boosted}"
    );
}

#[tokio::test]
async fn entry_resources_are_frozen_before_battle_and_commit_atomically() {
    let f = Fixture::new().await;
    let mut bag: RunBag = serde_json::from_str(&f.run().await.bag).unwrap();
    let disk = bag.add(8140101).unwrap().uid;
    bag.place(disk, -1, -1, 0).unwrap();
    f.store_bag(&bag).await;
    sqlx::query("UPDATE user_rouge_run SET power = 20 WHERE user_id = ? AND season = 1")
        .bind(USER)
        .execute(&f.db)
        .await
        .unwrap();
    let request = sonettobuf::StartDungeonRequest {
        chapter_id: Some(ROUGE_CHAPTER_ID),
        episode_id: Some(f.episode),
        fight_group: Some(f.group.clone()),
        ..Default::default()
    };
    let mut active = ActiveBattle::prepare(&f.db, USER, f.episode, f.battle, request)
        .await
        .unwrap();
    assert_eq!(
        f.run().await.power,
        20,
        "preparation must not write entry effects"
    );
    assert_eq!(active.runtime.rouge_resources().unwrap().power, 22);
    let attacker = active.runtime.reconnect_state().0.attacker.unwrap();
    assert_eq!(
        attacker.power,
        Some(15),
        "ordinary battle energy is separate"
    );
    assert!(
        attacker
            .ex_team_str
            .as_deref()
            .unwrap()
            .starts_with("0#22#40#")
    );
    assert_eq!(
        attacker
            .skill_infos
            .iter()
            .map(|skill| (skill.skill_id, skill.need_power, skill.r#type))
            .collect::<Vec<_>>(),
        vec![
            (Some(800000002), Some(5), Some(1)),
            (Some(800000001), Some(3), Some(1))
        ],
    );

    // A competing map change invalidates the complete prepared snapshot; it
    // must neither grant the entry resource nor create an active fight.
    sqlx::query("UPDATE user_rouge_run SET coin = 1 WHERE user_id = ? AND season = 1")
        .bind(USER)
        .execute(&f.db)
        .await
        .unwrap();
    assert!(
        active
            .activate(&f.db, USER, &Default::default())
            .await
            .is_err()
    );
    assert_eq!((f.run().await.power, f.run().await.coin), (20, 1));
    assert!(
        battle_db::load_active_fight(&f.db, USER)
            .await
            .unwrap()
            .is_none()
    );

    sqlx::query("UPDATE user_rouge_run SET coin = 0 WHERE user_id = ? AND season = 1")
        .bind(USER)
        .execute(&f.db)
        .await
        .unwrap();
    active
        .activate(&f.db, USER, &Default::default())
        .await
        .unwrap();
    assert_eq!(f.run().await.power, 22);
    active
        .use_cloth_skill(sonettobuf::UseClothSkillRequest {
            skill_id: Some(800000002),
            r#type: Some(2),
            from_id: Some(0),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(active.runtime.rouge_resources().unwrap().power, 17);
    assert_eq!(
        f.run().await.power,
        22,
        "combat spending is saved only at settlement"
    );
    battle_db::update_fight_checkpoint(
        &f.db,
        USER,
        active.fight_id.unwrap(),
        &active.checkpoint_json().unwrap(),
    )
    .await
    .unwrap();
    let record = battle_db::load_active_fight(&f.db, USER)
        .await
        .unwrap()
        .unwrap();
    let restored = ActiveBattle::restore(&f.db, USER, record).await.unwrap();
    assert_eq!(restored.runtime.rouge_resources().unwrap().power, 17);
    assert_eq!(
        f.run().await.power,
        22,
        "reconnect must not grant entry twice"
    );
}

#[tokio::test]
async fn actual_catalyst_spend_is_saved_once_with_victory() {
    let f = Fixture::new().await;
    let built = f.build().await;
    let mut active = ActiveBattle {
        fight_id: Some(f.fight_id().await),
        chapter_id: ROUGE_CHAPTER_ID,
        episode_id: f.episode,
        battle_id: f.battle,
        runtime: start_controlled(built, f.actor, 1),
        fight_group: Some(f.group.clone()),
        ..Default::default()
    };
    active
        .use_cloth_skill(sonettobuf::UseClothSkillRequest {
            skill_id: Some(800000002),
            r#type: Some(2),
            from_id: Some(0),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(active.runtime.rouge_resources().unwrap().spent_power, 5);
    assert_eq!(f.run().await.power, 40);
    cast_rank_two(&mut active.runtime);
    assert_eq!(active.runtime.outcome(), battle::BattleOutcome::Victory);
    settle_active(&f.db, USER, &active).await.unwrap();
    assert_eq!(f.run().await.power, 35);
    assert_eq!(flow::details(&f.run().await).consume_power, 5);
    assert!(settle_active(&f.db, USER, &active).await.is_err());
    assert_eq!(f.run().await.power, 35);
    assert_eq!(flow::details(&f.run().await).consume_power, 5);
}

#[tokio::test]
async fn rouge_node_retries_reuse_entry_rewards_after_retreat() {
    let f = Fixture::new().await;
    let mut bag: RunBag = serde_json::from_str(&f.run().await.bag).unwrap();
    let item = bag.add(8140601).unwrap().uid;
    bag.place(item, -1, -1, 0).unwrap();
    f.store_bag(&bag).await;
    let request = sonettobuf::StartDungeonRequest {
        chapter_id: Some(ROUGE_CHAPTER_ID),
        episode_id: Some(f.episode),
        fight_group: Some(f.group.clone()),
        ..Default::default()
    };
    let mut first = ActiveBattle::prepare(&f.db, USER, f.episode, f.battle, request.clone())
        .await
        .unwrap();
    first
        .activate(&f.db, USER, &Default::default())
        .await
        .unwrap();
    let earned = f.run().await.coin;
    assert!((2..=6).contains(&earned));
    // Simulate an older active checkpoint which already paid this reward.
    sqlx::query("UPDATE user_rouge_run SET details = json_remove(details, '$.last_battle_entry') WHERE user_id = ?")
        .bind(USER).execute(&f.db).await.unwrap();
    abort_active(&f.db, USER, &first).await.unwrap();
    let mut retry = ActiveBattle::prepare(&f.db, USER, f.episode, f.battle, request)
        .await
        .unwrap();
    retry
        .activate(&f.db, USER, &Default::default())
        .await
        .unwrap();
    assert_eq!(f.run().await.coin, earned);
    let mut next = f.run().await;
    next.node_id += 1;
    let next = crate::logic::rouge::project_battle_entry(&next, f.episode).unwrap();
    assert!((2..=6).contains(&(next.coin - earned)));
}

#[tokio::test]
async fn rouge_victory_after_removing_power_limit_artefact_uses_live_capacity() {
    let f = Fixture::new().await;
    let before = f.run().await;
    let mut bag: RunBag = serde_json::from_str(&before.bag).unwrap();
    let item = bag.add(8320109).unwrap().uid;
    bag.place(item, -1, -1, 0).unwrap();
    let mut after = before.clone();
    after.bag = serde_json::to_string(&bag).unwrap();
    flow::sync_artifact_limit(&mut after).unwrap();
    assert_eq!(after.power_limit, before.power_limit + 50);
    after.power = after.power_limit;
    flow::save_action(&f.db, &before, &mut after).await.unwrap();
    let mut active = ActiveBattle {
        fight_id: Some(f.fight_id().await),
        chapter_id: ROUGE_CHAPTER_ID,
        episode_id: f.episode,
        battle_id: f.battle,
        runtime: start_controlled(f.build().await, f.actor, 1),
        fight_group: Some(f.group.clone()),
        ..Default::default()
    };
    active
        .use_cloth_skill(sonettobuf::UseClothSkillRequest {
            skill_id: Some(800000002),
            r#type: Some(2),
            from_id: Some(0),
            ..Default::default()
        })
        .unwrap();
    let before = f.run().await;
    bag.remove(item).unwrap();
    let mut after = before.clone();
    after.bag = serde_json::to_string(&bag).unwrap();
    flow::sync_artifact_limit(&mut after).unwrap();
    flow::save_action(&f.db, &before, &mut after).await.unwrap();
    cast_rank_two(&mut active.runtime);
    assert_eq!(active.runtime.outcome(), battle::BattleOutcome::Victory);
    settle_active(&f.db, USER, &active).await.unwrap();
    let run = f.run().await;
    assert_eq!((run.power, run.power_limit), (35, 40));
    assert!(
        battle_db::load_active_fight(&f.db, USER)
            .await
            .unwrap()
            .is_none()
    );
}

#[test]
fn rouge_life_ratio_distinguishes_one_hp_from_death() {
    for (hp, expected) in [(0, 0), (1, 1), (99, 9), (10000, 1000)] {
        let hero = FightEntityInfo {
            current_hp: Some(hp),
            attr: Some(HeroAttribute {
                hp: Some(10000),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(life_ratio(&hero), expected);
    }
}

#[tokio::test]
async fn catalyst_spending_and_recovery_update_the_right_entrust_counter() {
    let f = Fixture::new().await;
    let mut base = f.run().await;
    base.coin = 50;
    base.spent_coin = 4;
    let mut details = flow::details(&base);
    details.consume_power = 2;
    base.details = serde_json::to_string(&details).unwrap();
    let initial = battle::rouge::Catalyst {
        coin: 50,
        power: 40,
        power_limit: 40,
        ..Default::default()
    };
    let result = battle::rouge::Resources {
        coin: 47,
        power: 38,
        power_limit: 40,
        spent_coin: 10,
        spent_power: 5,
    };
    for (kind, amount) in [(1, 7), (2, 10), (5, 3), (6, 5)] {
        let entrust = config::configs::get()
            .rouge_entrust
            .iter()
            .find(|entry| entry.r#type == kind)
            .expect("test requires each resource entrust type");
        let mut run = base.clone();
        run.middle_state = serde_json::json!({
            "pieces": [], "entrust_id": entrust.id, "entrust_progress": 0,
            "completed_entrusts": [], "middle_layer_id": run.middle_layer_id
        })
        .to_string();
        crate::logic::rouge::apply_battle_resources(&mut run, &initial, &result).unwrap();
        let middle: serde_json::Value = serde_json::from_str(&run.middle_state).unwrap();
        assert_eq!(middle["entrust_progress"], amount);
        assert_eq!((run.coin, run.power, run.spent_coin), (47, 38, 14));
        assert_eq!(flow::details(&run).consume_power, 7);
    }
    let mut stale = base.clone();
    stale.power -= 1;
    crate::logic::rouge::apply_battle_resources(&mut stale, &initial, &result).unwrap();
    assert_eq!((stale.power, stale.spent_coin), (37, 14));
    let mut invalid = result.clone();
    invalid.spent_power = 1; // a net loss of two cannot arise from spending one
    assert!(crate::logic::rouge::apply_battle_resources(&mut base, &initial, &invalid).is_err());
    assert_eq!((base.power, base.spent_coin), (40, 4));
}

#[tokio::test]
async fn placed_turn_artefacts_trigger_from_a_real_cast_and_round_transition() {
    let f = Fixture::new().await;
    let mut bag: RunBag = serde_json::from_str(&f.run().await.bag).unwrap();
    for item_id in [8110213, 8130803, 8230027, 8210314] {
        let uid = bag.add(item_id).unwrap().uid;
        bag.place(uid, -1, -1, 0).unwrap();
    }
    f.store_bag(&bag).await;
    let built = f.build().await;
    let mut fight = start_controlled(built, f.actor, 1_000_000);
    let amount = |fight: &battle::Battle, buff_id: i32| {
        fight
            .entity_info(f.actor)
            .unwrap()
            .buffs
            .iter()
            .filter(|buff| buff.buff_id == Some(buff_id))
            .map(|buff| buff.layer.unwrap_or_default())
            .sum::<i32>()
    };
    assert_eq!(amount(&fight, 90071), 1, "clockwork triggers at opening");
    cast_rank_two(&mut fight);
    assert_eq!(amount(&fight, 90091), 5, "the cane follows the real cast");
    assert!(
        amount(&fight, 90011) >= 2,
        "the slingshot grants Lucky for the selected cast"
    );
    assert_eq!(amount(&fight, 90001), 1, "the glove triggers at round end");
    assert_eq!(
        amount(&fight, 90071),
        2,
        "clockwork triggers again in round two"
    );
}

#[tokio::test]
async fn portable_generator_freezes_charged_gun_into_real_battle_context() {
    let f = Fixture::new().await;
    let mut bag = RunBag {
        rows: 8,
        cols: 8,
        items: vec![],
        uid_counter: 0,
    };
    let generator = bag.add(8320811).unwrap().uid;
    let gun = bag.add(8310815).unwrap().uid;
    bag.place(generator, 2, 0, 0).unwrap();
    bag.place(gun, 2, 3, 0).unwrap();
    f.store_bag(&bag).await;
    let charged = f.build().await;
    let context = charged.rouge.as_ref().unwrap();
    assert!(context.artefacts.iter().any(|item| item.uid == gun));
    assert_eq!(
        context
            .artefacts
            .iter()
            .find(|item| item.uid == generator)
            .unwrap()
            .electric_artefact_count,
        2
    );
    let fight = start_controlled(charged, f.actor, 1_000_000);
    let amount: i32 = fight
        .entity_info(f.actor)
        .unwrap()
        .buffs
        .iter()
        .filter(|buff| buff.buff_id == Some(90071))
        .map(|buff| buff.layer.unwrap_or_default())
        .sum();
    assert_eq!(amount, 2, "generator grants Dynamo at the real first round");
    bag.remove(generator).unwrap();
    f.store_bag(&bag).await;
    let uncharged = f.build().await;
    assert!(
        !uncharged
            .rouge
            .unwrap()
            .artefacts
            .iter()
            .any(|item| item.uid == gun)
    );
}

#[tokio::test]
async fn pendulum_exposes_free_moves_and_does_not_grant_moxie_for_moving() {
    let f = Fixture::new().await;
    sqlx::query("UPDATE user_rouge_start SET style = 4 WHERE user_id = ? AND season = 1")
        .bind(USER)
        .execute(&f.db)
        .await
        .unwrap();
    let mut fight = start_controlled(f.build().await, f.actor, 1_000_000);
    let mut control_built = f.build().await;
    let control_context = control_built.rouge.as_mut().unwrap();
    control_context.catalyst.as_mut().unwrap().style_id = 1;
    // Match Pendulum's +2 hand size without changing the move rule. This
    // keeps the real seeded hand and every composition identical.
    control_context.artefacts.push(battle::rouge::Artefact {
        uid: 9999,
        item_id: 8330306,
        ..Default::default()
    });
    let mut control = start_controlled(control_built, f.actor, 1_000_000);
    assert_eq!(fight.card_info_push().extra_move_act, Some(-1));
    assert_eq!(control.card_info_push().extra_move_act, Some(0));
    let hand = fight.card_info_push().card_group;
    assert_eq!(hand, control.card_info_push().card_group);
    let (left, right) = hand
        .iter()
        .enumerate()
        .find_map(|(left, card)| {
            hand.iter()
                .enumerate()
                .skip(left + 2)
                .find_map(|(right, other)| {
                    (card.uid == other.uid
                        && card.skill_id == other.skill_id
                        && !card.temp_card.unwrap_or_default()
                        && !other.temp_card.unwrap_or_default())
                    .then_some((left, right))
                })
        })
        .expect("seeded ordinary hand supplies a non-adjacent pair");
    let request = BeginRoundRequest {
        opers: vec![BeginRoundOper {
            oper_type: Some(1),
            param1: Some(right as i32 + 1),
            param2: Some(left as i32 + 2),
            ..Default::default()
        }],
        ..Default::default()
    };
    let first = battle::dungeon::begin_round(&mut fight, request.clone()).unwrap();
    battle::dungeon::begin_round(&mut control, request).unwrap();
    fn has_free_move(step: &sonettobuf::FightStep) -> bool {
        step.act_effect.iter().any(|effect| {
            (effect.effect_type == Some(77)
                && effect.effect_num == Some(-1)
                && effect.config_effect == Some(60005))
                || effect
                    .fight_step
                    .as_ref()
                    .is_some_and(|child| has_free_move(child))
        })
    }
    assert!(
        first.round.unwrap().fight_step.iter().any(has_free_move),
        "the next turn must refresh unlimited movement on the client"
    );
    assert_eq!(
        fight
            .entity_info(f.actor)
            .unwrap()
            .ex_point
            .unwrap_or_default()
            + 1,
        control
            .entity_info(f.actor)
            .unwrap()
            .ex_point
            .unwrap_or_default(),
        "identical compositions still grant Moxie; only the normal move adds one more"
    );
    let before_fight = fight
        .entity_info(f.actor)
        .unwrap()
        .ex_point
        .unwrap_or_default();
    let hand = fight.card_info_push().card_group;
    let (from, to) = (0..hand.len())
        .flat_map(|from| (0..hand.len()).map(move |to| (from, to)))
        .find(|(from, to)| {
            if from == to {
                return false;
            }
            let mut moved = hand.clone();
            let card = moved.remove(*from);
            moved.insert(*to, card);
            moved
                .windows(2)
                .all(|pair| pair[0].uid != pair[1].uid || pair[0].skill_id != pair[1].skill_id)
        })
        .expect("a second-round move that cannot merge cards");
    let next_move = BeginRoundRequest {
        opers: vec![BeginRoundOper {
            oper_type: Some(1),
            param1: Some(from as i32 + 1),
            param2: Some(to as i32 + 1),
            ..Default::default()
        }],
        ..Default::default()
    };
    let second = battle::dungeon::begin_round(&mut fight, next_move).unwrap();
    assert!(second.round.unwrap().fight_step.iter().any(has_free_move));
    assert_eq!(
        fight
            .entity_info(f.actor)
            .unwrap()
            .ex_point
            .unwrap_or_default(),
        before_fight,
        "later moves without a merge must not grant Moxie"
    );
}

#[tokio::test]
async fn actual_scarab_cast_settles_once_from_frozen_source_and_next_fight_applies_growth_once() {
    let f = Fixture::new().await;
    assert!(can_start(&f.db, USER, f.episode).await.unwrap());
    let first = f.build().await;
    let base_rate = incantation_rate(&first, f.actor);
    assert_eq!(
        base_rate, 0,
        "this fixture must isolate the Scarab growth lane"
    );
    let frozen = first.rouge.as_ref().unwrap();
    assert!(
        frozen
            .growth_sources
            .iter()
            .any(|source| source.uid == f.item && source.actor_uids == vec![f.actor])
    );
    assert_eq!(frozen.permanent_growth[&f.item]["growth_pct"], 0);

    // Moving the item after fight preparation must not revoke this fight's
    // source. It does prevent the following fight from inheriting its bonus.
    let mut bag: RunBag = serde_json::from_str(&f.run().await.bag).unwrap();
    bag.remove(f.item).unwrap();
    f.store_bag(&bag).await;
    let fight_id = f.fight_id().await;
    let mut active = ActiveBattle {
        fight_id: Some(fight_id),
        chapter_id: ROUGE_CHAPTER_ID,
        episode_id: f.episode,
        battle_id: f.battle,
        runtime: start_controlled(first, f.actor, 1),
        fight_group: Some(f.group.clone()),
        ..Default::default()
    };
    let cast_skill = cast_rank_two(&mut active.runtime);
    assert_eq!(active.runtime.outcome(), battle::BattleOutcome::Victory);
    assert_eq!(active.runtime.rouge_counters()[&f.item]["growth_pct"], 2);
    let settlement = settle_active(&f.db, USER, &active).await.unwrap();
    assert_eq!(settlement.result.is_win, Some(true));
    let settled = f.run().await;
    let state = flow::details(&settled).artifact_state;
    assert_eq!(state.permanent_rates[&f.item][&214], 20);
    assert_eq!(state.battle_growth[&fight_id][&f.item], 2);
    let stored_bag: RunBag = serde_json::from_str(&settled.bag).unwrap();
    assert!(!RunBag::is_placed(stored_bag.item(f.item).unwrap()));
    assert_eq!(
        sqlx::query_scalar::<_, i32>("SELECT active FROM fight_instances WHERE id = ?")
            .bind(fight_id)
            .fetch_one(&f.db)
            .await
            .unwrap(),
        0
    );

    // settle_active must roll back the entire duplicate, including automatic
    // coin/experience and badge/growth ledgers, when its instance is finished.
    assert!(settle_active(&f.db, USER, &active).await.is_err());
    let duplicate = f.run().await;
    assert_eq!(duplicate.details, settled.details);
    assert_eq!(duplicate.bag, settled.bag);
    assert_eq!(
        (duplicate.coin, duplicate.team_exp),
        (settled.coin, settled.team_exp)
    );

    let warehouse = f.build().await;
    assert_eq!(incantation_rate(&warehouse, f.actor), base_rate);
    assert!(warehouse.rouge.as_ref().unwrap().growth_sources.is_empty());
    assert!(
        warehouse
            .rouge
            .as_ref()
            .unwrap()
            .permanent_growth
            .is_empty()
    );

    bag.place(f.item, -1, -1, 0).unwrap();
    f.store_bag(&bag).await;
    let next = f.build().await;
    assert_eq!(incantation_rate(&next, f.actor), base_rate + 20);
    assert_eq!(
        next.rouge.as_ref().unwrap().permanent_growth[&f.item]["growth_pct"],
        2
    );

    // The two production-built fights differ only in placement/growth. Their
    // same-seed first real cast must gain two percent, not four percent from
    // adding the frozen baseline again inside the battle engine.
    let mut without = start_controlled(warehouse, f.actor, 1_000_000);
    let mut with = start_controlled(next, f.actor, 1_000_000);
    assert_eq!(cast_rank_two(&mut without), cast_skill);
    assert_eq!(cast_rank_two(&mut with), cast_skill);
    let damage_without = without.rouge_summary().unwrap().damage_dealt;
    let damage_with = with.rouge_summary().unwrap().damage_dealt;
    assert!(
        damage_without > 10_000,
        "avoid rounding hiding a double application"
    );
    assert!(
        (damage_with * 100 - damage_without * 102).abs() <= 200,
        "next-fight growth must be applied exactly once: {damage_without} -> {damage_with}"
    );
    assert!(without.rouge_counters().is_empty());
    assert_eq!(
        with.rouge_counters()[&f.item]["growth_pct"],
        2,
        "new fight reports only new growth, not its old two-point baseline"
    );
}

#[tokio::test]
async fn coin_growth_replays_checkpoint_and_victory_settles_once() {
    async fn configure(f: &Fixture) -> (i64, i64) {
        sqlx::query("UPDATE user_rouge_start SET style = 7 WHERE user_id = ? AND season = 1")
            .bind(USER)
            .execute(&f.db)
            .await
            .unwrap();
        sqlx::query("UPDATE user_rouge_run SET coin = 300 WHERE user_id = ? AND season = 1")
            .bind(USER)
            .execute(&f.db)
            .await
            .unwrap();
        let mut bag: RunBag = serde_json::from_str(&f.run().await.bag).unwrap();
        let sword = bag.add(8310608).unwrap().uid;
        bag.place(sword, -1, -1, 0).unwrap();
        let stomach = bag.add(8320617).unwrap().uid;
        bag.place(stomach, -1, -1, 0).unwrap();
        f.store_bag(&bag).await;
        (sword, stomach)
    }
    let request = |f: &Fixture| sonettobuf::StartDungeonRequest {
        chapter_id: Some(ROUGE_CHAPTER_ID),
        episode_id: Some(f.episode),
        fight_group: Some(f.group.clone()),
        ..Default::default()
    };
    let cast = sonettobuf::UseClothSkillRequest {
        skill_id: Some(800060002),
        r#type: Some(2),
        from_id: Some(0),
        ..Default::default()
    };
    let f = Fixture::new().await;
    let (sword, stomach) = configure(&f).await;
    let mut active = ActiveBattle::prepare(&f.db, USER, f.episode, f.battle, request(&f))
        .await
        .unwrap();
    active
        .activate(&f.db, USER, &Default::default())
        .await
        .unwrap();
    active.use_cloth_skill(cast).unwrap();
    assert_eq!(active.runtime.rouge_resources().unwrap().spent_coin, 200);
    assert_eq!(active.runtime.rouge_counters()[&sword]["growth_pct"], 20);
    assert_eq!(active.runtime.rouge_counters()[&stomach]["growth_pct"], 20);
    assert_eq!(
        f.run().await.coin,
        300,
        "battle growth is not committed before victory"
    );
    battle_db::update_fight_checkpoint(
        &f.db,
        USER,
        active.fight_id.unwrap(),
        &active.checkpoint_json().unwrap(),
    )
    .await
    .unwrap();
    let record = battle_db::load_active_fight(&f.db, USER)
        .await
        .unwrap()
        .unwrap();
    let restored = ActiveBattle::restore(&f.db, USER, record).await.unwrap();
    assert_eq!(
        restored.runtime.rouge_resources(),
        active.runtime.rouge_resources()
    );
    assert_eq!(
        restored.runtime.rouge_counters(),
        active.runtime.rouge_counters()
    );
    let live = active.runtime.reconnect_state().0.attacker.unwrap().entitys;
    let replayed = restored
        .runtime
        .reconnect_state()
        .0
        .attacker
        .unwrap()
        .entitys;
    assert_eq!(
        replayed, live,
        "replay must reproduce current/max HP exactly once"
    );

    let f = Fixture::new().await;
    let (sword, stomach) = configure(&f).await;
    let built = f.build().await;
    let fight_id = f.fight_id().await;
    let mut active = ActiveBattle {
        fight_id: Some(fight_id),
        chapter_id: ROUGE_CHAPTER_ID,
        episode_id: f.episode,
        battle_id: f.battle,
        runtime: start_controlled(built, f.actor, 1),
        fight_group: Some(f.group.clone()),
        ..Default::default()
    };
    active.use_cloth_skill(cast).unwrap();
    cast_rank_two(&mut active.runtime);
    assert_eq!(active.runtime.outcome(), battle::BattleOutcome::Victory);
    settle_active(&f.db, USER, &active).await.unwrap();
    let settled = f.run().await;
    let state = flow::details(&settled).artifact_state;
    assert_eq!(state.permanent_rates[&sword][&205], 200);
    assert_eq!(state.permanent_rates[&stomach][&101], 200);
    assert_eq!(state.battle_growth[&fight_id][&sword], 20);
    assert_eq!(state.battle_growth[&fight_id][&stomach], 20);
    assert!(settle_active(&f.db, USER, &active).await.is_err());
    assert_eq!(f.run().await.details, settled.details);
}

/// Keep the production-built Lance context and hero skill, while isolating
/// the actual ultimate/kill from unrelated enemy waves and scripted AI.
fn lance_controlled(mut built: BuiltFight, actor: i64, enemy_hp: i32) -> BuiltFight {
    built.fight.battle_id = Some(0);
    let attacker = built.fight.attacker.as_mut().unwrap();
    assert_eq!(attacker.entitys.len(), 1);
    let hero = &mut attacker.entitys[0];
    assert_eq!(hero.uid, Some(actor));
    assert!(hero.ex_skill.unwrap_or_default() > 0);
    hero.ex_point = Some(5);
    hero.ex_point_max = Some(5);
    hero.attr.as_mut().unwrap().attack = Some(10_000);
    hero.passive_skill.clear();
    hero.buffs.clear();
    built.fight.defender = Some(FightTeam {
        entitys: vec![FightEntityInfo {
            uid: Some(-1),
            team_type: Some(2),
            level: Some(1),
            current_hp: Some(enemy_hp),
            attr: Some(HeroAttribute {
                hp: Some(enemy_hp),
                attack: Some(1),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    });
    built
}

fn lance_ultimate_request(battle: &battle::Battle, actor: i64) -> BeginRoundRequest {
    let ultimate = battle.entity_info(actor).unwrap().ex_skill.unwrap();
    let hand = battle.card_info_push().card_group;
    let index = hand
        .iter()
        .position(|card| card.uid == Some(actor) && card.skill_id == Some(ultimate))
        .expect("the actual equipped ultimate must be available at five moxie");
    BeginRoundRequest {
        opers: vec![BeginRoundOper {
            oper_type: Some(2),
            param1: Some(index as i32 + 1),
            to_id: Some(-1),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn lance_ritual_stacks(battle: &battle::Battle, actor: i64) -> i32 {
    battle
        .entity_info(actor)
        .unwrap()
        .buffs
        .iter()
        .filter(|buff| buff.buff_id == Some(90091))
        .map(|buff| buff.layer.unwrap_or_default())
        .sum()
}

#[tokio::test]
async fn lance_real_ultimate_growth_replays_settles_once_and_follows_placement() {
    const LANCE: i32 = 8210209;
    const STACKS: &str = "ritual_stacks";

    let f = Fixture::new().await;
    let mut bag: RunBag = serde_json::from_str(&f.run().await.bag).unwrap();
    bag.remove(f.item).unwrap();
    let lance = bag.add(LANCE).unwrap().uid;
    bag.place(lance, -1, -1, 0).unwrap();
    f.store_bag(&bag).await;

    let built = f.build().await;
    let frozen = built.rouge.as_ref().unwrap();
    assert!(
        frozen
            .growth_sources
            .iter()
            .any(|source| source.uid == lance)
    );
    assert_eq!(frozen.permanent_growth[&lance][STACKS], 0);

    // This independent production build is retained to compare the next
    // fight's actual Lance effect against the same pre-growth layout.
    let before = f.build().await;
    let controlled = lance_controlled(built, f.actor, 1);
    let snapshot = serde_json::from_value(serde_json::json!({
        "fight": &controlled.fight,
        "ex_attributes": &controlled.ex_attributes,
        "sp_attributes": &controlled.sp_attributes,
        "context": &controlled.rouge,
    }))
    .unwrap();
    let fight_id = f.fight_id().await;
    let request = sonettobuf::StartDungeonRequest {
        chapter_id: Some(ROUGE_CHAPTER_ID),
        episode_id: Some(f.episode),
        fight_group: Some(f.group.clone()),
        ..Default::default()
    };
    let mut active = ActiveBattle {
        fight_id: Some(fight_id),
        chapter_id: ROUGE_CHAPTER_ID,
        episode_id: f.episode,
        battle_id: f.battle,
        seed: 42,
        start_request: Some(request),
        rouge_snapshot: Some(snapshot),
        runtime: battle::Battle::start(
            battle::catalog::BattleCatalog::new(config::configs::get()),
            controlled,
            42,
        )
        .unwrap(),
        fight_group: Some(f.group.clone()),
        ..Default::default()
    };

    // The battle's prepared source stays frozen even if the item is moved to
    // the warehouse before the real card is played and a checkpoint is saved.
    bag.remove(lance).unwrap();
    f.store_bag(&bag).await;
    let ultimate = lance_ultimate_request(&active.runtime, f.actor);
    active.begin_round(ultimate).unwrap();
    assert_eq!(active.runtime.outcome(), battle::BattleOutcome::Victory);
    let summary = active.runtime.rouge_summary().unwrap();
    assert_eq!((summary.ultimate_casts, summary.enemy_kills), (1, 1));
    assert_eq!(active.runtime.rouge_counters()[&lance][STACKS], 1);

    battle_db::update_fight_checkpoint(&f.db, USER, fight_id, &active.checkpoint_json().unwrap())
        .await
        .unwrap();
    let record = battle_db::load_active_fight(&f.db, USER)
        .await
        .unwrap()
        .unwrap();
    let restored = ActiveBattle::restore(&f.db, USER, record).await.unwrap();
    assert_eq!(restored.runtime.outcome(), battle::BattleOutcome::Victory);
    assert_eq!(
        restored.runtime.rouge_counters(),
        active.runtime.rouge_counters()
    );
    assert_eq!(
        restored.runtime.rouge_summary(),
        active.runtime.rouge_summary()
    );
    assert_eq!(
        restored.runtime.reconnect_state(),
        active.runtime.reconnect_state()
    );

    let settlement = settle_active(&f.db, USER, &restored).await.unwrap();
    assert_eq!(settlement.result.is_win, Some(true));
    let settled = f.run().await;
    let state = flow::details(&settled).artifact_state;
    assert_eq!(state.permanent_ritual_stacks[&lance], 1);
    assert_eq!(state.battle_growth[&fight_id][&lance], 1);
    assert!(settle_active(&f.db, USER, &restored).await.is_err());
    let duplicate = f.run().await;
    assert_eq!(duplicate.details, settled.details);
    assert_eq!(duplicate.bag, settled.bag);
    assert_eq!(
        (duplicate.coin, duplicate.team_exp),
        (settled.coin, settled.team_exp)
    );

    let warehouse = f.build().await;
    let warehouse_context = warehouse.rouge.as_ref().unwrap();
    assert!(
        !warehouse_context
            .growth_sources
            .iter()
            .any(|source| source.uid == lance)
    );
    assert!(!warehouse_context.permanent_growth.contains_key(&lance));

    bag.place(lance, -1, -1, 0).unwrap();
    f.store_bag(&bag).await;
    let placed = f.build().await;
    let placed_context = placed.rouge.as_ref().unwrap();
    assert!(
        placed_context
            .growth_sources
            .iter()
            .any(|source| source.uid == lance)
    );
    assert_eq!(placed_context.permanent_growth[&lance][STACKS], 1);

    // Force only the random activation to succeed in the two controlled
    // fights; growth itself came from the actual lethal ultimate above.
    let run_nonlethal = |mut built: BuiltFight| {
        let item = built
            .rouge
            .as_mut()
            .unwrap()
            .artefacts
            .iter_mut()
            .find(|item| item.uid == lance)
            .unwrap();
        item.count4 = 50;
        let mut battle = battle::Battle::start(
            battle::catalog::BattleCatalog::new(config::configs::get()),
            lance_controlled(built, f.actor, 1_000_000),
            42,
        )
        .unwrap();
        let request = lance_ultimate_request(&battle, f.actor);
        battle::dungeon::begin_round(&mut battle, request).unwrap();
        assert_eq!(battle.rouge_summary().unwrap().ultimate_casts, 1);
        assert_eq!(battle.outcome(), battle::BattleOutcome::Unfinished);
        assert!(!battle.rouge_counters().contains_key(&lance));
        lance_ritual_stacks(&battle, f.actor)
    };
    let old_stacks = run_nonlethal(before);
    let new_stacks = run_nonlethal(placed);
    assert_eq!(old_stacks, 2);
    assert_eq!(new_stacks, 3, "the earned stack applies exactly once");
}
