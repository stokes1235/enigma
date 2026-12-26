use super::*;
use std::time::Instant;

#[test]
fn delayed_solve_never_replaces_a_newer_turn_or_an_exit() {
    let feed = Feed::default();
    feed.replace(Some(18), Update::End);
    let old = feed.queue.lock().unwrap().revision;
    feed.replace(Some(19), Update::End);
    feed.end(18);
    let current = {
        let mut q = feed.queue.lock().unwrap();
        assert_eq!(q.owner, Some(19));
        q.finish(old, vec![]);
        assert!(matches!(q.update, Some(Update::End)));
        let rev = q.revision;
        q.finish(rev, vec![]);
        assert!(matches!(q.update, Some(Update::Solved(_))));
        q.revision
    };
    feed.end(19);
    let mut q = feed.queue.lock().unwrap();
    q.finish(current, vec![]);
    assert_eq!(q.owner, None);
    assert!(matches!(q.update, Some(Update::End)));
}

fn wait_for(path: &Path, events: &[&str]) -> Value {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let frame: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        if events.contains(&frame["event"].as_str().unwrap()) {
            return frame;
        }
        assert!(
            Instant::now() < deadline,
            "expected {events:?}, got {}",
            frame["event"]
        );
        thread::sleep(Duration::from_millis(15));
    }
}

#[test]
fn advisor_emits_live_snapshot_plans_and_clears_when_finished() {
    let _ = config::init(&format!(
        "{}/../data/excel2json",
        env!("CARGO_MANIFEST_DIR")
    ));
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../../../battle/src/engine/runtime/tests/fixtures/drake_lorentz_capture_627.json"
    ))
    .unwrap();
    let mut fight: sonettobuf::Fight = serde_json::from_value(fixture["fight"].clone()).unwrap();
    let id = fight.battle_id.unwrap();
    let team = fight.attacker.as_mut().unwrap();
    team.power = Some(99);
    team.entitys[0].user_id = Some(3456789);
    let built = ::battle::dungeon::BuiltFight::from_rouge_snapshot(fight, 0, vec![], vec![], None);
    let battle = Battle::start(
        ::battle::catalog::BattleCatalog::new(config::configs::get()),
        built,
        fixture["seed"].as_u64().unwrap(),
    )
    .unwrap();
    let path = env::temp_dir().join(format!("advisor-test-{}.json", process::id()));
    let feed = Feed::start(path.clone()).unwrap();
    assert_eq!(wait_for(&path, &["waiting"])["seq"], 1);
    let actual = capture::hand_state(battle.card_info_push());
    let shared = Arc::new(ActiveBattle {
        runtime: battle.clone(),
        fight_id: Some(627),
        battle_id: id,
        ..Default::default()
    });
    let start = Instant::now();
    feed.replace(
        Some(627),
        Update::Board {
            id: 627,
            battle_id: id,
            battle: Arc::clone(&shared),
        },
    );
    eprintln!("advisor publish: {:?}", start.elapsed());
    let early = wait_for(&path, &["first", "comparing", "ready", "unavailable"]);
    eprintln!(
        "advisor initial: {:?} {:?}",
        early["event"],
        start.elapsed()
    );
    assert!(!early["plans"].as_array().unwrap().is_empty());
    let frame = wait_for(&path, &["ready", "unavailable"]);
    assert_eq!(early["decision"], frame["decision"]);
    assert_eq!(frame["event"], "ready");
    assert_eq!(frame["version"], 5);
    assert!(matches!(frame["seq"].as_u64(), Some(3..=5)));
    assert_eq!(frame["fightId"], 627);
    assert_eq!(frame["battleId"], id);
    assert_eq!(frame["round"], 1);
    assert_eq!(frame["hand"], actual);
    assert_eq!(frame["teams"], capture::teams(&battle.reconnect_state().0));
    assert_eq!(frame["aiCards"], json!(battle.card_deck(1).unwrap()));
    assert!(!frame.to_string().contains("userId"));
    let plans = frame["plans"].as_array().unwrap();
    eprintln!(
        "advisor sample: {} plans in {:?}",
        plans.len(),
        start.elapsed()
    );
    assert!((1..=3).contains(&plans.len()));
    for plan in plans {
        let first = &plan["steps"][0];
        if plan["tuning"].as_array().unwrap().is_empty() {
            let card = &frame["hand"]["cards"][first["index"].as_u64().unwrap() as usize - 1];
            assert_eq!(first["skillId"], card["skillId"]);
            assert_eq!(first["uid"], card["uid"]);
        }
        assert!(plan["cycle"].as_array().unwrap().len() <= 3);
        assert!(first["index"].as_u64().unwrap() <= plan["handSize"].as_u64().unwrap());
        assert!(first["cost"].is_number());
        assert!(first.get("moveTo").is_some());
        assert!(plan["nextMoxie"].is_array() && plan["nextUltimates"].is_array());
        assert!(plan["nextPrecasts"].is_number());
        assert_eq!(
            !plan["nextSequence"].as_array().unwrap().is_empty(),
            plan["nextDamage"].is_number()
        );
    }
    if let Some(sample) = env::var_os("ENIGMA_ADVISOR_SAMPLE") {
        fs::copy(&path, sample).unwrap();
    }
    // A retry after a complete result really reruns the worker. The new
    // revision drops any pinned sequence, even when the hand is unchanged.
    let request = refresh_path(&path);
    let revision = frame["decision"].as_u64().unwrap();
    let command = format!("{} 627 {revision}", process::id());
    let start = Instant::now();
    fs::write(&request, &command).unwrap();
    loop {
        let next: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        if next["decision"] == revision + 1 && !next["plans"].as_array().unwrap().is_empty() {
            assert_eq!(next["hand"], actual);
            assert_eq!(next["fightId"], 627);
            assert_eq!(next["round"], 1);
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(15));
        thread::sleep(Duration::from_millis(15));
    }
    eprintln!(
        "advisor manual refresh to first result: {:?}",
        start.elapsed()
    );
    assert!(!request.exists());
    // An old click arriving as a new board is solved must not restart it.
    fs::write(&request, &command).unwrap();
    feed.retry(&request, revision + 1, &shared);
    assert!(!request.exists());
    assert_eq!(feed.queue.lock().unwrap().revision, revision + 1);

    // Simulate quick tuning, followed by an exit. Only the latest board is pending.
    let rapid = Instant::now();
    for i in 0..100 {
        feed.replace(
            Some(627),
            Update::Board {
                id: 627,
                battle_id: id,
                battle: Arc::clone(&shared),
            },
        );
        if i == 0 {
            thread::yield_now();
        }
    }
    eprintln!("advisor 100 replacements: {:?}", rapid.elapsed());
    feed.end(627);
    let end = wait_for(&path, &["ended"]);
    assert!(end["seq"].as_u64().unwrap() > frame["seq"].as_u64().unwrap());
    assert_eq!(end["plans"], json!([]));
    assert_eq!(end["hand"]["cards"], json!([]));
    assert!(end["teams"].is_null());
    feed.stop();
    fs::remove_file(path).unwrap();
}

#[test]
fn qte_shows_the_snapshot_but_pauses_card_planning_until_exit() {
    let _ = config::init(&format!(
        "{}/../data/excel2json",
        env!("CARGO_MANIFEST_DIR")
    ));
    let catalog = ::battle::catalog::BattleCatalog::new(config::configs::get());
    for (status, event) in [(0, "thinking"), (1, "paused"), (2, "paused")] {
        let battle = ::battle::tooling::unstarted_battle(
            catalog,
            sonettobuf::Fight {
                attacker: Some(sonettobuf::FightTeam {
                    qte_info: Some(sonettobuf::FightQteInfo {
                        status: Some(status),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .unwrap();
        let frame = snapshot(51, 463, &battle);
        assert_eq!(frame["event"], event);
        assert_eq!(frame["teams"]["attacker"]["qteInfo"]["status"], status);
        assert_eq!(frame["plans"], json!([]));
    }
}

#[test]
fn manual_retry_cannot_replace_a_redeal_or_revive_a_finished_fight() {
    let feed = Feed::default();
    let board = Arc::new(ActiveBattle {
        fight_id: Some(10),
        ..Default::default()
    });
    let request = env::temp_dir().join(format!("advisor-stale-{}.refresh", process::id()));
    let write = |pid, id, rev| fs::write(&request, format!("{pid} {id} {rev}")).unwrap();
    let pid = process::id();
    feed.replace(
        Some(10),
        Update::Board {
            id: 10,
            battle_id: 0,
            battle: board.clone(),
        },
    );
    for (p, id, rev) in [(pid, 11, 1), (0, 10, 1), (pid, 10, 0)] {
        write(p, id, rev);
        feed.retry(&request, 1, &board);
        assert_eq!(feed.queue.lock().unwrap().revision, 1);
    }
    write(pid, 10, 1);
    feed.replace(
        Some(10),
        Update::Board {
            id: 10,
            battle_id: 0,
            battle: board.clone(),
        },
    );
    feed.retry(&request, 1, &board);
    assert_eq!(feed.queue.lock().unwrap().revision, 2);
    write(pid, 10, 2);
    feed.end(10);
    feed.retry(&request, 2, &board);
    let q = feed.queue.lock().unwrap();
    assert_eq!(q.owner, None);
    assert!(matches!(q.update, Some(Update::End)));
    assert!(!request.exists());
}
