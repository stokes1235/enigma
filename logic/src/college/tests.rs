use super::*;

async fn scene(db: &SqlitePool) -> CollegeScene {
    info(db, 1).await.unwrap().scene.unwrap()
}

#[tokio::test]
async fn college_repairs_old_saves_without_resetting_items_levels_or_preferences() {
    let db = storage::test_pool().await;
    let mut old = scene(&db).await;
    old.prop.as_mut().unwrap().client_data = Some("{\"entered\":1,\"lastCoin\":4}".into());
    let b = old
        .building_box
        .as_mut()
        .unwrap()
        .buildings
        .iter_mut()
        .find(|b| b.id == Some(4010001))
        .unwrap();
    b.level = Some(1);
    b.refined_prop = None;
    b.recruitment_prop = None;
    old.bag
        .as_mut()
        .unwrap()
        .items
        .iter_mut()
        .find(|i| i.id == Some(4002001))
        .unwrap()
        .count = Some(73);
    old.milestone_box.as_mut().unwrap().score = None;
    let mut tx = db.begin().await.unwrap();
    storage::save(&mut tx, 1, 0, storage::COLLEGE, &old)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let repaired = scene(&db).await;
    assert_eq!(economy::count(&repaired, 4002001), 73);
    assert_eq!(
        repaired.prop.unwrap().client_data,
        old.prop.unwrap().client_data
    );
    let b = repaired
        .building_box
        .unwrap()
        .buildings
        .into_iter()
        .find(|b| b.id == Some(4010001))
        .unwrap();
    assert_eq!(b.level, Some(1));
    assert_eq!(b.refined_prop.unwrap().uid, Some(0));
    assert!(b.recruitment_prop.is_some());
    assert_eq!(repaired.milestone_box.unwrap().score, Some(0));
}

#[tokio::test]
async fn college_first_build_dispatch_turn_recruit_and_relogin_complete_a_gameplay_cycle() {
    let db = storage::test_pool().await;
    let initial = scene(&db).await;
    assert_eq!(economy::count(&initial, 4002001), 100);
    let result = operate(&db, 1, Operation::Build(4010001)).await.unwrap();
    assert!(result.pushes.pushs.iter().any(|p| {
        p.r#type == Some(11)
            && p.building
                .iter()
                .any(|b| b.id == Some(4010001) && b.level == Some(1))
    }));
    assert!(result.pushes.pushs.iter().any(|p| {
        p.r#type == Some(6)
            && p.task
                .iter()
                .any(|t| t.id == Some(4031001) && t.state == Some(3))
    }));
    let built = scene(&db).await;
    assert_eq!(economy::count(&built, 4002001), 1000);
    // The next level costs 4000, not the last composite-key row's cost.
    assert!(operate(&db, 1, Operation::Build(4010001)).await.is_err());
    assert_eq!(scene(&db).await, built);
    operate(&db, 1, Operation::BuildingSlots(4010001, vec![1]))
        .await
        .unwrap();
    let before = scene(&db).await;
    operate(&db, 1, Operation::EndRound).await.unwrap();
    let after = scene(&db).await;
    assert!(economy::count(&after, 4002001) > economy::count(&before, 4002001));
    assert_eq!(
        economy::count(&after, 4001001),
        economy::count(&before, 4001001) - 1
    );
    assert_eq!(after.prop.unwrap().round, Some(2));
    operate(&db, 1, Operation::Build(4010004)).await.unwrap();
    assert_eq!(scene(&db).await.prop.unwrap().stage, Some(4030002));
    operate(&db, 1, Operation::Recruit).await.unwrap();
    let preview = scene(&db).await;
    assert_eq!(preview.character_box.as_ref().unwrap().characters.len(), 3);
    assert!(
        !preview
            .building_box
            .unwrap()
            .buildings
            .iter()
            .find(|b| b.id == Some(4010004))
            .unwrap()
            .recruitment_prop
            .as_ref()
            .unwrap()
            .characters
            .is_empty()
    );
    operate(
        &db,
        1,
        Operation::ConfirmRecruit {
            choice: 1,
            index: 0,
        },
    )
    .await
    .unwrap();
    let reloaded = scene(&db).await;
    assert_eq!(reloaded.character_box.unwrap().characters.len(), 4);
    assert!(
        operate(
            &db,
            1,
            Operation::ConfirmRecruit {
                choice: 1,
                index: 0
            }
        )
        .await
        .is_err()
    );
}

#[tokio::test]
async fn college_invalid_placements_and_unaffordable_turns_roll_back() {
    let db = storage::test_pool().await;
    operate(&db, 1, Operation::Build(4010001)).await.unwrap();
    let before = scene(&db).await;
    for op in [
        Operation::BuildingSlots(4010001, vec![1, 2]),
        Operation::BuildingSlots(4010001, vec![999]),
        Operation::Build(4010003),
        Operation::UpgradeCharacter(999),
        Operation::DismissCharacter(1),
        Operation::AreaSlots(4011006, vec![1]),
    ] {
        assert!(operate(&db, 1, op).await.is_err());
        assert_eq!(scene(&db).await, before);
    }
    let mut save = Save {
        scene: before,
        ..Default::default()
    };
    economy::spend(&mut save, "4001001:6").unwrap();
    let mut tx = db.begin().await.unwrap();
    storage::save(&mut tx, 1, 0, storage::COLLEGE, &save)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let before = scene(&db).await;
    assert!(operate(&db, 1, Operation::EndRound).await.is_err());
    assert_eq!(scene(&db).await, before);
}

#[tokio::test]
async fn college_ui_preferences_do_not_mutate_server_progress() {
    let db = storage::test_pool().await;
    let before = scene(&db).await;
    operate(
        &db,
        1,
        Operation::ClientData("{\"entered\":1,\"round\":999}".into()),
    )
    .await
    .unwrap();
    let after = scene(&db).await;
    let mut expected = before;
    expected.prop.as_mut().unwrap().client_data = Some("{\"entered\":1,\"round\":999}".into());
    assert_eq!(after, expected);
    assert!(
        operate(&db, 1, Operation::ClientData("[]".into()))
            .await
            .is_err()
    );
    assert!(
        operate(&db, 1, Operation::ClientData("{".into()))
            .await
            .is_err()
    );
}

async fn developed(db: &SqlitePool) -> Save {
    let mut save = Save {
        scene: scene(db).await,
        ..Default::default()
    };
    save.scene.building_box.as_mut().unwrap().buildings = config::configs::get()
        .college_building
        .iter()
        .map(|b| {
            let level = config::configs::get()
                .college_building_level
                .iter()
                .filter(|r| r.id == b.id)
                .map(|r| r.level)
                .max()
                .unwrap();
            state::building(b.id, level)
        })
        .collect();
    let id = config::configs::get()
        .college_location
        .iter()
        .map(|r| r.id)
        .min()
        .unwrap();
    save.scene
        .world_map
        .as_mut()
        .unwrap()
        .areas
        .push(CollegeWorldMapArea {
            id: Some(id),
            exploration_prop: Some(CollegeAreaExplorationProp {
                progress: Some(0),
                remain_round: Some(0),
            }),
            attribute_container: Some(CollegeAttributeContainer::default()),
            ..Default::default()
        });
    for id in [4002001, 4002002, 4002003, 4001001] {
        economy::add(&mut save, id, 100000).unwrap();
    }
    save
}

async fn persist(db: &SqlitePool, save: &Save) {
    let mut tx = db.begin().await.unwrap();
    storage::save(&mut tx, 1, 0, storage::COLLEGE, save)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

#[tokio::test]
async fn college_character_upgrade_refine_choice_and_placement_persist() {
    let db = storage::test_pool().await;
    let save = developed(&db).await;
    persist(&db, &save).await;
    operate(&db, 1, Operation::UpgradeCharacter(1))
        .await
        .unwrap();
    let old = scene(&db)
        .await
        .character_box
        .unwrap()
        .characters
        .into_iter()
        .find(|c| c.uid == Some(1))
        .unwrap();
    assert_eq!(old.level, Some(2));
    assert!(!old.entries.is_empty());
    operate(
        &db,
        1,
        Operation::LockEntry {
            uid: 1,
            index: 0,
            locked: true,
        },
    )
    .await
    .unwrap();
    operate(
        &db,
        1,
        Operation::LockEntry {
            uid: 1,
            index: 0,
            locked: false,
        },
    )
    .await
    .unwrap();
    operate(&db, 1, Operation::Refine(1)).await.unwrap();
    let before = scene(&db).await;
    assert!(
        operate(&db, 1, Operation::BuildingSlots(4010001, vec![1]))
            .await
            .is_err()
    );
    assert_eq!(scene(&db).await, before);
    let expected = before
        .building_box
        .unwrap()
        .buildings
        .into_iter()
        .find(|b| b.id == Some(4010005))
        .unwrap()
        .refined_prop
        .unwrap()
        .new_entry_id;
    operate(&db, 1, Operation::ConfirmRefine(2)).await.unwrap();
    let after = scene(&db)
        .await
        .character_box
        .unwrap()
        .characters
        .into_iter()
        .find(|c| c.uid == Some(1))
        .unwrap();
    assert_eq!(
        after
            .entries
            .iter()
            .filter_map(|e| e.id)
            .collect::<Vec<_>>(),
        expected
    );
    operate(&db, 1, Operation::BuildingSlots(4010001, vec![1]))
        .await
        .unwrap();
    operate(&db, 1, Operation::AreaSlots(4011001, vec![1]))
        .await
        .unwrap();
    let after = scene(&db).await;
    assert!(
        after
            .building_box
            .unwrap()
            .buildings
            .iter()
            .all(|b| !b.slot_character_uid.contains(&1))
    );
    assert_eq!(
        after.world_map.unwrap().areas[0].slot_character_uid,
        vec![1]
    );
}

#[tokio::test]
async fn college_exploration_progresses_only_with_an_assigned_character() {
    let db = storage::test_pool().await;
    let save = developed(&db).await;
    persist(&db, &save).await;
    operate(&db, 1, Operation::EndRound).await.unwrap();
    assert_eq!(
        scene(&db).await.world_map.unwrap().areas[0]
            .exploration_prop
            .as_ref()
            .unwrap()
            .progress,
        Some(0)
    );
    operate(&db, 1, Operation::AreaSlots(4011001, vec![2]))
        .await
        .unwrap();
    let cfg = config::configs::get()
        .college_location
        .get(4011001)
        .unwrap();
    let turns = cfg.turns_per_step
        * ((cfg.required_progress + cfg.progress_per_step - 1) / cfg.progress_per_step);
    for _ in 0..turns {
        operate(&db, 1, Operation::EndRound).await.unwrap();
    }
    assert_eq!(
        scene(&db).await.world_map.unwrap().areas[0]
            .exploration_prop
            .as_ref()
            .unwrap()
            .progress,
        Some(cfg.required_progress)
    );
}

#[tokio::test]
async fn college_activity_conversion_preserves_partial_costs_and_transaction_rollback() {
    let db = storage::test_pool().await;
    let before = scene(&db).await;
    let rate: i32 = constant(3).unwrap().parse().unwrap();
    let power: i32 = constant(13).unwrap().parse().unwrap();
    let mut tx = db.begin().await.unwrap();
    record_activity_in_transaction(&mut tx, 1, rate - 1)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(
        economy::count(&scene(&db).await, power),
        economy::count(&before, power)
    );
    let mut tx = db.begin().await.unwrap();
    record_activity_in_transaction(&mut tx, 1, 1).await.unwrap();
    tx.rollback().await.unwrap();
    assert_eq!(
        economy::count(&scene(&db).await, power),
        economy::count(&before, power)
    );
    let mut tx = db.begin().await.unwrap();
    record_activity_in_transaction(&mut tx, 1, 1).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(
        economy::count(&scene(&db).await, power),
        economy::count(&before, power) + 1
    );
}

#[tokio::test]
async fn college_story_activation_and_reward_claim_are_single_use() {
    let db = storage::test_pool().await;
    let mut save = developed(&db).await;
    economy::add(&mut save, 4003001, 1000).unwrap();
    progression::refresh(&mut save).unwrap();
    persist(&db, &save).await;
    let ids: Vec<_> = save
        .scene
        .milestone_box
        .as_ref()
        .unwrap()
        .theme
        .iter()
        .flat_map(|t| t.unlock_id.iter().copied())
        .collect();
    for id in ids {
        operate(&db, 1, Operation::ActivateStory(id)).await.unwrap();
        let before = scene(&db).await;
        assert!(operate(&db, 1, Operation::ActivateStory(id)).await.is_err());
        assert_eq!(scene(&db).await, before);
    }
    let before = scene(&db).await;
    assert!(before.milestone_box.as_ref().unwrap().score.unwrap() > 0);
    operate(&db, 1, Operation::ClaimMilestones).await.unwrap();
    assert!(!scene(&db).await.milestone_box.unwrap().gain_id.is_empty());
    assert!(operate(&db, 1, Operation::ClaimMilestones).await.is_err());
}

#[tokio::test]
async fn college_recruitment_accepts_the_native_zero_based_candidate_indices() {
    // Captured from the actual CollegeRoleRecruitView._onConfirmRecruit:
    // panels 1/2/3 produce type=1 with index=0/1/2 respectively.
    for selected in 0..3 {
        let db = storage::test_pool().await;
        let save = developed(&db).await;
        persist(&db, &save).await;
        operate(&db, 1, Operation::Recruit).await.unwrap();
        let before = scene(&db).await;
        let pending = before
            .building_box
            .as_ref()
            .unwrap()
            .buildings
            .iter()
            .find(|b| b.id == Some(4010004))
            .unwrap()
            .recruitment_prop
            .as_ref()
            .unwrap()
            .characters
            .clone();
        assert_eq!(pending.len(), 3);
        for invalid in [-1, 3, i32::MAX] {
            assert!(
                operate(
                    &db,
                    1,
                    Operation::ConfirmRecruit {
                        choice: 1,
                        index: invalid
                    }
                )
                .await
                .is_err()
            );
            assert_eq!(scene(&db).await, before);
        }
        let expected = pending[selected as usize].clone();
        operate(
            &db,
            1,
            Operation::ConfirmRecruit {
                choice: 1,
                index: selected,
            },
        )
        .await
        .unwrap();
        let after = scene(&db).await;
        assert_eq!(
            after.character_box.as_ref().unwrap().characters.len(),
            before.character_box.as_ref().unwrap().characters.len() + 1
        );
        let recruited = after
            .character_box
            .as_ref()
            .unwrap()
            .characters
            .iter()
            .find(|character| character.uid == expected.uid)
            .expect("the selected candidate's UID must be owned after confirmation");
        // Owned characters receive derived attributes/status during refresh;
        // those presentation fields are absent on the recruitment preview.
        assert_eq!(recruited.id, expected.id);
        assert_eq!(recruited.level, expected.level);
        assert_eq!(recruited.entries, expected.entries);
        assert_eq!(
            after.bag, before.bag,
            "confirming an already-paid candidate does not spend again"
        );
        assert!(
            after
                .building_box
                .as_ref()
                .unwrap()
                .buildings
                .iter()
                .find(|b| b.id == Some(4010004))
                .unwrap()
                .recruitment_prop
                .as_ref()
                .unwrap()
                .characters
                .is_empty()
        );
        assert!(
            operate(
                &db,
                1,
                Operation::ConfirmRecruit {
                    choice: 1,
                    index: selected
                }
            )
            .await
            .is_err()
        );
    }
}

#[tokio::test]
async fn college_specialty_lock_uses_native_zero_based_positions_and_preserves_others() {
    let db = storage::test_pool().await;
    let mut save = developed(&db).await;
    let c = save
        .scene
        .character_box
        .as_mut()
        .unwrap()
        .characters
        .iter_mut()
        .find(|c| c.uid == Some(1))
        .unwrap();
    c.entries = vec![
        CollegeEntry {
            id: Some(1),
            locked: Some(false),
        },
        CollegeEntry {
            id: Some(2),
            locked: Some(false),
        },
    ];
    persist(&db, &save).await;
    let before = scene(&db).await;
    for index in [-1, 2, i32::MAX] {
        assert!(
            operate(
                &db,
                1,
                Operation::LockEntry {
                    uid: 1,
                    index,
                    locked: true
                }
            )
            .await
            .is_err()
        );
        assert_eq!(scene(&db).await, before);
    }
    operate(
        &db,
        1,
        Operation::LockEntry {
            uid: 1,
            index: 0,
            locked: true,
        },
    )
    .await
    .unwrap();
    let current = scene(&db).await;
    let c = current
        .character_box
        .unwrap()
        .characters
        .into_iter()
        .find(|c| c.uid == Some(1))
        .unwrap();
    assert_eq!(c.entries[0].locked, Some(true));
    assert_eq!(c.entries[1].locked, Some(false));
    operate(
        &db,
        1,
        Operation::LockEntry {
            uid: 1,
            index: 0,
            locked: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(scene(&db).await.character_box, before.character_box);
}
