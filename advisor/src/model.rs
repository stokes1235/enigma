//! A snapshot is an immutable decision point. Never infer the next hand from clicks.
use serde::Deserialize;
use serde_json::Value;
use std::{collections::HashMap, fs, io, path::PathBuf, time::SystemTime};

pub type Id = i64;

#[derive(Default, Deserialize)]
pub struct Names {
    pub hero: HashMap<Id, String>,
    pub monster: HashMap<Id, String>,
    pub equip: HashMap<Id, String>,
    pub skill: HashMap<Id, (String, i32, String)>,
    pub buff: HashMap<Id, String>,
}

pub fn names() -> Names {
    serde_json::from_slice(include_bytes!("../assets/names.json")).expect("built-in label table")
}
pub fn demo() -> Snapshot {
    parse(include_bytes!("../assets/demo.json")).expect("built-in example")
}

pub const SAMPLE_NAMES: [&str; 11] = [
    "余辉循环",
    "启示倍率",
    "术具配能",
    "薪血收支",
    "电场循环",
    "梁月红绿区",
    "中毒转化",
    "追击混搭",
    "反击护盾",
    "仪式爆发",
    "仪式与反击",
];
pub fn examples() -> Vec<Snapshot> {
    let mut all = vec![demo()];
    let raw: Vec<Value> =
        serde_json::from_slice(include_bytes!("../assets/examples.json")).expect("examples");
    for entry in raw {
        all.push(parse(entry.to_string().as_bytes()).expect("sample"));
    }
    all
}
pub fn num(obj: &Value, key: &str) -> Id {
    obj[key].as_i64().unwrap_or_default()
}
pub fn list<'a>(obj: &'a Value, key: &str) -> &'a [Value] {
    obj[key].as_array().map(Vec::as_slice).unwrap_or_default()
}

#[derive(Deserialize, Default, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Snapshot {
    pub version: u32,
    pub seq: u64,
    pub decision: u64,
    pub timestamp_ms: u64,
    pub pid: u32,
    pub event: String,
    pub round: u32,
    pub battle_id: Id,
    pub fight_id: Id,
    pub teams: Value,
    pub hand: Value,
    pub ai_cards: Vec<Value>,
    pub plans: Vec<Plan>,
    pub profiles: Vec<(i32, usize, i32)>,
    pub qte_action: Value,
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub damage: Id,
    pub incoming: Id,
    pub survivors: usize,
    pub defeated: usize,
    pub score: Id,
    pub won: bool,
    pub steps: Vec<Step>,
    #[serde(default)]
    pub tuning: Vec<Tune>,
    pub hand_size: Option<usize>,
    pub power: Option<i32>,
    #[serde(default)]
    pub cycle: Vec<CycleTurn>,
    #[serde(default)]
    pub resources: Vec<(i32, usize, i32)>,
    pub link: Option<(usize, usize, String)>,
    #[serde(default)]
    pub metrics: Value,
    #[serde(default)]
    pub preset: i32,
    #[serde(default)]
    pub next_ultimates: Vec<Id>,
    #[serde(default)]
    pub next_moxie: Vec<Moxie>,
    // A missing count identifies older snapshots without a forecast.
    pub next_precasts: Option<usize>,
    pub next_damage: Option<Id>,
    #[serde(default)]
    pub next_sequence: Vec<ForecastSpell>,
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Tune {
    pub skill_id: Id,
    pub target: Id,
    pub before: i32,
    pub after: i32,
    pub removed: Option<ForecastSpell>,
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct CycleTurn {
    pub sequence: Vec<ForecastSpell>,
    #[serde(default)]
    pub resources: Vec<(i32, usize, i32)>,
    pub link: Option<(usize, usize, String)>,
    #[serde(default)]
    pub metrics: Value,
    pub damage: Id,
    pub score: Id,
    pub tuning: Vec<Tune>,
    pub ultimates: Vec<Id>,
    pub power: i32,
    pub moves: usize,
    pub print: Option<Id>,
    pub won: bool,
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ForecastSpell {
    pub uid: Id,
    pub skill_id: Id,
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct Moxie {
    pub uid: Id,
    pub from: i32,
    pub to: i32,
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub index: usize,
    pub uid: Id,
    pub skill_id: Id,
    pub target: Id,
    pub cost: i32,
    pub choice: Option<Id>,
    pub choice_uid: Option<Id>,
    pub move_to: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Status {
    NotFound,
    Stopped,
    BadData,
    Connected,
}

pub fn parse(bytes: &[u8]) -> Option<Snapshot> {
    let mut s: Snapshot = serde_json::from_slice(bytes).ok()?;
    if !matches!(s.version, 1..=5)
        || !matches!(
            s.event.as_str(),
            "waiting"
                | "first"
                | "comparing"
                | "ready"
                | "thinking"
                | "unavailable"
                | "paused"
                | "qte"
                | "ended"
        )
    {
        return None;
    }
    // Nothing from a previous state is actionable while waiting for the server.
    if !matches!(s.event.as_str(), "first" | "comparing" | "ready") {
        s.plans.clear();
    }
    let ap = s.points();
    let size = s.cards().len();
    s.plans.retain(|plan| {
        let mut left = ap;
        let size = if plan.tuning.is_empty() {
            size
        } else {
            plan.hand_size.unwrap_or(0)
        };
        plan.tuning.len() <= 2
            && plan.cycle.len() <= 3
            && size <= 256
            && plan.tuning.iter().all(|a| {
                a.before >= 0
                    && a.after >= 0
                    && matches!(
                        a.skill_id,
                        30010201 | 30010202 | 30010401 | 30010501 | 30010502 | 30010701 | 30010702
                    )
            })
            && !plan.steps.is_empty()
            && plan.steps.iter().all(|step| {
                if step.index == 0
                    || step.index > size
                    || step.move_to.is_some_and(|to| {
                        to == 0 || to > size || to == step.index || step.choice.is_some()
                    })
                    || step.skill_id <= 0
                    || step.cost < 0
                    || step.cost > left
                {
                    return false;
                }
                left -= step.cost;
                true
            })
    });
    s.plans.truncate(3);
    Some(s)
}

pub struct Feed {
    pub snapshot: Snapshot,
    pub status: Status,
    path: PathBuf,
    stamp: Option<(SystemTime, u64)>,
    pub preview: bool,
}
impl Feed {
    pub fn new(path: PathBuf, preview: bool) -> Self {
        Self {
            snapshot: Snapshot::default(),
            status: Status::NotFound,
            path,
            stamp: None,
            preview,
        }
    }
    /// The request slot is separate from the read-only snapshot. The server
    /// ignores the ticket if tuning or a new turn has overtaken this click.
    pub fn request_refresh(&self) -> io::Result<()> {
        let s = &self.snapshot;
        if self.preview || self.status != Status::Connected || !s.can_refresh() {
            return Err(io::ErrorKind::NotConnected.into());
        }
        let mut name = self.path.as_os_str().to_owned();
        name.push(".refresh");
        let path = PathBuf::from(name);
        let temp = path.with_extension(format!("refresh.{}.tmp", std::process::id()));
        let ticket = format!("{} {} {}", s.pid, s.fight_id, s.decision);
        let result = fs::write(&temp, ticket).and_then(|()| fs::rename(&temp, &path));
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
    fn clear(&mut self, status: Status) -> bool {
        let changed = self.status != status;
        self.status = status;
        self.snapshot = Snapshot::default();
        self.stamp = None;
        changed
    }
    pub fn poll(&mut self, alive: impl Fn(u32, u64) -> bool) -> bool {
        let Ok(meta) = fs::metadata(&self.path) else {
            return self.clear(Status::NotFound);
        };
        let stamp = (
            meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            meta.len(),
        );
        if self.stamp == Some(stamp) && self.status == Status::Connected {
            if !self.preview && !alive(self.snapshot.pid, self.snapshot.timestamp_ms) {
                return self.clear(Status::Stopped);
            }
            return false;
        }
        if meta.len() > 8 * 1024 * 1024 {
            return self.clear(Status::BadData);
        }
        let Some(next) = fs::read(&self.path).ok().and_then(|bytes| parse(&bytes)) else {
            return self.clear(Status::BadData);
        };
        if !self.preview && !alive(next.pid, next.timestamp_ms) {
            return self.clear(Status::Stopped);
        }
        if self.status == Status::Connected
            && self.snapshot.pid == next.pid
            && next.seq < self.snapshot.seq
            && next.timestamp_ms <= self.snapshot.timestamp_ms
        {
            return false;
        }
        self.snapshot = next;
        self.stamp = Some(stamp);
        self.status = Status::Connected;
        true
    }
}

impl Snapshot {
    pub fn can_refresh(&self) -> bool {
        self.version >= 4
            && self.pid > 0
            && self.round > 0
            && self.decision > 0
            && !matches!(self.event.as_str(), "ended" | "waiting")
    }
    /// A ready reply for an unchanged board can arrive while the user is
    /// inspecting a unit. Only a new decision point should close the panel.
    pub fn pending_key(&self) -> Option<(u32, Id, u32, u64)> {
        (matches!(self.event.as_str(), "thinking" | "first" | "comparing") && self.decision != 0)
            .then_some((self.pid, self.fight_id, self.round, self.decision))
    }
    pub fn completes(&self, key: Option<(u32, Id, u32, u64)>) -> bool {
        matches!(
            self.event.as_str(),
            "first" | "comparing" | "ready" | "unavailable"
        ) && key == Some((self.pid, self.fight_id, self.round, self.decision))
    }
    pub fn cards(&self) -> &[Value] {
        list(&self.hand, "cards")
    }
    pub fn points(&self) -> i32 {
        num(&self.hand, "actionPoints").clamp(0, 1000) as i32
    }
    pub fn side(&self, enemy: bool) -> &[Value] {
        list(
            &self.teams[if enemy { "defender" } else { "attacker" }],
            "front",
        )
    }
    pub fn unit(&self, uid: Id) -> Option<&Value> {
        self.side(false)
            .iter()
            .chain(self.side(true))
            .find(|u| num(u, "uid") == uid)
    }
    pub fn enemy(&self, uid: Id) -> bool {
        self.side(true).iter().any(|u| num(u, "uid") == uid)
    }
    pub fn entity(&self, n: &Names, uid: Id) -> String {
        let Some(u) = self.unit(uid) else {
            return if uid == 0 {
                "关卡".into()
            } else {
                format!("单位 {uid}")
            };
        };
        let model = num(u, "modelId");
        if self.enemy(uid) {
            return format!("敌 {} 号", num(u, "position"));
        }
        n.hero
            .get(&model)
            .cloned()
            .unwrap_or_else(|| format!("我方 {} 号", num(u, "position")))
    }
    pub fn spell(&self, n: &Names, uid: Id, skill: Id) -> String {
        if skill == 0 {
            return "无".into();
        }
        let entry = n.skill.get(&skill);
        let unit = self.unit(uid);
        let title = entry
            .map(|x| x.0.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                let u = unit?;
                if num(u, "ultimateSkillId") == skill {
                    return Some("至终的仪式".into());
                }
                for (key, label) in [("skillGroup1", "一技能"), ("skillGroup2", "二技能")] {
                    if list(u, key).iter().any(|id| id.as_i64() == Some(skill)) {
                        return Some(label.into());
                    }
                }
                None
            })
            .unwrap_or_else(|| format!("#{skill}"));
        match entry.map(|x| x.1) {
            Some(rank @ 1..=3) => format!("{title} {rank}★"),
            _ => title,
        }
    }
    pub fn target(&self, n: &Names, step: &Step) -> String {
        if let Some(to) = step.move_to {
            return format!("移至第 {to} 位");
        }
        if let Some(choice) = step.choice.filter(|id| *id > 0) {
            if let Some(uid) = step.choice_uid.filter(|&id| id != 0) {
                return format!(
                    "印牌  {} · {}",
                    self.entity(n, uid),
                    self.spell(n, uid, choice)
                );
            }
            return format!("选择 {}", self.spell(n, step.uid, choice));
        }
        if n.skill.get(&step.skill_id).is_some_and(|t| t.2 == "群盾") {
            return "我方全体".into();
        }
        if step.uid != 0 && step.target == step.uid {
            return "自身".into();
        }
        if let Some(kind) = n.skill.get(&step.skill_id).map(|x| x.2.as_str()) {
            if kind == "群攻" {
                return if self.enemy(step.target) {
                    format!("群攻 · 主{}", self.entity(n, step.target))
                } else {
                    "敌方全体".into()
                };
            }
        }
        if step.target == 0 {
            "自动选取".into()
        } else {
            self.entity(n, step.target)
        }
    }
    pub fn alert(&self, n: &Names) -> (String, String) {
        let mut targets: Vec<(Id, usize)> = Vec::new();
        let mut group = 0;
        for card in &self.ai_cards {
            let target = num(card, "targetUid");
            let kind = n
                .skill
                .get(&num(card, "skillId"))
                .map(|a| a.2.as_str())
                .unwrap_or("");
            if kind == "群攻" {
                group += 1;
                continue;
            }
            if matches!(kind, "增益" | "自身" | "护盾" | "群盾" | "治疗" | "反制")
                || !self.side(false).iter().any(|u| num(u, "uid") == target)
            {
                continue;
            }
            if let Some(t) = targets.iter_mut().find(|t| t.0 == target) {
                t.1 += 1
            } else {
                targets.push((target, 1))
            }
        }
        let group_label = if group > 0 {
            format!("群攻 ×{group}  ")
        } else {
            String::new()
        };
        if let Some((uid, count)) = targets.iter().max_by_key(|t| t.1) {
            let shield = self.unit(*uid).map_or(0, |u| num(u, "shield"));
            (
                format!(
                    "{group_label}敌方指向 ×{count}  →  {}",
                    self.entity(n, *uid)
                ),
                format!("盾 {}", number(shield)),
            )
        } else if group > 0 {
            (format!("预计敌方群攻 ×{group}"), "注意全队血量".into())
        } else if self.ai_cards.is_empty() {
            ("暂无敌方行动预告".into(), String::new())
        } else {
            (
                format!("敌方预备行动 {} 次", self.ai_cards.len()),
                "点击查看".into(),
            )
        }
    }
}

pub fn number(x: Id) -> String {
    let s = x.to_string();
    let mut out = String::new();
    for (i, ch) in s.char_indices() {
        if i != 0 && (s.len() - i) % 3 == 0 && !out.ends_with('-') {
            out.push(',')
        }
        out.push(ch);
    }
    out
}

pub fn profile_name(tag: i32) -> &'static str {
    match tag {
        105 => "燃烧",
        106 => "燃血",
        107 | 10701 => "中毒",
        110 => "额外行动",
        111 => "薪血",
        113 | 11301 | 11302 => "启示",
        115 => "位移",
        118 => "反击",
        119 => "追击",
        124 => "刺杀",
        125 => "子弹",
        131 | 13101 => "术具",
        11201 => "电能",
        31101..=31103 => "梁月",
        108 => "仪式",
        109 => "升阶",
        112 => "电能",
        114 => "余辉",
        132 => "洞知",
        _ => "通用",
    }
}
impl Plan {
    pub fn has_forecast(&self) -> bool {
        !self.won
            && self.survivors > 0
            && (self.next_precasts.is_some()
                || !self.next_moxie.is_empty()
                || !self.next_ultimates.is_empty()
                || self.next_damage.is_some())
    }

    /// Highlight the current action's owner first, then a newly available
    /// ultimate. All changes (including spent moxie) remain in the details.
    pub fn focus_change(&self, uid: Id) -> Option<&Moxie> {
        self.next_moxie
            .iter()
            .filter(|m| m.from != m.to)
            .max_by_key(|m| {
                (
                    m.uid == uid,
                    self.next_ultimates.contains(&m.uid),
                    m.to > m.from,
                    m.from.abs_diff(m.to),
                )
            })
    }

    pub fn remaining(&self, ap: i32, i: usize) -> (i32, i32) {
        let before = ap - self.steps.iter().take(i).map(|s| s.cost).sum::<i32>();
        (before, before - self.steps[i].cost)
    }
    pub fn label(&self, plans: &[Plan], i: usize, n: &Names) -> String {
        let unique = |key: fn(&Plan) -> i64| {
            plans.len() > 1
                && plans
                    .iter()
                    .enumerate()
                    .all(|(j, p)| j == i || key(p) < key(self))
        };
        if let Some(t) = self.tuning.first() {
            let moves = self
                .steps
                .iter()
                .filter(|s| s.move_to.is_some() && s.skill_id != 30000001)
                .count();
            if moves > 0 {
                return format!("调律＋移{moves}次");
            }
            return match t.skill_id {
                30010501 => "调律补牌",
                30010502 if self.tuning.len() > 1 => "删牌再补",
                30010502 => "删牌回能",
                30010201 => "调律升星",
                30010202 => "调律重抽",
                30010401 => "调律回激情",
                _ => "调律装置",
            }
            .into();
        }
        if self.steps.iter().any(|r| r.skill_id == 30000001) {
            return "万能牌升星".into();
        }
        let moves = self.steps.iter().filter(|a| a.move_to.is_some()).count();
        if self.preset == 10802 && !self.next_ultimates.is_empty() && moves > 0 {
            return format!("移{moves}次留大");
        }
        if moves > 1 {
            return format!("连续移牌 ×{moves}");
        }
        if self.metrics["impromptu"].is_object()
            && unique(|p| num(&p.metrics["impromptu"], "total"))
        {
            return "即兴倍率最高".into();
        }
        let label = match self.preset {
            10801 => "铺垫接仪式",
            10802 => "留大蓄力",
            11801 => "护盾反击",
            11802 => "主动进攻",
            11803 => "反制接仪式",
            113 => "启示点优先",
            11301 => "增加次数",
            11302 => "提高倍率",
            13101 => "术具配能",
            11201 => "电场循环",
            10701 => "毒队联动",
            31101 => "偏红区",
            31102 => "偏绿区",
            31103 => "双区平衡",
            _ => "",
        };
        if !label.is_empty() {
            return label.to_owned();
        }
        if self.preset > 0 {
            return format!("{}起手", profile_name(self.preset));
        }
        if num(&self.metrics["counter"], "triggered") > 0
            && unique(|p| num(&p.metrics["counter"], "damage"))
        {
            return "反击伤害最高".into();
        }
        if num(&self.metrics["ritual"], "casts") > 1
            && unique(|p| num(&p.metrics["ritual"], "casts"))
        {
            return "集中开大".into();
        }
        if self.link.is_some() && plans.iter().filter(|p| p.link.is_some()).count() == 1 {
            return "队友联动".into();
        }
        if self.won && plans.iter().filter(|p| p.won).count() == 1 {
            return "本轮取胜".into();
        }
        let print = self
            .steps
            .iter()
            .find(|step| step.choice_uid.is_some() && step.choice.is_some());
        if print.is_some()
            && !self.next_ultimates.is_empty()
            && unique(|p| p.next_ultimates.len() as i64)
        {
            return "印牌备大招".into();
        }
        if let Some(movement) = self.steps.iter().find(|step| step.move_to.is_some()) {
            return if self.next_ultimates.contains(&movement.uid) {
                "移牌备大招".into()
            } else if self
                .next_moxie
                .iter()
                .any(|m| m.uid == movement.uid && m.to > m.from)
            {
                "移牌攒激情".into()
            } else {
                format!("移牌 {}→{}", movement.index, movement.move_to.unwrap())
            };
        }
        if let Some(step) = print {
            return match step.choice.and_then(|id| n.skill.get(&id)) {
                Some((name, _, _)) if !name.is_empty() && name.chars().count() <= 5 => {
                    format!("印{name}")
                }
                _ => "印牌".into(),
            };
        }
        if !self.next_ultimates.is_empty() && unique(|p| p.next_ultimates.len() as i64) {
            return "备大招".into();
        }
        if self.next_precasts.is_some_and(|k| k > 0)
            && unique(|p| p.next_precasts.unwrap_or_default() as i64)
        {
            return "攒预备牌".into();
        }
        if self.next_damage.is_some()
            && plans.iter().all(|p| p.next_damage.is_some())
            && unique(|p| p.next_damage.unwrap_or_default())
        {
            return "下轮强攻".into();
        }
        if unique(|p| p.score) && self.score > 0 {
            return "本轮冲分".into();
        }
        if unique(|p| p.defeated as i64) && self.defeated > 0 {
            return "清敌".into();
        }
        if unique(|p| p.damage) {
            return "本轮强攻".into();
        }
        if unique(|p| p.survivors as i64) || unique(|p| -p.incoming) {
            return "稳守".into();
        }
        let first_kind = |p: &Plan| {
            n.skill
                .get(&p.steps[0].skill_id)
                .map(|a| a.2.as_str())
                .unwrap_or("")
        };
        let kind = first_kind(self);
        if plans.iter().filter(|p| first_kind(p) == kind).count() == 1 {
            match kind {
                "群盾" | "护盾" => return "先手护盾".into(),
                "治疗" => return "先手治疗".into(),
                "自身" | "增益" => return "先手增益".into(),
                "群攻" => return "群攻起手".into(),
                "减益" => return "先手减益".into(),
                _ => {}
            }
        }
        if i == 0 {
            return "首选".into();
        }
        format!("{} 号起手", self.steps[0].index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn solved_snapshot_is_matched_to_the_correct_decision() {
        let mut s = demo();
        s.decision = 1;
        s.event = "thinking".into();
        let pending = s.pending_key();
        s.event = "ready".into();
        s.seq += 1;
        assert!(s.completes(pending));
        s.fight_id += 1;
        assert!(!s.completes(pending));
        s.fight_id -= 1;
        s.decision += 1;
        assert!(!s.completes(pending));
    }
    #[test]
    fn bundled_data() {
        let n = names();
        let d = demo();
        assert_eq!(n.hero[&3139], "洛伦兹蝴蝶");
        assert!(!d.plans.is_empty());
        for p in &d.plans {
            let first = &p.steps[0];
            if p.tuning.is_empty() {
                assert_eq!(num(&d.cards()[first.index - 1], "skillId"), first.skill_id);
            } else {
                assert!(first.index <= p.hand_size.unwrap());
            }
            for i in 0..p.steps.len() {
                assert!(p.remaining(d.points(), i).1 >= 0)
            }
        }
        assert_eq!(number(1234567), "1,234,567");
    }
    #[test]
    fn stale_state_and_invalid_data_hide_previous_plan() {
        let path = std::env::temp_dir().join(format!("advisor-state-{}.json", std::process::id()));
        let mut feed = Feed::new(path.clone(), false);
        fs::write(&path, include_bytes!("../assets/demo.json")).unwrap();
        assert!(feed.poll(|_, _| true));
        assert!(!feed.poll(|_, _| true));
        assert!(feed.poll(|_, _| false));
        assert!(feed.snapshot.plans.is_empty());
        fs::write(&path, "{").unwrap();
        assert!(feed.poll(|_, _| true));
        assert_eq!(feed.status, Status::BadData);
        fs::remove_file(path).unwrap();
        assert!(feed.poll(|_, _| true));
        assert_eq!(feed.status, Status::NotFound);
    }
    #[test]
    fn live_refresh_writes_only_one_ticket_and_never_edits_the_hand() {
        let path = std::env::temp_dir().join(format!("advisor-click-{}.json", std::process::id()));
        let request = path.with_extension("json.refresh");
        let mut feed = Feed::new(path.clone(), false);
        let original = include_bytes!("../assets/demo.json");
        fs::write(&path, original).unwrap();
        assert!(feed.request_refresh().is_err());
        assert!(feed.poll(|_, _| true));
        assert!(feed.request_refresh().is_err());
        feed.snapshot.version = 4;
        feed.snapshot.pid = 432;
        feed.snapshot.decision = 7;
        feed.snapshot.fight_id = 627;
        feed.preview = true;
        assert!(feed.request_refresh().is_err());
        feed.preview = false;
        feed.request_refresh().unwrap();
        assert_eq!(fs::read_to_string(&request).unwrap(), "432 627 7");
        feed.snapshot.decision = 8;
        feed.request_refresh().unwrap();
        assert_eq!(fs::read_to_string(&request).unwrap(), "432 627 8");
        assert_eq!(&fs::read(&path).unwrap()[..], original);
        fs::remove_file(request).unwrap();
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn reject_invalid_moves() {
        let mut v: Value = serde_json::from_slice(include_bytes!("../assets/demo.json")).unwrap();
        let size = v["plans"].as_array().unwrap().len();
        let index = v["plans"][0]["steps"][0]["index"].as_u64().unwrap();
        for to in [0, index, 9999] {
            v["plans"][0]["steps"][0]["moveTo"] = to.into();
            assert_eq!(
                parse(v.to_string().as_bytes()).unwrap().plans.len(),
                size - 1
            );
        }
    }
    #[test]
    fn reject_bad_step_and_non_decision() {
        let mut v: Value = serde_json::from_slice(include_bytes!("../assets/demo.json")).unwrap();
        v["event"] = "thinking".into();
        assert!(parse(v.to_string().as_bytes()).unwrap().plans.is_empty());
        v["event"] = "ready".into();
        let original = v["plans"].as_array().unwrap().len();
        v["plans"][0]["steps"][0]["index"] = 0.into();
        assert_eq!(
            parse(v.to_string().as_bytes()).unwrap().plans.len(),
            original - 1
        );
    }
}
