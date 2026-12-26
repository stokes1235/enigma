use super::*;
use flate2::read::GzDecoder;

#[tokio::test]
async fn focus_stage_two_grants_glow_only_to_eligible_teams_and_survives_reconnect() {
    config::init(&format!(
        "{}/../data/excel2json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id,username,created_at,updated_at) VALUES (79,'focus-start',0,0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    database::db::starter_data::load_all_starter_data(&pool, 79)
        .await
        .unwrap();
    let heroes = database::models::game::heros::UserHeroModel::new(79, pool.clone());
    let mut hero_list = Vec::new();
    for id in [3111, 3116, 3157, 3121] {
        hero_list.push(heroes.create_hero(id).await.unwrap());
    }
    let glow_hero = heroes.create_hero(3139).await.unwrap();
    sqlx::query(
        "UPDATE heroes SET level=180, rank=4, ex_skill_level=5,
         destiny_rank=CASE WHEN hero_id IN (3111,3116,3121) THEN 4 ELSE 0 END,
         destiny_stone=CASE WHEN hero_id IN (3111,3116,3121) THEN hero_id*100+1 ELSE 0 END
         WHERE user_id=79 AND hero_id IN (3111,3116,3157,3121,3139)",
    )
    .execute(&pool)
    .await
    .unwrap();
    let activity = crate::logic::activity::ActivityManager::new(79);
    for (skill, with_glow) in [(1011, false), (1201, false), (1012, true), (1012, false)] {
        let mut group = sonettobuf::FightGroup {
            cloth_id: Some(6),
            hero_list: hero_list.clone(),
            ..Default::default()
        };
        if with_glow {
            group.hero_list[3] = glow_hero;
        }
        activity
            .modify_act229_skill(&pool, 14010, 2, vec![skill])
            .await
            .unwrap();
        let selected = activity
            .act229_selected_skill(&pool, 14010, 2)
            .await
            .unwrap();
        let built = crate::logic::battle_setup::dungeon::build_fight(
            &pool,
            79,
            2290119,
            116400002,
            &group,
            ::battle::dungeon::FightOptions::default(),
            None,
        )
        .await
        .unwrap();
        let mut active = ActiveBattle::prepare_from_built(
            StartDungeonRequest {
                episode_id: Some(2290119),
                chapter_id: Some(22901),
                fight_group: Some(group),
                ..Default::default()
            },
            built,
            None,
            Some(Act229BattleContext {
                activity_id: 14010,
                stage_id: 2,
                skill_id: selected,
            }),
            Some(42),
        )
        .unwrap_or_else(|err| panic!("amplification {skill}: {err:?}"));
        assert_eq!(
            active
                .start_reply()
                .fight
                .unwrap()
                .attacker
                .unwrap()
                .entitys
                .len(),
            4
        );
        let team = active.reconnect_reply().fight.unwrap().attacker.unwrap();
        assert_eq!(
            team.heat_scale.and_then(|scale| scale.value),
            with_glow.then_some(300)
        );
        let cards = active.card_info_push().card_group;
        let mut hiss = cards
            .iter()
            .enumerate()
            .filter(|(_, card)| matches!(card.skill_id, Some(31160204..=31160206)));
        let (index, card) = hiss.next().expect("Hiss at opening");
        assert_eq!(
            (card.skill_id, card.temp_card),
            (Some(31160205), Some(false))
        );
        assert!(hiss.next().is_none());
        if skill == 1012 && !with_glow {
            active
                .activate(&pool, 79, &Default::default())
                .await
                .unwrap();
            let record = battle::load_active_fight(&pool, 79).await.unwrap().unwrap();
            let mut restored = ActiveBattle::restore(&pool, 79, record).await.unwrap();
            assert_eq!(restored.reconnect_reply(), active.reconnect_reply());
            assert_eq!(restored.card_info_push().card_group, cards);
            let (_, reply) = restored
                .clone()
                .advance_round_candidate(BeginRoundRequest {
                    opers: vec![sonettobuf::BeginRoundOper {
                        oper_type: Some(2),
                        param1: Some(index as i32 + 1),
                        to_id: Some(-1),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .unwrap();
            let round = reply.round.unwrap();
            assert!(
                round
                    .fight_step
                    .iter()
                    .any(|step| step.act_id == Some(31160205))
            );
            fn grants_direction(step: &sonettobuf::FightStep) -> bool {
                step.act_effect.iter().any(|effect| {
                    effect
                        .buff
                        .as_ref()
                        .is_some_and(|b| b.buff_id == Some(31110203) && b.layer == Some(1))
                        || effect
                            .fight_step
                            .as_ref()
                            .is_some_and(|nested| grants_direction(nested))
                })
            }
            assert!(round.fight_step.iter().any(grants_direction));
            restored.begin_round(BeginRoundRequest::default()).unwrap();
            assert_eq!(restored.current_round(), 2);
            assert!(
                restored
                    .reconnect_reply()
                    .fight
                    .unwrap()
                    .attacker
                    .unwrap()
                    .heat_scale
                    .is_none()
            );
        }
    }
}

#[tokio::test]
async fn focus_selected_amplification_survives_reconnect_and_later_loadout_changes() {
    let _ = config::init(&format!(
        "{}/../data/excel2json",
        env!("CARGO_MANIFEST_DIR")
    ));
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id,username,created_at,updated_at) VALUES (79,'focus-reconnect',0,0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    database::db::starter_data::load_all_starter_data(&pool, 79)
        .await
        .unwrap();
    let activity = crate::logic::activity::ActivityManager::new(79);
    activity
        .modify_act229_skill(&pool, 14010, 1, vec![1010])
        .await
        .unwrap();
    let selected = activity
        .act229_selected_skill(&pool, 14010, 1)
        .await
        .unwrap();
    let heroes = database::models::game::heros::UserHeroModel::new(79, pool.clone());
    let mut hero_list = Vec::new();
    for hero in [3155, 3066, 3146, 3094] {
        hero_list.push(heroes.create_hero(hero).await.unwrap());
    }
    // Owned-hero levels are cumulative: 180 is insight III level 60.
    sqlx::query("UPDATE heroes SET level=180, rank=4 WHERE user_id=79")
        .execute(&pool)
        .await
        .unwrap();
    let group = sonettobuf::FightGroup {
        cloth_id: Some(6),
        hero_list,
        ..Default::default()
    };
    let built = crate::logic::battle_setup::dungeon::build_fight(
        &pool,
        79,
        2290118,
        116400001,
        &group,
        ::battle::dungeon::FightOptions::default(),
        None,
    )
    .await
    .unwrap();
    let mut active = ActiveBattle::prepare_act229(
        StartDungeonRequest {
            episode_id: Some(2290118),
            chapter_id: Some(22901),
            fight_group: Some(group),
            ..Default::default()
        },
        built,
        Act229BattleContext {
            activity_id: 14010,
            stage_id: 1,
            skill_id: selected,
        },
    )
    .unwrap();
    active
        .activate(&pool, 79, &Default::default())
        .await
        .unwrap();
    let initial = active
        .reconnect_reply()
        .fight
        .unwrap()
        .attacker
        .unwrap()
        .qte_info
        .unwrap()
        .r#type
        .len();
    let checkpoint: BattleCheckpoint =
        serde_json::from_str(&active.checkpoint_json().unwrap()).unwrap();
    assert_eq!(checkpoint.act229_context.unwrap().skill_id, 1010);
    // A menu change cannot rewrite the loadout frozen into the live fight.
    activity
        .modify_act229_skill(&pool, 14010, 1, vec![1009])
        .await
        .unwrap();
    let record = battle::load_active_fight(&pool, 79).await.unwrap().unwrap();
    let mut restored = ActiveBattle::restore(&pool, 79, record).await.unwrap();
    assert_eq!(restored.reconnect_reply(), active.reconnect_reply());
    active.begin_round(BeginRoundRequest::default()).unwrap();
    restored.begin_round(BeginRoundRequest::default()).unwrap();
    assert_eq!(restored.reconnect_reply(), active.reconnect_reply());
    assert_eq!(restored.current_round(), 2);
    assert!(!restored.runtime.is_finished());
    assert_eq!(
        restored
            .reconnect_reply()
            .fight
            .unwrap()
            .attacker
            .unwrap()
            .qte_info
            .unwrap()
            .r#type
            .len(),
        initial + 2
    );
}

fn runtime(fight: sonettobuf::Fight) -> ::battle::Battle {
    ::battle::tooling::unstarted_battle(
        ::battle::catalog::BattleCatalog::new(config::configs::get()),
        fight,
    )
    .unwrap()
}

#[test]
fn combat_chain_focus_owned_heroes_do_not_send_the_assist_skin_sentinel() {
    let _ = config::init(&format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR")));
    let active = ActiveBattle {
        runtime: runtime(sonettobuf::Fight {
            attacker: Some(sonettobuf::FightTeam {
                entitys: vec![sonettobuf::FightEntityInfo {
                    uid: Some(10), model_id: Some(3048), skin: Some(304805),
                    user_id: Some(79), current_hp: Some(100),
                    ..Default::default()
                }], ..Default::default()
            }), ..Default::default()
        }),
        fight_group: Some(sonettobuf::FightGroup {
            hero_list: vec![10], ..Default::default()
        }), ..Default::default()
    };
    let owned = active.act229_heroes();
    assert_eq!(owned[0].hero_id, Some(3048));
    assert_eq!(owned[0].skin_id.unwrap_or_default(), 0,
        "the native AbyssStageMo interprets every nonzero skinId as an assist");
    let borrowed = ActiveBattle {
        fight_group: Some(sonettobuf::FightGroup {
            hero_list: vec![10], assist_hero_uid: Some(10), ..Default::default()
        }), ..active
    };
    assert_eq!(borrowed.act229_heroes()[0].skin_id, Some(304805));
}

#[test]
fn team_level_is_absent_when_no_entity_has_a_level() {
    let empty = sonettobuf::FightTeam::default();
    assert_eq!(average_team_level(&empty), None);

    let team = sonettobuf::FightTeam {
        entitys: vec![
            sonettobuf::FightEntityInfo {
                level: Some(10),
                ..Default::default()
            },
            sonettobuf::FightEntityInfo::default(),
            sonettobuf::FightEntityInfo {
                level: Some(20),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert_eq!(average_team_level(&team), Some(15));
}

#[test]
fn replay_record_keeps_cloth_and_card_operations_in_the_same_round() {
    let mut active = ActiveBattle::default();
    active.pending_cloth_skill_opers.push(UseClothSkillRequest {
        skill_id: Some(12),
        ..Default::default()
    });

    active.record_round(BeginRoundRequest {
        opers: vec![sonettobuf::BeginRoundOper::default()],
        ..Default::default()
    });

    let records = active.oper_records();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].cloth_skill_opers[0].skill_id, Some(12));
    assert_eq!(records[0].opers.len(), 1);
    assert!(active.pending_cloth_skill_opers.is_empty());
    assert!(active.rounds[0].tune_after_rituals);
}

#[test]
fn replay_mode_is_projected_from_the_active_battle() {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);
    let active = ActiveBattle {
        is_replay: Some(true),
        runtime: runtime(sonettobuf::Fight {
            is_record: Some(false),
            ..Default::default()
        }),
        ..Default::default()
    };

    assert_eq!(active.start_reply().fight.unwrap().is_record, Some(true));
    assert_eq!(
        active.reconnect_reply().fight.unwrap().is_record,
        Some(true)
    );
}

#[tokio::test]
async fn replay_uses_the_saved_battle_seed() {
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    sqlx::query("CREATE TABLE dungeon_records (user_id INTEGER, episode_id INTEGER, seed TEXT)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO dungeon_records VALUES (7, 60107, ?)")
        .bind(u64::MAX.to_string())
        .execute(&pool)
        .await
        .unwrap();

    assert_eq!(
        initial_battle_seed(&pool, 7, 60107, true).await.unwrap(),
        u64::MAX
    );
}

#[test]
fn begin_round_steps_use_the_clients_compressed_framing() {
    let reply = compress_round_steps(BeginRoundReply {
        round: Some(sonettobuf::FightRound {
            fight_step: vec![Default::default(), Default::default()],
            ..Default::default()
        }),
    })
    .unwrap();
    let round = reply.round.unwrap();

    assert_eq!(round.total_step, Some(2));
    assert!(round.fight_step.is_empty());

    let compressed = round.fight_step_bytes.unwrap();
    let mut decoder = GzDecoder::new(compressed.as_slice());
    let mut framed = Vec::new();
    decoder.read_to_end(&mut framed).unwrap();
    assert_eq!(framed, [0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn old_checkpoints_default_to_legacy_tuning() {
    let checkpoint: BattleCheckpoint = serde_json::from_value(serde_json::json!({
        "chapter_id": 1,
        "start_request": {},
        "seed": 1,
        "tower_context": null,
        "act229_context": null,
        "rounds": [
            {"request": {}, "cloth_skill_opers": []},
            {"request": {}, "cloth_skill_opers": [], "tune_after_rituals": true}
        ]
    }))
    .unwrap();
    assert!(checkpoint.legacy_tuning);
    assert!(checkpoint.pending_merge_generated_cards.is_empty());
    assert!(
        checkpoint
            .rounds
            .iter()
            .all(|round| round.merge_generated_cards.is_empty())
    );
    assert!(!checkpoint.rounds[0].tune_after_rituals);
    assert!(checkpoint.rounds[1].tune_after_rituals);
}

#[test]
fn active_fight_reconnects_from_its_committed_checkpoint() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
                    let _ = config::init(&data_dir);
                    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
                    database::run_migrations(&pool).await.unwrap();
                    sqlx::query(
                        "INSERT INTO users (id, username, created_at, updated_at)
                         VALUES (9, 'reconnect', 0, 0)",
                    )
                    .execute(&pool)
                    .await
                    .unwrap();
                    database::db::starter_data::load_all_starter_data(&pool, 9)
                        .await
                        .unwrap();

                    let mut active = ActiveBattle::prepare(
                        &pool,
                        9,
                        10002,
                        1002,
                        StartDungeonRequest {
                            chapter_id: Some(301),
                            episode_id: Some(10002),
                            fight_group: Some(sonettobuf::FightGroup {
                                cloth_id: Some(6),
                                ..Default::default()
                            }),
                            multiplication: Some(1),
                            ..Default::default()
                        },
                    )
                    .await
                    .unwrap();
                    let weekwalk_context = logic::weekwalk::WeekwalkBattleContext {
                        map_id: 10,
                        element_id: 20,
                        battle_id: 1002,
                    };
                    active.weekwalk_context = Some(weekwalk_context);
                    active
                        .activate(&pool, 9, &RewardSet::default())
                        .await
                        .unwrap();
                    assert_eq!(
                        serde_json::from_str::<serde_json::Value>(
                            &active.checkpoint_json().unwrap()
                        )
                        .unwrap()["legacy_tuning"],
                        false
                    );
                    let fight_id = active.fight_id.unwrap();
                    let mut state = BattleState::default();
                    state.restore_active(active);

                    let before = format!("{:?}", state.active_snapshot());
                    let checkpoint_before = battle::load_active_fight(&pool, 9)
                        .await
                        .unwrap()
                        .unwrap()
                        .checkpoint;
                    let mut rejected = state.active_snapshot().unwrap();
                    rejected.multiplication = Some(2);
                    rejected.fight_id = Some(fight_id + 1);
                    assert!(state.commit_active(&pool, 9, rejected).await.is_err());
                    assert_eq!(format!("{:?}", state.active_snapshot()), before);
                    assert_eq!(
                        battle::load_active_fight(&pool, 9)
                            .await
                            .unwrap()
                            .unwrap()
                            .checkpoint,
                        checkpoint_before
                    );

                    let mut candidate = state.active_snapshot().unwrap();
                    candidate
                        .use_cloth_skill(UseClothSkillRequest {
                            skill_id: Some(30010502),
                            from_id: Some(0),
                            r#type: Some(0),
                            ..Default::default()
                        })
                        .unwrap();
                    state.commit_active(&pool, 9, candidate).await.unwrap();

                    let mut candidate = state.active_snapshot().unwrap();
                    candidate.begin_round(BeginRoundRequest::default()).unwrap();
                    state.commit_active(&pool, 9, candidate).await.unwrap();

                    let mut candidate = state.active_snapshot().unwrap();
                    candidate.begin_round(BeginRoundRequest::default()).unwrap();
                    state.commit_active(&pool, 9, candidate).await.unwrap();

                    let active = state.active_snapshot().unwrap();
                    let expected = active.reconnect_reply();
                    let last = active.runtime.reconnect_state().1.unwrap();
                    let metadata = expected.last_round.as_ref().unwrap();
                    assert!(!last.fight_step.is_empty() || !last.next_round_begin_step.is_empty());
                    assert!(metadata.fight_step.is_empty());
                    assert!(metadata.next_round_begin_step.is_empty());
                    assert!(metadata.fight_step_bytes.is_none());
                    assert_eq!(metadata.total_step, Some(0));
                    assert_eq!(metadata.cur_round, last.cur_round);
                    assert_eq!(metadata.ai_use_cards, last.ai_use_cards);
                    assert_eq!(active.runtime.reconnect_state().1, Some(last));
                    assert_eq!(
                        state.reconnect_cards().unwrap().card_group,
                        active.card_info_push().card_group
                    );
                    let expected_start = active.start_reply();
                    let expected_cards = active.card_info_push();
                    let expected_records = active.oper_records();
                    assert!(matches!(
                        BattleState::default().ensure_can_start(&pool, 9).await,
                        Err(AppError::InvalidRequest)
                    ));
                    assert!(
                        battle::create_fight_instance(
                            &pool,
                            battle::NewFightInstance {
                                user_id: 9,
                                episode_id: 10002,
                                battle_id: 1002,
                                multiplication: 1,
                                entry_cost: "{}",
                                checkpoint: "{}",
                                created_at: 0,
                            },
                        )
                        .await
                        .is_err()
                    );

                    let record = battle::load_active_fight(&pool, 9).await.unwrap().unwrap();
                    let restored = ActiveBattle::restore(&pool, 9, record).await.unwrap();

                    assert_eq!(restored.reconnect_reply(), expected);
                    assert_eq!(restored.start_reply(), expected_start);
                    assert_eq!(restored.card_info_push(), expected_cards);
                    assert_eq!(restored.oper_records(), expected_records);
                    assert_eq!(restored.weekwalk_context, Some(weekwalk_context));
                    battle::finish_fight_instance(&pool, 9, fight_id)
                        .await
                        .unwrap();
                    assert!(battle::load_active_fight(&pool, 9).await.unwrap().is_none());
                    BattleState::default()
                        .ensure_can_start(&pool, 9)
                        .await
                        .unwrap();
                });
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn rouge_checkpoint_freezes_attributes_and_context_when_the_bag_changes() {
    std::thread::Builder::new().stack_size(32*1024*1024).spawn(|| {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let data=format!("{}/../data/excel2json",env!("CARGO_MANIFEST_DIR"));config::init(&data).unwrap();
            let pool=SqlitePool::connect("sqlite::memory:").await.unwrap();database::run_migrations(&pool).await.unwrap();
            sqlx::query("INSERT INTO users (id,username,created_at,updated_at) VALUES (9,'rouge-reconnect',0,0)").execute(&pool).await.unwrap();
            database::db::starter_data::load_all_starter_data(&pool,9).await.unwrap();
            // Starter progression does not grant an owned hero roster.
            sqlx::query("INSERT INTO heroes (uid,user_id,hero_id,create_time,level,exp,rank,breakthrough,skin,faith,active_skill_level,ex_skill_level) VALUES (9003003,9,3003,0,1,0,1,0,0,0,1,0),(9003051,9,3051,0,1,0,1,0,0,0,1,0)").execute(&pool).await.unwrap();
            let hero=3003;
            let uid:i64=sqlx::query_scalar("SELECT uid FROM heroes WHERE user_id=9 AND hero_id=?").bind(hero).fetch_one(&pool).await.unwrap();
            let manager=crate::logic::rouge::RougeManager::new(9);
            manager.select_difficulty(&pool,1,1,&[],false).await.unwrap();manager.select_style(&pool,1,1).await.unwrap();
            manager.select_heroes(&pool,1,&[hero,3051],0).await.unwrap();
            manager.group_change(&pool,1,&[sonettobuf::RougeBattleHero {
                index:Some(1),hero_id:Some(hero),support_hero_id:Some(3051),support_hero_skill:Some(1),..Default::default()
            }]).await.unwrap();
            let before=database::db::game::rouge::get_run(&pool,9,1).await.unwrap().unwrap();
            let mut after=before.clone();let mut bag=crate::logic::rouge::bag::RunBag::from_layout("8#8","").unwrap();
            let heart=bag.add(8330020).unwrap();bag.place(heart.uid,0,0,0).unwrap();
            after.bag=serde_json::to_string(&bag).unwrap();crate::logic::rouge::flow::save_action(&pool,&before,&mut after).await.unwrap();
            let episode=config::configs::get().rouge_fight_episode(101104).unwrap();
            let battle=config::configs::get().episode.get(episode).unwrap().battle_id;
            let psychube = database::db::game::equipment::add_equipment(&pool, 9, 1501, 1)
                .await.unwrap()[0];
            let mut active=ActiveBattle::prepare(&pool,9,episode,battle,StartDungeonRequest {
                chapter_id:Some(crate::rouge::fight::ROUGE_CHAPTER_ID),episode_id:Some(episode),
                fight_group:Some(sonettobuf::FightGroup {hero_list:vec![uid],
                    equips:vec![sonettobuf::FightEquip { hero_uid:Some(uid), equip_uid:vec![psychube], ..Default::default() }],
                    ..Default::default()}),..Default::default()
            }).await.unwrap();
            assert!(active.rouge_snapshot.as_ref().unwrap().context.as_ref().unwrap().extra_attributes.contains(&(uid,217,1000)));
            let supports=&active.rouge_snapshot.as_ref().unwrap().context.as_ref().unwrap().support_skills;
            assert_eq!(supports.len(),1);assert_eq!(supports[0].owner_uid,uid);assert_eq!(supports[0].hero_id,3051);
            assert_eq!(supports[0].skill_ids,::battle::hero::active_skills(config::configs::get(),3051,1,0).0);
            let initial_fight=&active.rouge_snapshot.as_ref().unwrap().fight;
            let ex=initial_fight.attacker.as_ref().unwrap().ex_team_str.as_deref().unwrap();
            let projected:serde_json::Value=serde_json::from_str(ex.split('#').nth(3).unwrap()).unwrap();
            assert_eq!(projected[uid.to_string()]["skill1"],serde_json::json!(supports[0].skill_ids));
            active.activate(&pool,9,&RewardSet::default()).await.unwrap();
            let expected=active.reconnect_reply();let start=active.start_reply();let cards=active.card_info_push();
            let before=database::db::game::rouge::get_run(&pool,9,1).await.unwrap().unwrap();let mut after=before.clone();
            bag.remove(heart.uid).unwrap();let basket=bag.add(8320049).unwrap();bag.place(basket.uid,0,0,0).unwrap();
            after.bag=serde_json::to_string(&bag).unwrap();after.coin=10000;
            crate::logic::rouge::flow::save_action(&pool,&before,&mut after).await.unwrap();
            manager.group_change(&pool,1,&[sonettobuf::RougeBattleHero {
                index:Some(1),hero_id:Some(hero),support_hero_id:Some(3051),support_hero_skill:Some(2),..Default::default()
            }]).await.unwrap();
            sqlx::query("DELETE FROM equipment WHERE user_id = 9 AND uid = ?")
                .bind(psychube).execute(&pool).await.unwrap();
            let record=battle::load_active_fight(&pool,9).await.unwrap().unwrap();
            let restored=ActiveBattle::restore(&pool,9,record).await.unwrap();
            assert_eq!(restored.reconnect_reply(),expected);assert_eq!(restored.start_reply(),start);assert_eq!(restored.card_info_push(),cards);
            assert_eq!(restored.rouge_snapshot.as_ref().unwrap().context,active.rouge_snapshot.as_ref().unwrap().context);

            // Old saves could delete the run while leaving its fight active.
            let mut session = BattleState::default();
            session.start_active(restored);
            database::db::game::rouge::delete_run(&pool, 9, 1).await.unwrap();
            assert!(matches!(
                crate::dungeon::restore_active_fight(&pool, 9).await.unwrap(),
                crate::dungeon::ActiveFightRestore::Missing
            ));
            session.discard_retired_rouge(&pool, 9).await.unwrap();
            session.ensure_can_start(&pool, 9).await.unwrap();
        });
    }).unwrap().join().unwrap();
}

#[tokio::test]
async fn malformed_checkpoint_is_the_only_discardable_restore_error() {
    let legacy: BattleCheckpoint = serde_json::from_str(
        r#"{
            "chapter_id": 301,
            "start_request": {},
            "seed": 7,
            "tower_context": null,
            "act229_context": null
        }"#,
    )
    .unwrap();
    assert!(legacy.rounds.is_empty());
    assert!(legacy.pending_cloth_skill_opers.is_empty());

    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    let error = ActiveBattle::restore(
        &pool,
        9,
        database::db::game::battle::ActiveFightRecord {
            id: 1,
            episode_id: 10002,
            battle_id: 1002,
            multiplication: 1,
            entry_cost: "{}".into(),
            checkpoint: "{".into(),
        },
    )
    .await
    .unwrap_err();

    assert!(matches!(error, AppError::InvalidBattleCheckpoint(_)));
}

#[tokio::test]
async fn activation_rolls_back_cost_when_an_active_fight_already_exists() {
    let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
    let _ = config::init(&data_dir);
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, created_at, updated_at)
         VALUES (9, 'activation', 0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO currencies (user_id, currency_id, quantity, last_recover_time)
         VALUES (9, 4, 5, ?)",
    )
    .bind(common::time::ServerTime::now_ms())
    .execute(&pool)
    .await
    .unwrap();
    let existing_fight = battle::create_fight_instance(
        &pool,
        battle::NewFightInstance {
            user_id: 9,
            episode_id: 10002,
            battle_id: 1002,
            multiplication: 1,
            entry_cost: "{}",
            checkpoint: "{}",
            created_at: 0,
        },
    )
    .await
    .unwrap();

    let mut active = ActiveBattle {
        chapter_id: 301,
        episode_id: 10002,
        battle_id: 1002,
        seed: 7,
        start_request: Some(StartDungeonRequest {
            chapter_id: Some(301),
            episode_id: Some(10002),
            fight_group: Some(Default::default()),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert!(
        active
            .activate(&pool, 9, &reward::parse("2#4#3"))
            .await
            .is_err()
    );

    let quantity: i32 =
        sqlx::query_scalar("SELECT quantity FROM currencies WHERE user_id = 9 AND currency_id = 4")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(quantity, 5);
    assert!(active.fight_id.is_none());

    battle::finish_fight_instance(&pool, 9, existing_fight)
        .await
        .unwrap();
    active
        .activate(&pool, 9, &reward::parse("2#4#3"))
        .await
        .unwrap();
    let record = battle::load_active_fight(&pool, 9).await.unwrap().unwrap();
    let entry_cost: RewardSet = serde_json::from_str(&record.entry_cost).unwrap();
    assert_eq!(entry_cost.currencies, vec![(4, 3)]);
}

// Explicit opt-in benchmark against a disposable copy of a benchmark save.
#[tokio::test]
#[ignore]
async fn v66_mane_saved_checkpoint_benchmark() {
    let cfg = ::common::load_config().unwrap();
    let data_path = cfg.paths.excel_data.to_str().unwrap().to_owned();
    ::common::init_config(cfg.clone());
    config::configs::init(&data_path).unwrap();
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(4)
        .connect(&format!("sqlite://{}", cfg.database.path.display()))
        .await
        .unwrap();
    let player_id: i64 = std::env::var("ENIGMA_BENCH_PLAYER_ID")
        .expect("set ENIGMA_BENCH_PLAYER_ID to the player in the benchmark save")
        .parse()
        .expect("ENIGMA_BENCH_PLAYER_ID must be an integer");
    let record = database::db::game::battle::load_active_fight(&pool, player_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((record.episode_id, record.battle_id), (13500422, 109390001));
    let started = std::time::Instant::now();
    let active = ActiveBattle::restore(&pool, player_id, record)
        .await
        .unwrap();
    let elapsed = started.elapsed();
    assert_eq!(active.rounds.len(), 13);
    assert!(active.legacy_tuning);
    assert!(
        serde_json::from_str::<BattleCheckpoint>(&active.checkpoint_json().unwrap())
            .unwrap()
            .legacy_tuning
    );
    let reply = active.reconnect_reply();
    let bytes = prost::Message::encode_to_vec(&reply);
    if let Ok(path) = std::env::var("ENIGMA_BENCH_OUTPUT") {
        std::fs::write(path, &bytes).unwrap();
    }
    println!(
        "REPLAY_BENCH elapsed_ms={} rounds={} reply_bytes={}",
        elapsed.as_millis(),
        active.rounds.len(),
        bytes.len()
    );
    pool.close().await;
}

#[tokio::test]
async fn version4_qte_checkpoint_restores_pending_actions_and_replay_records() {
    use sonettobuf::{
        Fight, FightEntityInfo, FightQteInfo, FightTeam, HeroAttribute, UseQteSkillRequest,
    };
    let _ = config::init(&format!(
        "{}/../data/excel2json",
        env!("CARGO_MANIFEST_DIR")
    ));
    for target_hp in [20_000_000, 100] {
        for last_free_cast in [false, true] {
            let mut fight = Fight {
                version: Some(7),
                battle_id: Some(119405010),
                episode_id: Some(4081002),
                attacker: Some(FightTeam {
                    entitys: vec![FightEntityInfo {
                        uid: Some(10),
                        model_id: Some(3155),
                        team_type: Some(1),
                        position: Some(1),
                        level: Some(60),
                        current_hp: Some(50_000),
                        qte_skill_group: Some(315501),
                        passive_skill: vec![437715],
                        attr: Some(HeroAttribute {
                            hp: Some(50_000),
                            attack: Some(1000),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
                    qte_info: Some(FightQteInfo {
                        max: Some(10),
                        threshold: Some(6),
                        real_max: Some(15),
                        status: Some(0),
                        r#type: vec![2; 14],
                    }),
                    ..Default::default()
                }),
                defender: Some(FightTeam {
                    entitys: vec![FightEntityInfo {
                        uid: Some(-1),
                        model_id: Some(114400001),
                        team_type: Some(2),
                        position: Some(1),
                        level: Some(1),
                        current_hp: Some(target_hp),
                        attr: Some(HeroAttribute {
                            hp: Some(target_hp),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                ..Default::default()
            };
            if last_free_cast {
                fight
                    .attacker
                    .as_mut()
                    .unwrap()
                    .entitys
                    .push(FightEntityInfo {
                        uid: Some(20),
                        model_id: Some(3066),
                        team_type: Some(1),
                        position: Some(2),
                        level: Some(60),
                        current_hp: Some(50_000),
                        qte_skill_group: Some(306602),
                        attr: Some(HeroAttribute {
                            hp: Some(50_000),
                            attack: Some(1000),
                            ..Default::default()
                        }),
                        buffs: vec![sonettobuf::BuffInfo {
                            uid: Some(90),
                            buff_id: Some(306600081),
                            from_uid: Some(20),
                            layer: Some(1),
                            ..Default::default()
                        }],
                        ..Default::default()
                    });
            }
            let chapter = crate::rouge::fight::ROUGE_CHAPTER_ID;
            let built = ::battle::dungeon::BuiltFight::from_rouge_snapshot(
                fight,
                60,
                Vec::new(),
                Vec::new(),
                None,
            );
            let mut active = ActiveBattle::from_built_with_seed(
                4081002,
                119405010,
                StartDungeonRequest {
                    chapter_id: Some(chapter),
                    episode_id: Some(4081002),
                    fight_group: Some(sonettobuf::FightGroup {
                        hero_list: vec![10],
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                built,
                None,
                None,
                42,
            )
            .unwrap();
            active.fight_id = Some(7);
            active.enter_qte_round().unwrap();
            let before_restore_casts = if target_hp == 100 { 1 } else if last_free_cast { 10 } else { 2 };
            for _ in 0..before_restore_casts {
                active
                    .use_qte_skill(UseQteSkillRequest {
                        from_id: Some(10),
                        to_id: Some(-1),
                    })
                    .unwrap();
            }
            if last_free_cast && target_hp > 100 {
                let snapshot = active.reconnect_reply().fight.unwrap();
                let qte = snapshot.attacker.unwrap().qte_info.unwrap();
                assert_eq!(qte.status, Some(1));
                assert!(
                    qte.r#type.is_empty(),
                    "checkpoint must represent zero energy with a pending free cast"
                );
            }
            if target_hp == 100 {
                assert_eq!(
                    active
                        .reconnect_reply()
                        .fight
                        .unwrap()
                        .defender
                        .unwrap()
                        .entitys[0]
                        .current_hp,
                    Some(0)
                );
                assert!(!active.runtime.is_finished());
            }
            let checkpoint = active.checkpoint_json().unwrap();
            let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
            let mut restored = ActiveBattle::restore(
                &pool,
                1,
                battle::ActiveFightRecord {
                    id: 7,
                    episode_id: 4081002,
                    battle_id: 119405010,
                    multiplication: 1,
                    entry_cost: "{}".into(),
                    checkpoint,
                },
            )
            .await
            .unwrap();
            assert_eq!(restored.reconnect_reply(), active.reconnect_reply());
            assert_eq!(restored.oper_records(), active.oper_records());
            let records = restored.oper_records();
            assert_eq!(records.len(), 1);
            assert!(records[0].cloth_skill_opers.is_empty());
            assert_eq!(records[0].qte_skill_opers.len(), before_restore_casts);
            if last_free_cast && target_hp > 100 {
                assert_eq!(
                    restored
                        .plan_auto_round(&AutoRoundRequest::default())
                        .cloth_skill
                        .unwrap()
                        .from_id,
                    Some(20),
                    "restore must play37before the finisher"
                );
            }
            let mut count = 0;
            while restored
                .runtime
                .reconnect_state()
                .0
                .attacker
                .as_ref()
                .unwrap()
                .qte_info
                .as_ref()
                .unwrap()
                .status
                != Some(0)
            {
                let plan = restored
                    .plan_auto_round(&AutoRoundRequest::default())
                    .cloth_skill
                    .unwrap();
                restored
                    .use_qte_skill(UseQteSkillRequest {
                        from_id: plan.from_id,
                        to_id: plan.to_id,
                    })
                    .unwrap();
                count += 1;
                assert!(count < 20);
            }
            assert_eq!(
                restored.oper_records()[0].qte_skill_opers.len(),
                if target_hp == 100 { 2 } else if last_free_cast { 12 } else { 11 }
            );
            assert_eq!(
                restored
                    .reconnect_reply()
                    .fight
                    .unwrap()
                    .attacker
                    .unwrap()
                    .qte_info
                    .unwrap()
                    .r#type
                    .len(),
                4,
                "checkpoint replay must preserve the four reserved points"
            );
            assert!(
                restored.rounds.is_empty(),
                "QTE must not create an ordinary card round"
            );
            if target_hp == 100 {
                assert!(restored.runtime.is_finished());
            }
        }
    }
}

#[test]
fn checkpoint_records_merge_timing_for_each_cloth_operation() {
    let mut active = ActiveBattle::default();
    active.start_request = Some(StartDungeonRequest::default());
    active.pending_cloth_skill_opers = vec![UseClothSkillRequest::default(); 2];
    active.pending_merge_generated_cards = vec![false, true];
    let checkpoint: BattleCheckpoint =
        serde_json::from_str(&active.checkpoint_json().unwrap()).unwrap();
    assert_eq!(checkpoint.pending_merge_generated_cards, vec![false, true]);
    active.record_round(BeginRoundRequest::default());
    assert!(active.pending_merge_generated_cards.is_empty());
    let checkpoint: BattleCheckpoint =
        serde_json::from_str(&active.checkpoint_json().unwrap()).unwrap();
    assert_eq!(
        checkpoint.rounds[0].merge_generated_cards,
        vec![false, true]
    );
}
