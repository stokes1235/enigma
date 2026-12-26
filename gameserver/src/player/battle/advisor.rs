//! Local companion feed. Share a committed decision point read-only. Candidate
//! mutations, serialization and disk I/O happen only on the worker threads.
use std::{
    env, fs, io,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    process,
    sync::{Arc, Condvar, Mutex, OnceLock},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use ::battle::{Battle, RoundAdvice};
use serde_json::{Value, json};

use super::{ActiveBattle, capture};

static ADVISOR: OnceLock<Arc<Feed>> = OnceLock::new();

fn output_path() -> Option<PathBuf> {
    if let Some(path) = env::var_os("ENIGMA_ADVISOR_PATH") {
        return (!path.is_empty()).then(|| path.into());
    }
    let exe = env::current_exe().ok()?;
    let dir = exe.parent()?;
    dir.join("r1999-advisor.exe")
        .is_file()
        .then(|| dir.join("battle-advisor.json"))
}

/// Called only after a successful listen, so a second server failing to bind
/// cannot reset the running server's view.
pub(crate) fn init() {
    let Some(path) = output_path() else { return };
    match Feed::start(path.clone()) {
        Ok(feed) => {
            let _ = ADVISOR.set(feed);
            tracing::info!(?path, "Local battle advisor enabled");
        }
        Err(error) => tracing::warn!(?path, %error, "Battle advisor unavailable"),
    }
}

pub(super) fn observe(active: &Arc<ActiveBattle>) {
    let (Some(feed), Some(id)) = (ADVISOR.get(), active.fight_id) else {
        return;
    };
    if active.runtime.is_finished() || active.is_replay == Some(true) {
        feed.replace(None, Update::End);
    } else {
        feed.replace(
            Some(id),
            Update::Board {
                id,
                battle_id: active.battle_id,
                battle: Arc::clone(active),
            },
        );
    }
}

pub(super) fn end(fight_id: Option<i64>) {
    if let (Some(feed), Some(id)) = (ADVISOR.get(), fight_id) {
        feed.end(id);
    }
}

enum Update {
    End,
    Board {
        id: i64,
        battle_id: i32,
        battle: Arc<ActiveBattle>,
    },
    Qte(sonettobuf::ClothSkillInfo),
    First(RoundAdvice),
    Comparing(Vec<RoundAdvice>),
    Solved(Vec<RoundAdvice>),
}

// One pending file update and one pending simulation, never one thread per
// card. The writer can invalidate a recommendation even during a long search.
#[derive(Default)]
struct Queue {
    revision: u64,
    owner: Option<i64>,
    update: Option<Update>,
    job: Option<Arc<ActiveBattle>>,
    stopped: bool,
}

impl Queue {
    fn replace(&mut self, id: Option<i64>, update: Update) {
        self.revision += 1;
        self.owner = id;
        self.update = Some(update);
        self.job = None;
    }

    fn finish(&mut self, revision: u64, plans: Vec<RoundAdvice>) {
        if self.revision == revision {
            self.update = Some(Update::Solved(plans));
        }
    }
}

#[derive(Default)]
struct Feed {
    queue: Mutex<Queue>,
    wake: Condvar,
}

impl Feed {
    fn start(path: PathBuf) -> io::Result<Arc<Self>> {
        publish(&path, 1, &empty("waiting"))?;
        let feed = Arc::new(Self::default());
        let solver = feed.clone();
        thread::Builder::new()
            .name("advisor-solve".into())
            .stack_size(16 << 20)
            .spawn(move || solver.solve())?;
        let writer = feed.clone();
        if let Err(e) = thread::Builder::new()
            .name("advisor-write".into())
            .stack_size(8 << 20)
            .spawn(move || writer.write(&path))
        {
            feed.stop();
            return Err(e);
        }
        Ok(feed)
    }

    fn stop(&self) {
        self.queue.lock().unwrap().stopped = true;
        self.wake.notify_all();
    }

    fn replace(&self, id: Option<i64>, update: Update) {
        self.queue.lock().unwrap().replace(id, update);
        self.wake.notify_all();
    }

    fn end(&self, id: i64) {
        let mut q = self.queue.lock().unwrap();
        if q.owner == Some(id) {
            q.replace(None, Update::End);
            self.wake.notify_all();
        }
    }

    fn solve(&self) {
        // A single below-normal-priority CPU worker yields to game and render threads.
        #[cfg(windows)]
        unsafe {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn GetCurrentThread() -> *mut std::ffi::c_void;
                fn SetThreadPriority(thread: *mut std::ffi::c_void, priority: i32) -> i32;
            }
            const THREAD_PRIORITY_BELOW_NORMAL: i32 = -1;
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        }
        loop {
            let (revision, battle) = {
                let mut q = self
                    .wake
                    .wait_while(self.queue.lock().unwrap(), |q| {
                        !q.stopped && q.job.is_none()
                    })
                    .unwrap();
                if q.stopped {
                    return;
                }
                (q.revision, q.job.take().unwrap())
            };
            let started = std::time::Instant::now();
            let cancelled = || {
                let q = self.queue.lock().unwrap();
                q.stopped || q.revision != revision
            };
            let first = |plan: &RoundAdvice| {
                let mut q = self.queue.lock().unwrap();
                if !q.stopped && q.revision == revision {
                    q.update = Some(Update::First(plan.clone()));
                    self.wake.notify_all();
                }
            };
            // The dedicated QTE selector runs on this low-priority solver as well.
            if let Ok(Some(action)) = catch_unwind(AssertUnwindSafe(|| battle.runtime.advice_qte()))
            {
                let mut q = self.queue.lock().unwrap();
                if !q.stopped && q.revision == revision {
                    q.update = Some(Update::Qte(action));
                    self.wake.notify_all();
                }
                continue;
            }
            let plans = catch_unwind(AssertUnwindSafe(|| {
                battle.runtime.advise_cycle_stream(
                    !battle.legacy_tuning,
                    cancelled,
                    first,
                    |plans| {
                        let mut q = self.queue.lock().unwrap();
                        if !q.stopped && q.revision == revision {
                            q.update = Some(Update::Comparing(plans));
                            self.wake.notify_all();
                        }
                    },
                )
            }))
            .unwrap_or_else(|_| {
                tracing::warn!("Battle advisor could not evaluate this position");
                Vec::new()
            });
            tracing::debug!(
                revision,
                elapsed_ms = started.elapsed().as_millis() as u64,
                plans = plans.len(),
                "Battle advice worker"
            );
            self.queue.lock().unwrap().finish(revision, plans);
            self.wake.notify_all();
        }
    }

    // The companion can only ask to retry a published decision. It cannot
    // supply a hand, alter a battle, or resurrect a superseded checkpoint.
    fn retry(&self, request: &Path, revision: u64, battle: &Arc<ActiveBattle>) {
        let Some(id) = battle.fight_id else { return };
        let expected = format!("{} {id} {revision}", process::id());
        if !take_request(request, &expected) {
            return;
        }
        let mut q = self.queue.lock().unwrap();
        if !q.stopped && q.revision == revision && q.owner == Some(id) {
            q.replace(
                Some(id),
                Update::Board {
                    id,
                    battle_id: battle.battle_id,
                    battle: Arc::clone(battle),
                },
            );
            self.wake.notify_all();
        }
    }

    fn write(&self, path: &Path) {
        let mut frame = empty("waiting");
        let mut seq = 1;
        let request = refresh_path(path);
        let mut current = None;
        loop {
            let (revision, update) = {
                let idle = |q: &mut Queue| !q.stopped && q.update.is_none();
                let lock = self.queue.lock().unwrap();
                // During battle, also check the single local refresh slot.
                // All file access is outside the queue lock and gameplay path.
                let mut q = if current.is_some() {
                    self.wake
                        .wait_timeout_while(lock, Duration::from_millis(100), idle)
                        .unwrap()
                        .0
                } else {
                    self.wake.wait_while(lock, idle).unwrap()
                };
                if q.stopped {
                    return;
                }
                let revision = q.revision;
                let Some(update) = q.update.take() else {
                    drop(q);
                    if let Some(battle) = &current {
                        self.retry(&request, revision, battle);
                    }
                    continue;
                };
                (revision, update)
            };
            match update {
                Update::End => {
                    current = None;
                    frame = empty("ended");
                }
                Update::Board {
                    id,
                    battle_id,
                    battle,
                } => {
                    current = Some(Arc::clone(&battle));
                    frame = catch_unwind(AssertUnwindSafe(|| {
                        snapshot(id, battle_id, &battle.runtime)
                    }))
                    .unwrap_or_else(|_| empty("unavailable"));
                    if frame["event"] == "thinking" || frame["event"] == "paused" {
                        let mut q = self.queue.lock().unwrap();
                        if q.revision != revision {
                            continue;
                        }
                        q.job = Some(battle);
                        self.wake.notify_all();
                    }
                }
                Update::Qte(action) => {
                    frame["event"] = "qte".into();
                    frame["plans"] = json!([]);
                    frame["qteAction"] = json!({"enter":action.r#type==Some(12),"uid":action.from_id,"target":action.to_id});
                }
                Update::First(candidate) => {
                    frame["event"] = "first".into();
                    frame["plans"] = Value::Array(vec![plan(&candidate)]);
                }
                Update::Comparing(plans) => {
                    frame["event"] = "comparing".into();
                    frame["plans"] = Value::Array(plans.iter().map(plan).collect());
                }
                Update::Solved(plans) => {
                    frame["event"] = if plans.is_empty() {
                        "unavailable"
                    } else {
                        "ready"
                    }
                    .into();
                    frame["plans"] = Value::Array(plans.iter().map(plan).collect());
                }
            }
            // Only this thread publishes. A new board supersedes both queued
            // work and a still-running computation for the previous revision.
            if self.queue.lock().unwrap().revision != revision {
                continue;
            }
            frame["decision"] = revision.into();
            seq += 1;
            if let Err(error) = publish(path, seq, &frame) {
                tracing::warn!(%error, "Unable to update battle advisor file");
            }
        }
    }
}

fn refresh_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".refresh");
    name.into()
}

// Atomically claim a request, so a new click cannot be removed by an older
// read. The only valid payload is the current PID, fight ID and revision.
fn take_request(request: &Path, expected: &str) -> bool {
    if !request.is_file() {
        return false;
    }
    let claimed = request.with_extension(format!("refresh.{}.read", process::id()));
    if fs::rename(request, &claimed).is_err() {
        return false;
    }
    let matches = fs::symlink_metadata(&claimed)
        .is_ok_and(|m| m.is_file() && m.len() == expected.len() as u64)
        && fs::read(&claimed).is_ok_and(|b| b == expected.as_bytes());
    let _ = fs::remove_file(claimed);
    matches
}

fn empty(event: &str) -> Value {
    json!({"event":event, "fightId":0, "round":0, "battleId":0, "teams":null,
        "hand":{"cards":[],"actionPoints":0,"remainingMoves":0,"extraMoveActions":0},
        "aiCards":[], "plans":[]})
}

fn snapshot(id: i64, battle_id: i32, battle: &Battle) -> Value {
    let (fight, _) = battle.reconnect_state();
    let in_qte = fight
        .attacker
        .as_ref()
        .and_then(|t| t.qte_info.as_ref())
        .and_then(|q| q.status)
        .unwrap_or_default()
        != 0;
    json!({
        "event":if in_qte {"paused"} else {"thinking"},
        "fightId":id,"battleId":battle_id,"round":battle.current_round(),
        "teams":capture::teams(&fight),
        "profiles":battle.advice_profiles(),
        "hand":capture::hand_state(battle.card_info_push()),
        "aiCards":battle.card_deck(1).unwrap_or_default(),
        "plans":[]
    })
}

fn tuning(p: &RoundAdvice) -> Vec<Value> {
    p.tuning
        .iter()
        .map(|a| {
            json!({"skillId":a.skill_id,"target":a.target,"before":a.before,"after":a.after,
          "removed":a.removed.map(|(uid,id)|json!({"uid":uid,"skillId":id}))})
        })
        .collect()
}

fn plan(p: &RoundAdvice) -> Value {
    let cycle: Vec<_> = p
        .cycle
        .iter()
        .map(|r| {
            let sequence: Vec<_> = r
                .steps
                .iter()
                .filter(|s| s.move_to.is_none())
                .map(|s| json!({"uid":s.uid,"skillId":s.skill_id}))
                .collect();
            json!({"damage":r.damage,"score":r.score,"link":r.link,"metrics":r.metrics,"resources":r.resources,"won":r.won,"tuning":tuning(r),
            "moves":r.steps.iter().filter(|s|s.move_to.is_some()).count(),
            "print":r.steps.iter().find_map(|s|s.choice_uid.and(s.choice)),
            "power":r.power_after,"sequence":sequence,"ultimates":r.next_ultimates})
        })
        .collect();
    let steps: Vec<_> = p
        .steps
        .iter()
        .map(|step| {
            json!({
                "index":step.index, "uid":step.uid,"target":step.target,"skillId":step.skill_id,
                "cost":step.cost, "choice":step.choice, "choiceUid":step.choice_uid, "moveTo":step.move_to
            })
        })
        .collect();
    let next: Vec<_> = p
        .next_sequence
        .iter()
        .map(|&(uid, skill_id)| json!({"uid":uid,"skillId":skill_id}))
        .collect();
    let moxie: Vec<_> = p
        .next_moxie
        .iter()
        .map(|&(uid, from, to)| json!({"uid":uid,"from":from,"to":to}))
        .collect();
    json!({"steps":steps,"link":p.link,"metrics":p.metrics,"preset":p.preset,"resources":p.resources,"tuning":tuning(p),"handSize":p.hand_size,"cycle":cycle,"power":p.power_after,"damage":p.damage,"incoming":p.incoming,"survivors":p.survivors,
        "defeated":p.defeated,"score":p.score,"won":p.won,
        "nextUltimates":p.next_ultimates,"nextMoxie":moxie,
        "nextPrecasts":p.next_precasts,"nextDamage":p.next_damage,"nextSequence":next})
}

fn publish(path: &Path, seq: u64, frame: &Value) -> io::Result<()> {
    #[derive(serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Envelope<'a> {
        version: u32,
        seq: u64,
        timestamp_ms: u64,
        pid: u32,
        #[serde(flatten)]
        frame: &'a Value,
    }
    let bytes = serde_json::to_vec(&Envelope {
        version: 5,
        seq,
        timestamp_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64,
        pid: process::id(),
        frame,
    })?;
    let temp = path.with_extension(format!("{}.tmp", process::id()));
    fs::write(&temp, bytes)?;
    // Antivirus or a reader may briefly hold the previous file on Windows.
    for attempt in 0..5 {
        match fs::rename(&temp, path) {
            Ok(()) => return Ok(()),
            Err(e)
                if attempt < 4
                    && (e.kind() == io::ErrorKind::PermissionDenied
                        || e.raw_os_error() == Some(32)) =>
            {
                thread::sleep(Duration::from_millis(10 << attempt));
            }
            Err(e) => {
                let _ = fs::remove_file(&temp);
                return Err(e);
            }
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests;
