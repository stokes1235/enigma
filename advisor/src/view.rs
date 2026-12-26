//! Logical-pixel display list. Both the Win32 painter and headless tests use this layout.
use crate::model::*;
use serde_json::Value;
use std::time::{Duration, Instant};

pub const W: i32 = 440;
const PAPER: u32 = 0xfaf8f1;
const BOX: u32 = 0xf0ede3;
const INK: u32 = 0x202f2b;
const MUTED: u32 = 0x59685f;
const TEAL: u32 = 0x1c5045;
const LEAF: u32 = 0x146553;
const MINT: u32 = 0xddefe5;
const ALERT: u32 = 0xf6e9dc;
const RED: u32 = 0x8e4425;
const GOLD: u32 = 0xf6db98;
const LINE: u32 = 0xd8d7cb;
const WHITE: u32 = 0xfffdf5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Close,
    Minimize,
    Pin,
    Small,
    Demo,
    Refresh,
    Sample(usize),
    Back,
    Side(bool),
    Cards,
    Outlook,
    Cycle,
    Profiles,
    Compare,
    Samples,
    Detail(bool, usize),
    Plan(usize),
    Step(usize),
    Prev,
    Next,
    Page(isize),
}
#[derive(Clone, Copy, PartialEq, Default)]
enum Panel {
    #[default]
    Play,
    Side(bool),
    Cards,
    Outlook,
    Cycle,
    Profiles,
    Compare,
    Samples,
    Detail(bool, usize),
}
#[derive(Clone, Copy)]
pub struct Rect(pub i32, pub i32, pub i32, pub i32);
impl Rect {
    pub fn has(self, x: i32, y: i32) -> bool {
        x >= self.0 && y >= self.1 && x < self.0 + self.2 && y < self.1 + self.3
    }
}
#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}
pub enum Mark {
    Fill(Rect, u32),
    Text(Rect, String, i32, u32, bool, Align),
}
#[derive(Default)]
pub struct Scene {
    pub height: i32,
    pub marks: Vec<Mark>,
    pub actions: Vec<(Rect, Act)>,
}
impl Scene {
    pub fn at(&self, x: i32, y: i32) -> Option<Act> {
        self.actions
            .iter()
            .rev()
            .find_map(|(r, a)| r.has(x, y).then_some(*a))
    }
    fn fill(&mut self, r: Rect, c: u32) {
        self.marks.push(Mark::Fill(r, c))
    }
    fn hit(&mut self, r: Rect, a: Act) {
        self.actions.push((r, a))
    }
    fn text(&mut self, r: Rect, s: impl Into<String>, size: i32, c: u32, bold: bool, align: Align) {
        let text = s.into();
        if !text.is_empty() {
            self.marks.push(Mark::Text(r, text, size, c, bold, align))
        }
    }
    fn label(&mut self, r: Rect, s: impl Into<String>, size: i32, c: u32) {
        self.text(r, s, size, c, false, Align::Left)
    }
    fn btn(&mut self, r: Rect, s: impl Into<String>, a: Act, active: bool) {
        self.fill(r, if active { TEAL } else { BOX });
        self.text(
            r,
            s,
            14,
            if active { WHITE } else { INK },
            active,
            Align::Center,
        );
        self.hit(r, a);
    }
    fn rule(&mut self, y: i32) {
        self.fill(Rect(16, y, W - 32, 1), LINE)
    }
}
#[derive(Default, Clone, Copy)]
enum Refresh {
    #[default]
    Idle,
    Waiting(Instant, u32, Id, u32, u64),
    Received(Instant),
    Failed,
}

#[derive(Default)]
pub struct Ui {
    refresh: Refresh,
    pub pin: bool,
    pub small: bool,
    pub demo: bool,
    pub sample: usize,
    pinned: Option<Plan>,
    panel: Panel,
    plan: usize,
    step: usize,
    page: usize,
}
impl Ui {
    pub fn reset(&mut self) {
        self.pinned = None;
        self.plan = 0;
        self.step = 0;
        self.page = 0;
        self.panel = Panel::Play;
    }
    pub fn start_refresh(&mut self, s: &Snapshot, sent: bool) {
        self.reset();
        self.refresh = if sent {
            Refresh::Waiting(Instant::now(), s.pid, s.fight_id, s.round, s.decision)
        } else {
            Refresh::Failed
        };
    }

    pub fn tick(&mut self) -> bool {
        self.refresh = match self.refresh {
            Refresh::Waiting(t, ..) if t.elapsed() > Duration::from_secs(3) => Refresh::Failed,
            Refresh::Received(t) if t.elapsed() > Duration::from_secs(1) => Refresh::Idle,
            _ => return false,
        };
        true
    }

    pub fn new_board(&mut self, s: &Snapshot) {
        self.refresh = match self.refresh {
            Refresh::Waiting(_, pid, id, round, old)
                if (pid, id, round) == (s.pid, s.fight_id, s.round) && s.can_refresh() =>
            {
                if old == s.decision {
                    self.refresh
                } else {
                    Refresh::Received(Instant::now())
                }
            }
            _ => Refresh::Idle,
        };
        // An actual battle always takes priority over the built-in example.
        if s.round > 0 && !matches!(s.event.as_str(), "waiting" | "ended") {
            self.demo = false;
        }
        self.reset()
    }
    // Never silently change a line the player has started following while
    // the solver is filling the remaining tabs for this same decision.
    pub fn update(&mut self, s: &mut Snapshot, key: Option<(u32, Id, u32, u64)>) {
        if self.demo || !s.completes(key) {
            self.new_board(s);
            return;
        }
        if s.plans.is_empty() {
            self.reset();
            return;
        }
        if let Some(selected) = self.pinned.as_ref() {
            let at = self.plan.min(s.plans.len() - 1);
            if let Some(index) = s
                .plans
                .iter()
                .position(|p| p.steps == selected.steps && p.tuning == selected.tuning)
            {
                let plan = s.plans.remove(index);
                s.plans.insert(at, plan);
            } else {
                s.plans.insert(at, selected.clone());
            }
            s.plans.truncate(3);
            self.plan = at;
        }
        self.plan = self.plan.min(s.plans.len() - 1);
        self.step = self.step.min(s.plans[self.plan].steps.len() - 1);
    }
    fn pages(&self, s: &Snapshot) -> usize {
        match self.panel {
            Panel::Compare => compare_topics(s).len(),
            Panel::Cards => s.cards().len().div_ceil(14),
            Panel::Side(side) => s.side(side).len().div_ceil(4),
            Panel::Detail(side, index) => s
                .side(side)
                .get(index)
                .map(|unit| {
                    (list(unit, "buffs").len() + list(unit, "passiveSkillIds").len()).div_ceil(10)
                })
                .unwrap_or(0),
            _ => 0,
        }
        .max(1)
    }
    pub fn apply(&mut self, a: Act, s: &Snapshot) {
        if matches!(self.refresh, Refresh::Waiting(..)) && !matches!(a, Act::Pin | Act::Small) {
            return;
        }
        let steps = s.plans.get(self.plan).map_or(0, |p| p.steps.len());
        if matches!(s.event.as_str(), "first" | "comparing")
            && matches!(
                a,
                Act::Plan(_) | Act::Step(_) | Act::Next | Act::Outlook | Act::Cycle
            )
        {
            let chosen = if let Act::Plan(i) = a { i } else { self.plan };
            if let Some(plan) = s.plans.get(chosen) {
                self.pinned = Some(plan.clone())
            }
            if s.event == "first" && a == Act::Plan(0) {
                return;
            }
        }
        if s.plans.get(self.plan).is_some_and(|p| !p.tuning.is_empty())
            && matches!(a, Act::Next | Act::Prev | Act::Step(_))
        {
            return;
        }
        match a {
            Act::Pin => self.pin = !self.pin,
            Act::Small => {
                self.small = !self.small;
                self.panel = Panel::Play;
                self.page = 0
            }
            Act::Demo => {
                self.demo = !self.demo;
                self.reset()
            }
            Act::Side(side) => {
                self.page = 0;
                self.panel = if self.panel == Panel::Side(side) {
                    Panel::Play
                } else {
                    Panel::Side(side)
                }
            }
            Act::Cards => {
                self.page = 0;
                self.panel = if self.panel == Panel::Cards {
                    Panel::Play
                } else {
                    Panel::Cards
                }
            }
            Act::Compare => {
                self.page = 0;
                self.small = false;
                self.panel = Panel::Compare;
            }
            Act::Samples => {
                self.page = 0;
                self.small = false;
                self.panel = Panel::Samples;
            }
            Act::Sample(i) => {
                if self.demo && i < SAMPLE_NAMES.len() {
                    self.sample = i;
                    self.reset()
                }
            }
            Act::Profiles => {
                self.panel = Panel::Profiles;
                self.page = 0;
                self.small = false;
            }
            Act::Cycle => {
                self.page = 0;
                self.panel = Panel::Cycle;
                self.small = false;
            }
            Act::Outlook => {
                self.page = 0;
                self.panel = Panel::Outlook;
            }
            Act::Detail(side, i) => {
                self.page = 0;
                self.panel = Panel::Detail(side, i)
            }
            Act::Back => {
                if let Panel::Detail(side, i) = self.panel {
                    self.panel = Panel::Side(side);
                    self.page = i / 4
                } else {
                    self.panel = Panel::Play;
                    self.page = 0
                }
            }
            Act::Page(diff) => {
                self.page = self.page.saturating_add_signed(diff).min(self.pages(s) - 1)
            }
            Act::Plan(i) if i < s.plans.len() => {
                if s.event == "ready" && self.plan != i {
                    self.pinned = None;
                }
                self.plan = i;
                self.step = 0;
                if self.panel == Panel::Compare {
                    self.panel = Panel::Play;
                    self.page = 0;
                }
            }
            Act::Step(i) if i < steps => self.step = i,
            Act::Prev => self.step = self.step.saturating_sub(1),
            Act::Next if steps > 0 => self.step = (self.step + 1) % steps,
            _ => {}
        }
    }
    pub fn render(&self, s: &Snapshot, n: &Names, state: Status, preview: bool) -> Scene {
        let full = s.round > 0 && !matches!(s.event.as_str(), "ended" | "waiting");
        let small = full && self.small;
        let forecast = s.plans.iter().any(Plan::has_forecast);
        let h = if !full {
            276
        } else if small {
            if forecast { 299 } else { 269 }
        } else {
            604
        };
        let mut g = Scene {
            height: h,
            ..Default::default()
        };
        g.fill(Rect(0, 0, W, h), LINE);
        g.fill(Rect(1, 1, W - 2, h - 2), PAPER);
        g.fill(Rect(0, 0, W, 44), TEAL);
        for (x, y) in [(15, 14), (20, 11)] {
            g.fill(Rect(x, y, 15, 20), GOLD);
            g.fill(Rect(x + 1, y + 1, 13, 18), TEAL)
        }
        g.text(Rect(20, 11, 15, 20), "◆", 10, GOLD, false, Align::Center);
        g.text(
            Rect(45, 0, 106, 44),
            "战术手札",
            18,
            WHITE,
            true,
            Align::Left,
        );
        if !full {
            g.label(Rect(132, 1, 50, 44), "1999", 13, GOLD);
        }
        let mut head = |x, w, label: &str, a: Act, on: bool| {
            let r = Rect(x, 3, w, 38);
            if on {
                g.fill(Rect(x + 3, 9, w - 6, 26), 0x38665a)
            }
            g.text(
                r,
                label,
                if w < 46 { 18 } else { 13 },
                if on { GOLD } else { WHITE },
                false,
                Align::Center,
            );
            g.hit(r, a)
        };
        let live = !self.demo && !preview && state == Status::Connected && s.can_refresh();
        let waiting = live && matches!(self.refresh, Refresh::Waiting(..));
        if full {
            if !waiting && !s.plans.is_empty() {
                head(126, 52, "对比", Act::Compare, self.panel == Panel::Compare)
            }
            if !waiting {
                let primary = profile_name(s.profiles.first().map_or(0, |v| v.0));
                head(
                    178,
                    55,
                    if s.plans.iter().any(|p| p.metrics["liang"].is_object()) {
                        "梁月"
                    } else if primary == "额外行动" {
                        "额外"
                    } else {
                        primary
                    },
                    Act::Profiles,
                    !s.profiles.is_empty(),
                );
            }
        }
        head(233, 59, "置顶", Act::Pin, self.pin);
        if full {
            head(
                294,
                58,
                if small { "展开" } else { "精简" },
                Act::Small,
                small,
            )
        }
        head(355, 40, "−", Act::Minimize, false);
        head(396, 43, "×", Act::Close, false);
        if !full {
            let (title, msg, hint) = match state {
                Status::Stopped => (
                    "服务已关闭",
                    "上次战局已清空。",
                    "重新启动配套服务后会自动连接。",
                ),
                Status::NotFound => (
                    "等待连接游戏服务",
                    "请将小窗与配套的 gameserver.exe 放在同一目录，",
                    "再用原启动器启动游戏。",
                ),
                Status::BadData => (
                    "等待有效战局",
                    "状态文件暂时不可读，正在自动重试。",
                    "请确认小窗与服务端来自同一更新包。",
                ),
                Status::Connected if s.event == "ended" => (
                    "本场战斗已结束",
                    "已清空本场的手牌和建议。",
                    "进入下一场战斗时将自动刷新。",
                ),
                _ => (
                    "已连接，等待开战",
                    "进入战斗后会显示敌方动向和出牌建议。",
                    "游戏中选好一张牌后，在这里手动切到下一步。",
                ),
            };
            g.text(Rect(23, 64, 390, 37), title, 20, TEAL, true, Align::Left);
            g.label(Rect(24, 111, 398, 24), msg, 14, INK);
            g.label(Rect(24, 138, 398, 24), hint, 14, MUTED);
            g.rule(186);
            g.label(Rect(23, 206, 236, 42), "本地读取  ·  不自动出牌", 13, MUTED);
            g.btn(Rect(276, 207, 142, 39), "体验示例战局", Act::Demo, true);
            return g;
        }
        g.text(
            Rect(17, 48, 104, 39),
            format!("第 {:02} 回合", s.round),
            18,
            INK,
            true,
            Align::Left,
        );
        let flag = Rect(122, 53, 85, 30);
        if live {
            match self.refresh {
                Refresh::Idle => g.btn(flag, "刷新建议", Act::Refresh, true),
                Refresh::Failed => g.btn(flag, "重试刷新", Act::Refresh, true),
                Refresh::Waiting(..) | Refresh::Received(_) => {
                    g.fill(flag, MINT);
                    g.text(
                        flag,
                        if waiting { "刷新中…" } else { "已刷新" },
                        14,
                        LEAF,
                        true,
                        Align::Center,
                    );
                }
            }
            if waiting {
                let y = if small { 112 } else { 218 };
                g.text(
                    Rect(16, y, 408, 37),
                    "正在重新生成建议",
                    18,
                    TEAL,
                    true,
                    Align::Center,
                );
                g.text(
                    Rect(16, y + 39, 408, 28),
                    "等待服务端确认最新手牌",
                    14,
                    MUTED,
                    false,
                    Align::Center,
                );
                return g;
            }
        } else {
            let label = if self.demo {
                "切换示例"
            } else if preview {
                "文件预览"
            } else {
                "实时战局"
            };
            g.fill(flag, if self.demo || preview { ALERT } else { MINT });
            g.text(
                flag,
                label,
                13,
                if self.demo || preview { RED } else { LEAF },
                false,
                Align::Center,
            );
            if self.demo {
                g.hit(flag, Act::Samples)
            }
        }
        let current = s.plans.get(self.plan);
        if !small && self.panel == Panel::Play {
            if let Some(p) = current.filter(|v| !v.cycle.is_empty()) {
                g.btn(
                    Rect(211, 53, 87, 30),
                    format!("{} 轮循环 ›", p.cycle.len() + 1),
                    Act::Cycle,
                    false,
                );
            } else if s.event == "comparing" {
                g.label(Rect(211, 53, 86, 30), "推演循环中", 13, LEAF);
            }
        }
        let ap = if self.panel == Panel::Play {
            s.plans
                .get(self.plan)
                .filter(|p| self.step < p.steps.len())
                .map(|p| {
                    if let Some(t) = p.tuning.first() {
                        return format!("调律 {} → {}", t.before, t.after);
                    }
                    let (b, a) = p.remaining(s.points(), self.step);
                    if !small && (!p.cycle.is_empty() || s.event == "comparing") && b == a {
                        return format!("行动点 {b} · 免费");
                    }
                    format!("行动点  {b} → {a}{}", if b == a { "   免消耗" } else { "" })
                })
        } else {
            None
        };
        g.text(
            if !small
                && self.panel == Panel::Play
                && (current.is_some_and(|p| !p.cycle.is_empty()) || s.event == "comparing")
            {
                Rect(300, 48, 121, 39)
            } else {
                Rect(210, 48, 211, 39)
            },
            ap.unwrap_or_else(|| format!("回合初始  {} 行动点", s.points())),
            14,
            LEAF,
            true,
            Align::Right,
        );
        if !small {
            for (i, (title, count, a, on)) in [
                (
                    "敌方",
                    s.side(true).len(),
                    Act::Side(true),
                    matches!(self.panel, Panel::Side(true) | Panel::Detail(true, _)),
                ),
                (
                    "我方",
                    s.side(false).len(),
                    Act::Side(false),
                    matches!(self.panel, Panel::Side(false) | Panel::Detail(false, _)),
                ),
                (
                    "手牌",
                    s.cards().len(),
                    Act::Cards,
                    self.panel == Panel::Cards,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                g.btn(
                    Rect(16 + 137 * i as i32, 89, 134, 36),
                    format!("{title}   {count}  {}", if on { "–" } else { "+" }),
                    a,
                    on,
                )
            }
        }
        match self.panel {
            Panel::Play => self.plays(&mut g, s, n, small),
            _ => self.inspect(&mut g, s, n),
        }
        g
    }
    fn plays(&self, g: &mut Scene, s: &Snapshot, n: &Names, small: bool) {
        if !small {
            let (warning, guard) = if matches!(self.refresh, Refresh::Failed) {
                (
                    "刷新失败，请核对手牌后重试".to_owned(),
                    "仍为旧建议".to_owned(),
                )
            } else {
                s.alert(n)
            };
            let banner = Rect(16, 135, 408, 35);
            g.fill(banner, ALERT);
            g.hit(banner, Act::Side(true));
            g.label(Rect(26, 135, 275, 35), warning, 14, RED);
            g.text(Rect(300, 135, 114, 35), guard, 13, RED, true, Align::Right)
        }
        if s.event == "qte" {
            let a = &s.qte_action;
            let info = &s.teams["attacker"]["qteInfo"];
            let points = list(info, "type").len();
            let title = if a["enter"] == true {
                "进入弱点洞穿".into()
            } else {
                let who = s.entity(n, num(a, "uid"));
                let target = s.entity(n, num(a, "target"));
                format!(
                    "{} · {} → {target}",
                    who,
                    if num(info, "status") == 2 {
                        "终结技"
                    } else {
                        "洞知技能"
                    }
                )
            };
            let y = if small { 94 } else { 216 };
            g.fill(Rect(16, y, 408, 109), MINT);
            g.label(
                Rect(28, y + 7, 380, 29),
                format!("洞知点 {points}    ·    弱点洞穿"),
                14,
                LEAF,
            );
            g.text(
                Rect(28, y + 35, 385, 39),
                title,
                17,
                TEAL,
                true,
                Align::Left,
            );
            g.label(
                Rect(28, y + 73, 380, 26),
                "在游戏内执行，下一步会随战局自动更新。",
                13,
                INK,
            );
            return;
        }
        let Some(p) = s.plans.get(self.plan) else {
            let (title, sub) = match s.event.as_str() {
                "thinking" => ("正在推演本回合…", "同步手牌并比较不同出牌顺序"),
                "paused" => ("特殊阶段，暂停推荐", "完成 QTE 后将自动更新"),
                _ => ("本回合暂无可验证的牌序", "可查看双方状态与手牌，请自行出牌"),
            };
            let y = if small { 116 } else { 301 };
            g.text(Rect(14, y, 412, 36), title, 18, TEAL, true, Align::Center);
            g.text(
                Rect(14, y + 42, 412, 32),
                sub,
                14,
                MUTED,
                false,
                Align::Center,
            );
            return;
        };
        let y = if small { 87 } else { 178 };
        let tw = 408 / s.plans.len() as i32;
        for (i, plan) in s.plans.iter().enumerate() {
            let on = i == self.plan;
            let r = Rect(16 + tw * i as i32, y, tw, 37);
            let title = if s.event == "first" {
                if self.pinned.is_some() {
                    "已固定牌序  ·  继续比较中".to_owned()
                } else {
                    "先行建议  ·  点击固定这套牌序".to_owned()
                }
            } else if i == self.plan && self.pinned.is_some() {
                format!("{}  已固定", ["A", "B", "C"][i])
            } else {
                format!("{}  {}", ["A", "B", "C"][i], plan.label(&s.plans, i, n))
            };
            g.hit(r, Act::Plan(i));
            g.text(
                r,
                title,
                15,
                if on { LEAF } else { MUTED },
                on,
                Align::Center,
            );
            g.fill(
                Rect(r.0, y + 35, tw, if on { 3 } else { 1 }),
                if on { LEAF } else { LINE },
            )
        }
        let row = &p.steps[self.step];
        if !p.tuning.is_empty() && small {
            tuning_panel(g, s, p, n, true);
            return;
        }
        let who = if row.skill_id == 30000001 {
            "万能牌".into()
        } else {
            s.entity(n, row.uid)
        };
        let spell = if row.skill_id == 30000001 {
            format!("合成 · {}", s.entity(n, row.target))
        } else {
            s.spell(n, row.uid, row.skill_id)
        };
        let target = s.target(n, row);
        let move_text = row.move_to.map(|to| format!("移牌  {} → {to}", row.index));
        let pick = move_text
            .clone()
            .unwrap_or_else(|| format!("第 {} 张", row.index));
        let cost = if row.cost == 0 {
            "免行动点".into()
        } else {
            format!("消耗 {} 行动点", row.cost)
        };
        if small {
            g.fill(Rect(16, 134, 408, 37), MINT);
            g.text(
                Rect(26, 134, 388, 37),
                format!("{pick}   {who} · {spell}"),
                15,
                TEAL,
                true,
                Align::Left,
            );
            let detail = if row.move_to.is_some() {
                format!("{target}   ·   {cost}")
            } else {
                format!("→ {target}")
            };
            g.label(Rect(20, 173, 399, 29), detail, 14, INK);
            if p.has_forecast() {
                g.label(
                    Rect(20, 201, 399, 28),
                    format!("下轮   {}", forecast_summary(s, p, n, row.uid)),
                    13,
                    LEAF,
                );
            }
        } else {
            let outcome = if p.won {
                "本轮胜利".into()
            } else if p.score > 0 {
                format!("得分 +{}", number(p.score))
            } else if p.defeated > 0 {
                format!("击败 {} 人", p.defeated)
            } else {
                format!("我方存活 {} 人", p.survivors)
            };
            g.text(
                Rect(17, 222, 241, 26),
                format!("本轮预计伤害  {}", number(p.damage)),
                16,
                TEAL,
                true,
                Align::Left,
            );
            g.text(
                Rect(259, 222, 163, 26),
                outcome,
                14,
                INK,
                false,
                Align::Right,
            );
            let hint = if let Some(other) = s.plans.get(if self.plan == 0 { 1 } else { 0 }) {
                if p.survivors > other.survivors {
                    format!("多存活 {} 人", p.survivors - other.survivors)
                } else if p.survivors < other.survivors {
                    format!("少存活 {} 人", other.survivors - p.survivors)
                } else if let Some(delta) = forecast_delta(p, other) {
                    delta
                } else if p.incoming < other.incoming {
                    format!("少承伤 {}", number(other.incoming - p.incoming))
                } else if p.damage > other.damage {
                    format!("多造成 {} 伤害", number(p.damage - other.damage))
                } else if p.damage < other.damage {
                    format!("少造成 {} 伤害", number(other.damage - p.damage))
                } else {
                    "伤害相同".into()
                }
            } else {
                if s.event == "first" {
                    "正在比较其他方案".into()
                } else {
                    "本轮仅有一套建议".into()
                }
            };
            let cmp = if s.plans.len() > 1 {
                if self.plan == 0 { "比 B " } else { "比 A " }
            } else {
                ""
            };
            let forecast = p.has_forecast();
            let page = if forecast { 5 } else { 6 };
            let start = self.step / page * page;
            let show_reason = p.steps.len() - start < page && p.tuning.is_empty();
            g.label(
                Rect(17, 247, 406, 25),
                metric_summary(&p.metrics)
                    .or_else(|| {
                        if show_reason {
                            None
                        } else {
                            link_summary(s, p, n)
                        }
                    })
                    .unwrap_or_else(|| {
                        format!("预计承伤 {}（含盾）  ·  {cmp}{hint}", number(p.incoming))
                    }),
                13,
                MUTED,
            );
            let (header, row_h) = if forecast {
                let banner = Rect(16, 274, 408, 50);
                g.fill(banner, MINT);
                g.hit(banner, Act::Outlook);
                g.text(
                    Rect(24, 275, 324, 23),
                    format!("下轮   {}", forecast_summary(s, p, n, row.uid)),
                    13,
                    TEAL,
                    true,
                    Align::Left,
                );
                g.text(
                    Rect(351, 275, 64, 22),
                    "详情  ›",
                    13,
                    LEAF,
                    false,
                    Align::Right,
                );
                let focus = if let Some(m) = p.focus_change(row.uid) {
                    format!("{} 激情 {} → {}", s.entity(n, m.uid), m.from, m.to)
                } else if !p.next_moxie.is_empty() {
                    "激情不变".into()
                } else {
                    String::new()
                };
                g.label(Rect(24, 298, 209, 24), focus, 13, INK);
                let damage = p
                    .next_damage
                    .map(|d| format!("下轮预估伤害  {}", number(d)))
                    .unwrap_or_else(|| "下轮伤害未试算".into());
                g.text(
                    Rect(232, 298, 183, 24),
                    damage,
                    13,
                    INK,
                    false,
                    Align::Right,
                );
                (330, 31)
            } else {
                (278, 33)
            };
            if !p.tuning.is_empty() {
                tuning_panel(g, s, p, n, false);
                return;
            }
            let heading_height = if forecast { 25 } else { 29 };
            g.fill(Rect(16, header, 408, heading_height), BOX);
            for (x, w, label) in [
                (24, 46, "牌位"),
                (72, 86, "角色"),
                (163, 136, "咒语"),
                (303, 115, "目标 / 操作"),
            ] {
                g.label(Rect(x, header, w, heading_height), label, 13, MUTED)
            }
            for (i, r) in p.steps.iter().enumerate().skip(start).take(page) {
                let y = header + heading_height + 1 + ((i - start) as i32) * row_h;
                let current = i == self.step;
                let c = if current {
                    TEAL
                } else if i < self.step {
                    MUTED
                } else {
                    INK
                };
                let rect = Rect(16, y, 408, row_h);
                g.hit(rect, Act::Step(i));
                if current {
                    g.fill(rect, MINT);
                    g.fill(Rect(16, y, 3, row_h), LEAF)
                } else {
                    g.rule(y + row_h - 1)
                }
                let pos = if i < self.step {
                    "✓".into()
                } else {
                    format!("{:02}", r.index)
                };
                for (x, w, text) in [
                    (
                        24,
                        44,
                        if let Some(region) = region_at(p, i) {
                            format!("{pos} {region}")
                        } else {
                            pos
                        },
                    ),
                    (
                        72,
                        87,
                        if r.skill_id == 30000001 {
                            "万能牌".into()
                        } else {
                            s.entity(n, r.uid)
                        },
                    ),
                    (
                        163,
                        137,
                        if r.skill_id == 30000001 {
                            format!("升星 · {}", s.entity(n, r.target))
                        } else {
                            s.spell(n, r.uid, r.skill_id)
                        },
                    ),
                    (
                        303,
                        117,
                        if let Some(to) = r.move_to {
                            if r.skill_id == 30000001 {
                                format!("合至第 {to} 位")
                            } else {
                                format!("移牌 → {to} 位")
                            }
                        } else if let (Some(uid), Some(skill)) = (r.choice_uid, r.choice) {
                            format!("印 {}", s.spell(n, uid, skill))
                        } else {
                            s.target(n, r)
                        },
                    ),
                ] {
                    let color = if x == 24 && i >= self.step && region_at(p, i).is_some() {
                        match region_at(p, i) {
                            Some("红") => RED,
                            Some("绿") => LEAF,
                            _ => TEAL,
                        }
                    } else if x == 303 && r.move_to.is_some() && i >= self.step {
                        RED
                    } else {
                        c
                    };
                    g.text(Rect(x, y, w, row_h), text, 14, color, current, Align::Left)
                }
            }
            if show_reason {
                let line = rationale(s, p, n);
                let y = if forecast { 480 } else { 474 };
                g.fill(Rect(16, y, 408, 31), BOX);
                g.label(Rect(25, y, 392, 31), line, 13, MUTED);
            }
            let instruction = if let Some(action) = &move_text {
                format!("{action}    {who} · {spell}    {cost}")
            } else if row.choice_uid.is_some() && row.choice.is_some() {
                format!("{who}  →  {target}")
            } else {
                format!("{who} · {spell}    →    {target}")
            };
            g.label(Rect(17, 511, 408, 29), instruction, 14, TEAL);
        }
        let y = g.height - 52;
        g.rule(y - 6);
        g.label(
            Rect(17, y, 223, 38),
            format!(
                "第 {} / {} 步    {}",
                self.step + 1,
                p.steps.len(),
                move_text.unwrap_or_else(|| format!("选{pick}"))
            ),
            14,
            INK,
        );
        if self.step > 0 {
            g.btn(Rect(239, y, 82, 38), "上一步", Act::Prev, false)
        } else {
            g.text(
                Rect(239, y, 82, 38),
                "上一步",
                14,
                0x858b83,
                false,
                Align::Center,
            )
        }
        g.btn(
            Rect(330, y, 94, 38),
            if self.step + 1 == p.steps.len() {
                "回到开头"
            } else {
                "下一步"
            },
            Act::Next,
            true,
        )
    }

    fn inspect(&self, g: &mut Scene, s: &Snapshot, n: &Names) {
        match self.panel {
            Panel::Samples => {
                g.text(
                    Rect(18, 139, 400, 32),
                    "切换示例战局",
                    17,
                    TEAL,
                    true,
                    Align::Left,
                );
                g.label(
                    Rect(18, 173, 404, 26),
                    "固定测试手牌，点“对比”查看各方案的实算结果。",
                    13,
                    MUTED,
                );
                for (i, name) in SAMPLE_NAMES.iter().enumerate() {
                    g.btn(
                        Rect(
                            16 + (i % 2) as i32 * 207,
                            214 + (i / 2) as i32 * 54,
                            201,
                            45,
                        ),
                        *name,
                        Act::Sample(i),
                        i == self.sample,
                    );
                }
                g.btn(
                    Rect(223, 214 + (SAMPLE_NAMES.len() / 2) as i32 * 54, 201, 45),
                    "退出示例",
                    Act::Demo,
                    false,
                );
            }
            Panel::Compare => compare_panel(g, s, n, self.page, self.plan),
            Panel::Profiles => profiles_panel(g, s),
            Panel::Cycle => {
                if let Some(p) = s.plans.get(self.plan) {
                    cycle_panel(g, s, p, n, self.plan)
                }
            }
            Panel::Outlook => {
                if let Some(plan) = s.plans.get(self.plan) {
                    outlook(g, s, plan, n, self.plan);
                    if !plan.cycle.is_empty() {
                        g.btn(Rect(308, 552, 116, 38), "查看循环", Act::Cycle, false)
                    }
                }
            }
            Panel::Cards => {
                g.label(
                    Rect(17, 133, 402, 32),
                    match num(&s.hand, "extraMoveActions") {
                        -1 => "初始手牌   ·   本回合可免费移牌".into(),
                        0 => "初始手牌   ·   出牌和合牌后，牌位会变化".into(),
                        moves => format!("初始手牌   ·   额外移牌 {moves} 次"),
                    },
                    13,
                    MUTED,
                );
                for (i, c) in s.cards().iter().enumerate().skip(self.page * 14).take(14) {
                    let x = 16 + (i % 2) as i32 * 206;
                    let y = 170 + ((i % 14) / 2) as i32 * 52;
                    let uid = num(c, "uid");
                    let skill = num(c, "skillId");
                    let tag = if c["tempCard"] == true {
                        " · 临时"
                    } else if num(c, "status") != 0 {
                        " · 特殊"
                    } else {
                        ""
                    };
                    let kind = n.skill.get(&skill).map(|v| v.2.as_str()).unwrap_or("");
                    let first = self.step == 0
                        && s.plans
                            .get(self.plan)
                            .is_some_and(|p| p.tuning.is_empty() && p.steps[0].index == i + 1);
                    g.fill(Rect(x, y, 201, 48), if first { MINT } else { BOX });
                    if first {
                        g.fill(Rect(x, y, 3, 48), LEAF)
                    }
                    g.label(
                        Rect(x + 7, y + 1, 188, 22),
                        format!("{:02}   {}  {kind}{tag}", i + 1, s.entity(n, uid)),
                        12,
                        MUTED,
                    );
                    g.text(
                        Rect(x + 7, y + 21, 188, 25),
                        s.spell(n, uid, skill),
                        14,
                        TEAL,
                        true,
                        Align::Left,
                    );
                }
            }
            Panel::Side(side) => {
                let header = if side {
                    format!(
                        "关卡 {}   ·   敌方预备行动 {} 次",
                        s.battle_id,
                        s.ai_cards.len()
                    )
                } else {
                    format!(
                        "我方上阵 {} 人   ·   后备 {} 人",
                        s.side(false).len(),
                        list(&s.teams["attacker"], "reserve").len()
                    )
                };
                g.label(Rect(17, 133, 402, 32), header, 13, MUTED);
                for (i, u) in s.side(side).iter().enumerate().skip(self.page * 4).take(4) {
                    let y = 166 + (i % 4) as i32 * 93;
                    let uid = num(u, "uid");
                    let name = if side {
                        format!(
                            "{}  {}",
                            s.entity(n, uid),
                            n.monster
                                .get(&num(u, "modelId"))
                                .cloned()
                                .unwrap_or_else(|| num(u, "modelId").to_string())
                        )
                    } else {
                        format!("{}   {} 塑", s.entity(n, uid), num(u, "portraitLevel"))
                    };
                    g.hit(Rect(16, y, 408, 90), Act::Detail(side, i));
                    g.text(Rect(18, y, 304, 24), name, 15, TEAL, true, Align::Left);
                    g.text(
                        Rect(325, y, 96, 24),
                        "查看详情  ›",
                        13,
                        MUTED,
                        false,
                        Align::Right,
                    );
                    g.label(
                        Rect(18, y + 25, 404, 22),
                        format!(
                            "生命 {} / {}    盾 {}   激情 {}",
                            number(num(u, "hp")),
                            number(num(u, "maxHp")),
                            number(num(u, "shield")),
                            num(u, "moxie")
                        ),
                        13,
                        INK,
                    );
                    let line = if side {
                        let skills = s
                            .ai_cards
                            .iter()
                            .filter(|v| num(v, "uid") == uid)
                            .map(|v| {
                                let to = num(v, "targetUid");
                                let id = num(v, "skillId");
                                let spell = s.spell(n, uid, id);
                                if n.skill.get(&id).is_some_and(|v| v.2 == "群攻") {
                                    format!("{spell} · 群攻")
                                } else if to != 0 {
                                    format!("{spell} → {}", s.entity(n, to))
                                } else {
                                    spell
                                }
                            })
                            .collect::<Vec<_>>();
                        if skills.is_empty() {
                            "暂无行动预告".into()
                        } else {
                            skills.join("  /  ")
                        }
                    } else {
                        equipment(u, n)
                    };
                    g.label(
                        Rect(18, y + 45, 404, 21),
                        line,
                        13,
                        if side { RED } else { MUTED },
                    );
                    let status = buffs(u, n);
                    g.label(
                        Rect(18, y + 66, 404, 21),
                        if status.is_empty() {
                            "无已识别状态".into()
                        } else {
                            status.join("  ")
                        },
                        13,
                        MUTED,
                    );
                    g.rule(y + 89)
                }
            }
            Panel::Detail(side, i) => {
                let Some(u) = s.side(side).get(i) else {
                    g.btn(Rect(16, 552, 122, 38), "返回阵容", Act::Back, true);
                    return;
                };
                let uid = num(u, "uid");
                let model = num(u, "modelId");
                g.text(
                    Rect(18, 136, 405, 30),
                    format!(
                        "{}   {}  ·  ID {model}",
                        s.entity(n, uid),
                        if side {
                            n.monster.get(&model).cloned().unwrap_or_default()
                        } else {
                            equipment(u, n)
                        }
                    ),
                    15,
                    TEAL,
                    true,
                    Align::Left,
                );
                let attr = &u["attributes"];
                g.label(
                    Rect(18, 169, 406, 23),
                    format!(
                        "攻击 {}    现实防御 {}    精神防御 {}",
                        num(attr, "attack"),
                        num(attr, "defense"),
                        num(attr, "mdefense")
                    ),
                    14,
                    INK,
                );
                g.label(
                    Rect(18, 196, 406, 22),
                    format!(
                        "生命 {} / {}   护盾 {}    激情 {}",
                        number(num(u, "hp")),
                        number(num(u, "maxHp")),
                        number(num(u, "shield")),
                        num(u, "moxie")
                    ),
                    13,
                    INK,
                );
                g.label(
                    Rect(18, 223, 407, 22),
                    format!("大招   {}", s.spell(n, uid, num(u, "ultimateSkillId"))),
                    13,
                    TEAL,
                );
                g.rule(255);
                let effects = detail_lines(u, n);
                g.label(
                    Rect(18, 262, 400, 22),
                    "状态与被动  ·  层数和剩余回合以当前快照为准",
                    13,
                    MUTED,
                );
                for (j, title) in effects.iter().skip(self.page * 10).take(10).enumerate() {
                    g.label(Rect(18, 291 + 24 * j as i32, 404, 24), title, 14, INK)
                }
            }
            _ => {}
        }
        g.rule(546);
        g.btn(
            Rect(16, 552, 122, 38),
            if matches!(self.panel, Panel::Detail(..)) {
                "返回阵容"
            } else {
                "返回建议"
            },
            Act::Back,
            true,
        );
        let pages = self.pages(s);
        if pages > 1 {
            if self.page > 0 {
                g.btn(Rect(183, 552, 80, 38), "上一页", Act::Page(-1), false)
            }
            g.text(
                Rect(264, 552, 78, 38),
                format!("{} / {}", self.page + 1, pages),
                14,
                INK,
                false,
                Align::Center,
            );
            if self.page + 1 < pages {
                g.btn(Rect(343, 552, 81, 38), "下一页", Act::Page(1), false)
            }
        }
    }
}

fn compare_topics(s: &Snapshot) -> Vec<&'static str> {
    let mut topics: Vec<_> = [
        "liang",
        "impromptu",
        "device",
        "blood",
        "electric",
        "counter",
        "ritual",
    ]
    .into_iter()
    .filter(|&k| s.plans.iter().any(|p| !p.metrics[k].is_null()))
    .collect();
    if topics.is_empty() || s.plans.iter().any(|p| p.link.is_some()) {
        topics.push("links");
    }
    topics
}
fn percent(x: i64) -> String {
    if x % 10 == 0 {
        format!("{}%", x / 10)
    } else {
        format!("{:.1}%", x as f64 / 10.)
    }
}
fn half(x: i64) -> String {
    if x % 2 == 0 {
        format!("{}", x / 2)
    } else {
        format!("{:.1}", x as f64 / 2.)
    }
}
fn parts(v: &Value) -> (i64, i64) {
    let pair = |i: usize| v.get(i).and_then(Value::as_i64).unwrap_or_default();
    (pair(0), pair(1))
}
fn areas(v: &Value) -> (i64, i64, i64) {
    let mut count = [0; 4];
    for c in list(v, "colors") {
        if let Some(i) = c.as_u64().filter(|&k| k < 4) {
            count[i as usize] += 1
        }
    }
    (count[2], count[1], count[3])
}
fn region_at(p: &Plan, i: usize) -> Option<&'static str> {
    if p.steps.get(i)?.move_to.is_some() {
        return None;
    }
    let rank = p.steps[..i].iter().filter(|s| s.move_to.is_none()).count();
    match list(&p.metrics["liang"], "colors").get(rank)?.as_i64()? {
        1 => Some("绿"),
        2 => Some("红"),
        3 => Some("叠"),
        _ => None,
    }
}
fn claws(l: &Value) -> String {
    let v = list(l, "claws");
    if v.is_empty() {
        return "未触发".into();
    }
    let mut n = [0; 3];
    for c in v {
        if let Some(i) = c.as_u64().filter(|&k| k < 3) {
            n[i as usize] += 1
        }
    }
    ["红爪·虎", "绿爪·影", "平衡·疾"]
        .into_iter()
        .zip(n)
        .filter(|(_, k)| *k > 0)
        .map(|(name, k)| format!("{name}×{k}"))
        .collect::<Vec<_>>()
        .join("  ")
}
fn claw_steps(p: &Plan) -> String {
    let mut positions = Vec::new();
    for value in list(&p.metrics["liang"], "triggers") {
        let Some(k) = value
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .and_then(|n| n.checked_sub(1))
        else {
            continue;
        };
        if let Some((i, _)) = p
            .steps
            .iter()
            .enumerate()
            .filter(|(_, s)| s.move_to.is_none())
            .nth(k)
        {
            positions.push((i + 1).to_string());
        }
    }
    if positions.is_empty() {
        String::new()
    } else {
        format!("第{}步后 ", positions.join("、"))
    }
}
fn field_text(f: &Value) -> String {
    if num(f, "level") == 0 && num(f, "threshold") == 0 {
        return "未展开".into();
    }
    if num(f, "threshold") > 0 && num(f, "progress") >= num(f, "threshold") {
        return format!("{}级 累计{}", num(f, "level"), num(f, "progress"));
    }
    if num(f, "threshold") <= 0 {
        return format!("{}级", num(f, "level"));
    }
    format!(
        "{}级 {}/{}",
        num(f, "level"),
        num(f, "progress"),
        num(f, "threshold")
    )
}
fn metric_summary(m: &Value) -> Option<String> {
    let l = &m["liang"];
    if l.is_object() {
        let (red, green, both) = areas(l);
        return Some(format!(
            "梁月  红 {red}  绿 {green}  重叠 {both}    ·    {}",
            claws(l)
        ));
    }
    let i = &m["impromptu"];
    if i.is_object() {
        return Some(format!(
            "即兴  {} 点   {} × {} 次 = {}",
            num(i, "points"),
            percent(num(i, "rate")),
            num(i, "hits"),
            percent(num(i, "total"))
        ));
    }
    let d = &m["device"];
    if d.is_object() {
        return Some(format!(
            "术具  {} 能量  ·  {} 次  ·  余 {}   伤害 {}",
            num(d, "energy"),
            num(d, "casts"),
            num(d, "left"),
            number(num(d, "damage"))
        ));
    }
    if let [a, b, c] = list(m, "blood") {
        return Some(format!("薪血  起手 {a}   →   出招后 {b}   →   下轮 {c}"));
    }
    if let [a, _, c] = list(m, "electric") {
        return Some(format!(
            "电场  {}   →   下轮 {}",
            field_text(a),
            field_text(c)
        ));
    }
    let r = &m["ritual"];
    let c = &m["counter"];
    if r.is_object() && c.is_object() {
        return Some(format!(
            "仪式 {} 次  伤害 {}   ·   追加反击 {} 次  伤害 {}",
            num(r, "casts"),
            number(num(r, "damage")),
            num(c, "triggered"),
            number(num(c, "damage"))
        ));
    }
    if c.is_object() {
        return Some(format!(
            "敌攻 {} 次   ·   追加反击 {} 次  伤害 {}   ·   盾吸收 {}",
            num(c, "attacks"),
            num(c, "triggered"),
            number(num(c, "damage")),
            number(num(c, "absorbed"))
        ));
    }
    if r.is_object() {
        return Some(format!(
            "仪式 {} 次  伤害 {}   ·   耗激情 {}   ·   下轮可开 {} 人",
            num(r, "casts"),
            number(num(r, "damage")),
            num(r, "spent"),
            num(r, "ready")
        ));
    }
    None
}
fn link_summary(s: &Snapshot, p: &Plan, n: &Names) -> Option<String> {
    let (a, b, k) = p.link.as_ref()?;
    let first = p.steps.get(a.checked_sub(1)?)?;
    let second = p.steps.get(b.checked_sub(1)?)?;
    let how = match k.as_str() {
        "poison_convert" => "挂毒后转化",
        "poison_settle" => "挂毒后结算",
        "extra" => "增益接追击",
        "burn" => "叠燃烧再利用",
        "electric" => "供电后转化",
        "blood" => "先蓄后耗",
        "recover" => "耗血后回复",
        "device" => "供能接术具",
        "cover" => "护盾配合反击",
        "ritual" => "增益接大招",
        "expose" => "削弱后集火",
        "assassinate" => "攒点接刺杀",
        "inspire" => "积攒启示",
        _ => return None,
    };
    Some(format!(
        "{a} {} → {b} {}    ·    {how}",
        s.entity(n, first.uid),
        s.entity(n, second.uid)
    ))
}
fn compare_panel(g: &mut Scene, s: &Snapshot, n: &Names, page: usize, index: usize) {
    let topics = compare_topics(s);
    let topic = topics.get(page).copied().unwrap_or("links");
    let (title, sub) = match topic {
        "ritual" => (
            "仪式  ·  本轮爆发与下轮蓄力",
            "含辅助仪式。伤害只统计仪式本身，激情按实际扣除计算。",
        ),
        "counter" => (
            "反击  ·  敌方出手与追加反击",
            "反击合计含结算触发。盾吸收和掉血只统计敌方命中。",
        ),
        "liang" => (
            "梁月  ·  区域与额外行动",
            "重叠区红绿各算半点，门槛按当前状态计算。",
        ),
        "impromptu" => (
            "启示  ·  即兴咒语总倍率",
            "单次基础倍率 × 实际攻击次数，不含暴击与分裂伤害。",
        ),
        "device" => (
            "术具  ·  能量与伤害",
            "按实际扣能和余能比较，免费释放单独统计。",
        ),
        "blood" => (
            "薪血  ·  血池变化",
            "先看我方出招后，再看敌方行动与下轮发牌之后。",
        ),
        "electric" => (
            "电能  ·  电场循环",
            "每轮结算后核对等级和升级进度，更多回合见循环。",
        ),
        _ => (
            "队友联动与回合收益",
            "数字为步骤序号。联动以技能效果和选中目标为准。",
        ),
    };
    g.text(Rect(17, 133, 401, 30), title, 17, TEAL, true, Align::Left);
    g.label(Rect(17, 163, 405, 27), sub, 13, MUTED);
    for (j, p) in s.plans.iter().take(3).enumerate() {
        let y = 195 + 105 * j as i32;
        let active = j == index;
        g.fill(Rect(16, y, 408, 100), if active { MINT } else { BOX });
        if active {
            g.fill(Rect(16, y, 3, 100), LEAF);
        }
        let m = &p.metrics;
        let v = &m[topic];
        let mut primary = String::new();
        let details = match topic {
            "ritual" if v.is_object() => {
                primary = format!(
                    "仪式 {} 次   伤害 {}",
                    num(v, "casts"),
                    number(num(v, "damage"))
                );
                let follow = if p.won {
                    "战斗结束".to_owned()
                } else if let Some(r) = p
                    .cycle
                    .first()
                    .map(|t| &t.metrics["ritual"])
                    .filter(|v| v.is_object())
                {
                    format!("下轮预计放 {} 次", num(r, "casts"))
                } else {
                    "下轮未试算".to_owned()
                };
                format!(
                    "耗激情 {}    ·    下轮可开 {} 人    ·    {follow}",
                    num(v, "spent"),
                    num(v, "ready")
                )
            }
            "counter" if v.is_object() => {
                primary = format!(
                    "反击共 {} 次  伤害 {}",
                    num(v, "triggered"),
                    number(num(v, "damage"))
                );
                format!(
                    "预告 {} 次   出手 {} 次   盾吸收 {}   掉血 {}",
                    num(v, "forecast"),
                    num(v, "attacks"),
                    number(num(v, "absorbed")),
                    number(num(v, "lost"))
                )
            }
            "impromptu" if v.is_object() => {
                primary = format!("总倍率 {}", percent(num(v, "total")));
                format!(
                    "启示 {} 点    ·    单次 {}    ×    {} 次",
                    num(v, "points"),
                    percent(num(v, "rate")),
                    num(v, "hits")
                )
            }
            "device" if v.is_object() => {
                let exact = v["exact"] == true;
                let paid = num(v, "paid");
                let spent = num(v, "spent");
                let costs = list(v, "costs")
                    .iter()
                    .filter_map(|x| x.as_i64())
                    .filter(|&v| v > 0)
                    .collect::<Vec<_>>();
                let bill = if paid > 0 && costs.iter().all(|&c| c * paid == spent) {
                    format!("{}×{}={}", spent / paid, paid, spent)
                } else {
                    format!("消耗 {spent}")
                };
                primary = format!(
                    "{}  术具伤害 {}",
                    if exact { "用尽" } else { "" },
                    number(num(v, "damage"))
                );
                format!(
                    "能量 {}   {bill}   余 {}   释放 {} 次（免费 {}）",
                    num(v, "energy"),
                    num(v, "left"),
                    num(v, "casts"),
                    num(v, "casts") - paid
                )
            }
            "liang" if v.is_object() => {
                let (red, green, both) = areas(v);
                let (a, b) = parts(&v["initial"]);
                primary = if list(v, "claws").len() <= 1 {
                    format!("{}{}", claw_steps(p), claws(v))
                } else {
                    claws(v)
                };
                format!(
                    "起手红{} 绿{}   ·   打出红 {red}  绿 {green}  重叠 {both}   ·   门槛 {}",
                    half(a),
                    half(b),
                    num(v, "threshold")
                )
            }
            "blood" if v.is_array() => {
                primary = format!("出招后 {} 点", v[1]);
                format!(
                    "起手 {}      →      我方出招 {}      →      下轮 {}",
                    v[0], v[1], v[2]
                )
            }
            "electric" if v.is_array() => {
                primary = format!("下轮 {}", field_text(&v[2]));
                format!(
                    "起手 {}   ·   出招后 {}   ·   剩 {} 轮",
                    field_text(&v[0]),
                    field_text(&v[1]),
                    num(&v[2], "duration")
                )
            }
            "links" => {
                primary = if p.score > 0 {
                    format!("本轮得分 +{}", number(p.score))
                } else if p.won {
                    "本轮取胜".into()
                } else if let Some(next) = p.next_damage {
                    format!("下轮伤害 {}", number(next))
                } else if !p.next_ultimates.is_empty() {
                    format!("下轮可用大招 {} 张", p.next_ultimates.len())
                } else {
                    String::new()
                };
                link_summary(s, p, n).unwrap_or_else(|| rationale(s, p, n))
            }
            _ => "本轮未触发该机制".into(),
        };
        g.text(
            Rect(27, y + 5, 176, 29),
            format!("{}   {}", ["A", "B", "C"][j], p.label(&s.plans, j, n)),
            15,
            TEAL,
            true,
            Align::Left,
        );
        g.text(
            Rect(195, y + 5, 219, 29),
            primary,
            14,
            LEAF,
            true,
            Align::Right,
        );
        g.label(Rect(27, y + 35, 388, 28), details, 14, INK);
        let summary = if topic == "counter" && v.is_object() {
            let caption = if num(v, "proactive") > 0 {
                format!("主动反击牌 {} 张", num(v, "proactive"))
            } else {
                format!("存活 {} 人", p.survivors)
            };
            format!(
                "敌方出手时反击 {} 次   ·   整轮 {}   ·   {caption}",
                num(v, "during"),
                number(p.damage)
            )
        } else if topic == "ritual" && v.is_object() {
            let next = p
                .cycle
                .first()
                .map(|t| &t.metrics["ritual"])
                .filter(|v| v.is_object());
            if let Some(next) = next {
                format!(
                    "整轮伤害 {}   ·   两轮仪式合计 {}",
                    number(p.damage),
                    number(num(v, "damage").saturating_add(num(next, "damage")))
                )
            } else {
                format!(
                    "整轮伤害 {}   ·   存活 {} 人",
                    number(p.damage),
                    p.survivors
                )
            }
        } else if topic == "liang" && v.is_object() {
            let (a, b) = parts(&v["remaining"]);
            format!(
                "整轮 {}   ·   其中爪击 {}   ·   余红{}  绿{}",
                number(p.damage),
                number(num(v, "clawDamage")),
                half(a),
                half(b)
            )
        } else {
            format!(
                "伤害 {}   ·   承伤 {}   ·   存活 {} 人",
                number(p.damage),
                number(p.incoming),
                p.survivors
            )
        };
        g.label(Rect(27, y + 65, 391, 27), summary, 13, MUTED);
        g.hit(Rect(16, y, 408, 100), Act::Plan(j))
    }
    g.label(
        Rect(17, 513, 405, 27),
        if topics.len() > 1 {
            "点方案查看牌序，翻页比较其他机制。"
        } else {
            "点选方案即可查看完整牌序。"
        },
        13,
        MUTED,
    );
}

fn resource_name(tag: i32) -> &'static str {
    match tag {
        105 => "敌方燃烧",
        106 => "最低血量 %",
        107 => "敌方中毒",
        110 | 115 | 119 | 124 | 125 => "可用牌数",
        111 => "薪血点数",
        113 => "手牌启示点",
        118 => "敌方攻击预告",
        131 => "可启动术具",
        108 => "就绪人数",
        109 => "高星牌",
        112 => "电能层数",
        114 => "余辉",
        132 => "洞知点",
        _ => "资源",
    }
}

fn profiles_panel(g: &mut Scene, s: &Snapshot) {
    g.text(
        Rect(17, 134, 400, 32),
        "队伍体系与打法",
        17,
        TEAL,
        true,
        Align::Left,
    );
    g.label(
        Rect(17, 168, 403, 28),
        "按当前上阵角色和生效的狂想标签匹配，最多试两套。",
        13,
        MUTED,
    );
    if s.profiles.is_empty() {
        g.label(
            Rect(18, 219, 401, 27),
            "当前使用通用打法，比较输出、存活和下轮资源。",
            14,
            TEAL,
        );
    }
    for (i, &(tag, count, value)) in s.profiles.iter().take(2).enumerate() {
        let y = 205 + i as i32 * 125;
        g.fill(Rect(16, y, 408, 115), if i == 0 { MINT } else { BOX });
        g.text(
            Rect(26, y + 6, 220, 30),
            format!("{}   ·   {} 人匹配", profile_name(tag), count),
            16,
            TEAL,
            true,
            Align::Left,
        );
        g.text(
            Rect(233, y + 6, 176, 30),
            format!("{}  {}", resource_name(tag), value),
            14,
            LEAF,
            false,
            Align::Right,
        );
        let (first, second) = match tag {
            105 => (
                "优先叠加燃烧，再接能利用燃烧的攻击。",
                "按实际敌方状态比较伤害。",
            ),
            106 => (
                "优先考虑血量充足的角色，比较耗血与回复。",
                "低血量时降低主动耗血的优先级。",
            ),
            107 => (
                "拉莫纳、蓝手帕、笃笃骨、玛尔莎，艾吉奥可选。",
                "先挂毒，再在同一目标上转化或结算。",
            ),
            110 => (
                "先尝试铺设增益，再触发队友的额外行动。",
                "实际伤害和资源按引擎执行结果比较。",
            ),
            111 => (
                "比较先补薪血、再消耗及留到下轮的方案。",
                "点“对比”查看我方出招后与下轮开始时的点数。",
            ),
            113 => (
                "比较启示点较高、增加次数和提升倍率的路线。",
                "点“对比”查看即兴咒语实际次数与基础总倍率。",
            ),
            115 => ("尝试改变前后站位的咒语。", "按战斗中的实际目标与结算比较。"),
            118 => (
                "对照敌方预告和目标，比较先开反制、护盾或抢攻。",
                "点“对比”查看实际反击、吸收伤害和掉血量。",
            ),
            119 => (
                "优先考虑在追击前提供团队增益。",
                "点“对比”查看存在配合的角色与出牌步骤。",
            ),
            124 => (
                "尝试补充肾上腺素后再刺杀。",
                "资源与目标都按真实技能要求检查。",
            ),
            125 => (
                "尝试先分发子弹，再接子弹相关技能。",
                "比较实际伤害与保留资源的收益。",
            ),
            131 => (
                "按当前术具组的颜色和单次费用规划供能。",
                "优先比较高伤害、余能少的方案，免费次数单列。",
            ),
            114 => (
                "先叠余辉、选印牌模板，比较留大和当轮爆发。",
                "有底火振翼时，先打同一目标再结算记录。",
            ),
            132 => (
                "优先考虑补洞知点的技能，接近门槛时准备爆发。",
                "可进入弱点洞穿后，改为逐次建议技能和目标。",
            ),
            112 => (
                "比较先供电、再转化或用强化攻击的路线。",
                "这里统计在场角色的电能层数，场地等级也参与评价。",
            ),
            108 => (
                "比较先增益再集中开大，或攒激情留到下轮。",
                "点“对比”查看仪式伤害、实耗激情和下轮可开人数。",
            ),
            109 => (
                "尝试相邻合成或连续移牌，再使用高星牌。",
                "根据实际合成结果和剩余行动点检查收益。",
            ),
            _ => ("按实战手牌选择。", ""),
        };
        g.label(Rect(26, y + 40, 389, 30), first, 14, INK);
        g.label(Rect(26, y + 73, 389, 30), second, 13, MUTED);
    }
    g.label(
        Rect(17, 467, 404, 28),
        if s.plans.iter().any(|p| p.metrics["liang"].is_object()) {
            "梁月按动态牌位计点，红绿重叠时各得半点。"
        } else {
            "每条路线都要经过战斗试算。"
        },
        14,
        TEAL,
    );
    g.label(
        Rect(17, 497, 404, 28),
        "有更好选择时，通用牌序也能排在首位。",
        13,
        MUTED,
    );
}

fn tune_text(t: &Tune, s: &Snapshot, n: &Names) -> String {
    match t.skill_id {
        30010501 => format!("选{}，补两张技能牌", s.entity(n, t.target)),
        30010502 => t
            .removed
            .as_ref()
            .map(|r| {
                format!(
                    "删右侧 {} · {}",
                    s.entity(n, r.uid),
                    s.spell(n, r.uid, r.skill_id)
                )
            })
            .unwrap_or_else(|| "删除右侧普通牌".into()),
        30010201 => "生成一星万能牌".into(),
        30010202 => "保留星级，重抽手牌".into(),
        30010401 => "提高全队激情".into(),
        30010701 => format!("重抽第 {} 张装置牌", t.target),
        30010702 => "生成临时装置牌".into(),
        _ => format!("调律 #{}", t.skill_id),
    }
}

fn tuning_panel(g: &mut Scene, s: &Snapshot, p: &Plan, n: &Names, small: bool) {
    let first = &p.tuning[0];
    let prompt = tune_text(first, s, n);
    if small {
        g.fill(Rect(16, 134, 408, 44), MINT);
        g.text(
            Rect(24, 134, 393, 44),
            format!("先调律   {prompt}"),
            15,
            TEAL,
            true,
            Align::Left,
        );
        g.label(
            Rect(19, 183, 400, 28),
            "请在游戏内调律，手牌更新后再跟随新牌序。",
            14,
            INK,
        );
        g.btn(
            Rect(16, g.height - 51, 408, 36),
            "展开查看计划",
            Act::Small,
            false,
        );
        return;
    }
    g.fill(Rect(16, 333, 408, 32), BOX);
    g.text(
        Rect(26, 333, 281, 32),
        "调律操作  ·  请先执行第一项",
        14,
        TEAL,
        true,
        Align::Left,
    );
    g.text(
        Rect(310, 333, 102, 32),
        "调律值",
        13,
        MUTED,
        false,
        Align::Right,
    );
    for (i, t) in p.tuning.iter().enumerate() {
        let y = 367 + i as i32 * 39;
        if i == 0 {
            g.fill(Rect(16, y, 408, 37), MINT)
        }
        g.text(
            Rect(24, y, 302, 37),
            format!("{}  {}", i + 1, tune_text(t, s, n)),
            14,
            if i == 0 { LEAF } else { MUTED },
            i == 0,
            Align::Left,
        );
        g.text(
            Rect(330, y, 82, 37),
            format!("{} → {}", t.before, t.after),
            14,
            TEAL,
            false,
            Align::Right,
        );
    }
    let summary = if p.tuning.len() == 2 {
        "第二项是后续计划，请先等调律结果刷新。"
    } else {
        "手牌变化后会自动重新计算并显示牌位。"
    };
    g.label(Rect(20, 448, 400, 26), summary, 13, INK);
    let moves = p
        .steps
        .iter()
        .filter(|s| s.move_to.is_some() && s.skill_id != 30000001)
        .count();
    let text = if let Some(a) = p.steps.iter().find(|s| s.choice_uid.is_some()) {
        s.target(n, a)
    } else if moves > 0 {
        format!("移牌 {moves} 次，再按新牌列出牌")
    } else if p.steps[0].skill_id == 30000001 {
        format!("用万能牌给{}升星", s.entity(n, p.steps[0].target))
    } else {
        format!("{} 张牌可出", p.steps.len())
    };
    g.label(
        Rect(20, 476, 400, 29),
        format!("预计接法    {text}"),
        14,
        TEAL,
    );
    g.label(
        Rect(20, 509, 400, 27),
        "调律会改变牌位，暂不显示操作序号。",
        13,
        MUTED,
    );
    g.rule(546);
    g.label(Rect(18, 550, 265, 39), "等待游戏内调律", 15, LEAF);
    if !p.cycle.is_empty() {
        g.btn(Rect(302, 552, 122, 37), "查看循环", Act::Cycle, true)
    }
}

fn cycle_panel(g: &mut Scene, s: &Snapshot, p: &Plan, n: &Names, index: usize) {
    let count = 1 + p.cycle.len();
    let total = p
        .cycle
        .iter()
        .fold(p.damage, |a, b| a.saturating_add(b.damage));
    let score = p
        .cycle
        .iter()
        .fold(p.score, |a, b| a.saturating_add(b.score));
    let peak = p.cycle.iter().map(|t| t.damage).fold(p.damage, i64::max);
    g.text(
        Rect(17, 132, 405, 30),
        format!("方案 {}  ·  {count} 回合推演", ["A", "B", "C"][index]),
        16,
        TEAL,
        true,
        Align::Left,
    );
    g.label(
        Rect(17, 160, 405, 25),
        if score > 0 {
            format!("总伤害 {}    ·    总得分 +{}", number(total), number(score))
        } else {
            format!("总伤害 {}    ·    单轮最高 {}", number(total), number(peak))
        },
        14,
        INK,
    );
    let current = p
        .steps
        .iter()
        .filter(|a| a.move_to.is_none())
        .map(|a| ForecastSpell {
            uid: a.uid,
            skill_id: a.skill_id,
        })
        .collect::<Vec<_>>();
    let current = CycleTurn {
        sequence: current,
        link: p.link.clone(),
        metrics: p.metrics.clone(),
        resources: p.resources.clone(),
        damage: p.damage,
        score: p.score,
        tuning: p.tuning.clone(),
        ultimates: p.next_ultimates.clone(),
        power: p.power.unwrap_or_default(),
        moves: p.steps.iter().filter(|a| a.move_to.is_some()).count(),
        print: p.steps.iter().find_map(|a| a.choice_uid.and(a.choice)),
        won: p.won,
    };
    for (i, r) in std::iter::once(&current)
        .chain(&p.cycle)
        .take(4)
        .enumerate()
    {
        let y = 192 + 80 * (i as i32);
        let burst = r.damage == peak && peak > 0;
        g.fill(Rect(16, y, 408, 76), if burst { MINT } else { BOX });
        let phase = if r.won {
            "取胜"
        } else if burst {
            "爆发"
        } else if r.print.is_some() {
            "印牌"
        } else if r.moves >= 2 {
            "移牌"
        } else if !r.ultimates.is_empty() {
            "备大招"
        } else {
            "输出"
        };
        g.text(
            Rect(25, y, 193, 26),
            format!("第 {} 回合    {phase}", s.round.saturating_add(i as u32)),
            14,
            TEAL,
            true,
            Align::Left,
        );
        g.text(
            Rect(220, y, 194, 26),
            format!("伤害 {}", number(r.damage)),
            14,
            INK,
            false,
            Align::Right,
        );
        let mut actions = vec![];
        for a in &r.tuning {
            actions.push(match a.skill_id {
                30010501 => format!("调律选{}", s.entity(n, a.target)),
                30010502 => "删牌".into(),
                _ => tune_text(a, s, n),
            });
        }
        if r.moves > 0 {
            actions.push(format!("移牌×{}", r.moves))
        }
        if let Some(spell) = r.print {
            actions.push(format!("印{}", s.spell(n, 0, spell)))
        }
        let show_setup = (r.metrics["ritual"].is_object() || r.metrics["counter"].is_object())
            && r.print.is_none()
            && r.sequence.len() <= 4;
        let mut records = 0;
        for a in &r.sequence {
            if n.skill.get(&a.skill_id).is_some_and(|e| e.0 == "底火振翼") {
                records += 1
            }
            if s.unit(a.uid)
                .is_some_and(|u| num(u, "ultimateSkillId") == a.skill_id)
                && !(r.print.is_some()
                    && n.hero
                        .get(&s.unit(a.uid).map(|u| num(u, "modelId")).unwrap_or(0))
                        .is_some_and(|v| v == "洛伦兹蝴蝶"))
            {
                actions.push(format!("{}大招", s.entity(n, a.uid)));
            } else if show_setup && !n.skill.get(&a.skill_id).is_some_and(|e| e.0 == "底火振翼")
            {
                actions.push(s.spell(n, a.uid, a.skill_id));
            }
        }
        if records > 0 {
            actions.push(format!("底火振翼×{records}"))
        }
        if actions.is_empty() {
            actions.extend(
                r.sequence
                    .iter()
                    .take(3)
                    .map(|a| s.spell(n, a.uid, a.skill_id)),
            );
        }
        let mut line = actions.join(" → ");
        if line.chars().count() > 29 {
            line = line
                .replace("洛伦兹蝴蝶", "蝴蝶")
                .replace("调律选", "选")
                .replace("大招", "大")
                .replace(" → ", "→");
        }
        if line.chars().count() > 31 && actions.len() > 2 {
            line = format!(
                "{} → … → {}",
                actions[0],
                actions[1..]
                    .join("→")
                    .replace("大招", "大")
                    .replace("洛伦兹蝴蝶", "蝴蝶")
            );
        }
        g.label(Rect(25, y + 25, 391, 24), line, 13, INK);
        g.label(
            Rect(25, y + 48, 391, 24),
            metric_summary(&r.metrics).unwrap_or_else(|| {
                format!(
                    "调律 {}    ·    下轮可开大 {} 人    ·    {}",
                    r.power,
                    r.ultimates.len(),
                    r.resources
                        .first()
                        .map(|&(tag, _, v)| format!("{} {}", resource_name(tag), v))
                        .unwrap_or_else(|| format!("得分 +{}", number(r.score)))
                )
            }),
            12,
            MUTED,
        );
    }
    g.label(
        Rect(17, 514, 407, 27),
        "仅列关键动作。实际发牌后按新战局重新规划。",
        13,
        MUTED,
    );
}

/// Only sum two rounds when both lines actually have a second trial.
fn forecast_delta(p: &Plan, other: &Plan) -> Option<String> {
    if !p.has_forecast() || !other.has_forecast() {
        return None;
    }
    let common = p.cycle.len().min(other.cycle.len());
    if common >= 2 {
        let sum = |r: &Plan| {
            r.cycle
                .iter()
                .take(common)
                .fold(r.damage, |s, q| s.saturating_add(q.damage))
        };
        let diff = sum(p).saturating_sub(sum(other));
        if diff != 0 {
            return Some(format!(
                "{}轮{} {} 伤害",
                common + 1,
                if diff > 0 { "多" } else { "少" },
                number(diff.saturating_abs())
            ));
        }
    }
    if let (Some(next), Some(alt)) = (p.next_damage, other.next_damage) {
        let best = p.damage.saturating_add(next);
        let reference = other.damage.saturating_add(alt);
        if best != reference {
            let direction = if best > reference { "多" } else { "少" };
            return Some(format!(
                "两轮预计{direction} {} 伤害",
                number(best.saturating_sub(reference).saturating_abs())
            ));
        }
    }
    if p.next_ultimates.len() > other.next_ultimates.len() {
        return Some(format!(
            "下轮多 {} 人可开大",
            p.next_ultimates.len() - other.next_ultimates.len()
        ));
    }
    if let (Some(count), Some(alt)) = (p.next_precasts, other.next_precasts) {
        if count > alt {
            return Some(format!("下轮多 {} 张预备牌", count - alt));
        }
    }
    None
}

fn forecast_summary(s: &Snapshot, p: &Plan, n: &Names, owner: Id) -> String {
    let count = p.next_ultimates.len();
    let who = p
        .next_ultimates
        .iter()
        .find(|&&id| id == owner)
        .or(p.next_ultimates.first());
    let ult = match who {
        Some(uid) if count > 1 => format!("{}等 {count} 人可开大", s.entity(n, *uid)),
        Some(uid) => format!("{}可开大", s.entity(n, *uid)),
        None => "暂无可用大招".into(),
    };
    if let Some(cards) = p.next_precasts {
        format!("{ult}  ·  预备牌 {cards} 张")
    } else {
        ult
    }
}

/// Read-only illustration. Do not show actionable indices until the real deal.
fn follow_lines(s: &Snapshot, p: &Plan, n: &Names) -> Vec<String> {
    let mut lines = vec![String::new()];
    let mut remaining = p.next_sequence.as_slice();
    while let Some(item) = remaining.first() {
        let repeat = remaining.iter().take_while(|&v| v == item).count();
        remaining = &remaining[repeat..];
        let name = s.entity(n, item.uid);
        let mut label = if s
            .unit(item.uid)
            .is_some_and(|u| num(u, "ultimateSkillId") == item.skill_id)
        {
            format!("{name}大招")
        } else if let Some((spell, _, _)) = n.skill.get(&item.skill_id).filter(|v| !v.0.is_empty())
        {
            if matches!(spell.as_str(), "一技能" | "二技能" | "三技能") {
                format!("{name}{spell}")
            } else {
                spell.clone()
            }
        } else {
            format!(
                "{name}{}",
                s.spell(n, item.uid, item.skill_id)
                    .split_whitespace()
                    .next()
                    .unwrap_or_default()
            )
        };
        if repeat > 1 {
            label.push_str(&format!(" ×{repeat}"))
        }
        let line = lines.last_mut().unwrap();
        if !line.is_empty() && line.chars().count() + label.chars().count() + 3 > 27 {
            lines.push(label);
        } else {
            if !line.is_empty() {
                line.push_str(" → ")
            }
            line.push_str(&label);
        }
    }
    if lines.len() > 3 {
        let tail = lines.pop().unwrap();
        lines.truncate(2);
        lines.push(format!("… → {tail}"));
    }
    lines
}

fn outlook(g: &mut Scene, s: &Snapshot, p: &Plan, n: &Names, index: usize) {
    g.text(
        Rect(18, 135, 403, 29),
        format!("方案 {}   ·   下一回合预估", ["A", "B", "C"][index]),
        16,
        TEAL,
        true,
        Align::Left,
    );
    g.label(
        Rect(18, 166, 404, 24),
        format!(
            "本轮伤害  {}    ·    本轮承伤  {}",
            number(p.damage),
            number(p.incoming)
        ),
        14,
        INK,
    );
    let damage = p
        .next_damage
        .map(|d| format!("下轮伤害  {}", number(d)))
        .unwrap_or_else(|| "下轮伤害未试算".into());
    let cards = p
        .next_precasts
        .map(|k| format!("预备牌 {k} 张"))
        .unwrap_or_default();
    g.label(
        Rect(18, 192, 404, 25),
        format!("{damage}    {cards}"),
        14,
        LEAF,
    );
    g.fill(Rect(16, 229, 408, 29), BOX);
    for (x, w, label) in [
        (24, 140, "角色"),
        (165, 130, "激情变化"),
        (299, 115, "下轮大招"),
    ] {
        g.label(Rect(x, 229, w, 29), label, 13, MUTED)
    }
    let mut heroes = Vec::new();
    for id in p
        .next_ultimates
        .iter()
        .copied()
        .chain(p.next_moxie.iter().map(|m| m.uid))
        .chain(s.side(false).iter().map(|u| num(u, "uid")))
    {
        if !heroes.contains(&id) {
            heroes.push(id);
        }
    }
    let show_sequence = p.next_damage.is_some() && !p.next_sequence.is_empty();
    let row_h = if show_sequence {
        140 / (heroes.len().clamp(4, 6) as i32)
    } else {
        35
    };
    for (i, id) in heroes.iter().take(6).enumerate() {
        let y = 259 + i as i32 * row_h;
        let ready = p.next_ultimates.contains(id);
        let value = p
            .next_moxie
            .iter()
            .find(|m| m.uid == *id)
            .map(|m| format!("{} → {}", m.from, m.to))
            .unwrap_or_else(|| "—".into());
        g.label(Rect(24, y, 140, row_h - 1), s.entity(n, *id), 14, INK);
        g.label(Rect(165, y, 130, row_h - 1), value, 14, INK);
        g.text(
            Rect(299, y, 115, row_h - 1),
            if ready { "可用" } else { "—" },
            14,
            if ready { LEAF } else { MUTED },
            ready,
            Align::Left,
        );
        g.rule(y + row_h - 1);
    }
    if show_sequence {
        g.fill(Rect(16, 404, 408, 97), MINT);
        g.text(
            Rect(24, 405, 391, 26),
            "下轮接法参考  ·  按出牌顺序",
            14,
            TEAL,
            true,
            Align::Left,
        );
        for (i, line) in follow_lines(s, p, n).into_iter().enumerate() {
            g.label(Rect(24, 432 + (i as i32) * 22, 390, 22), line, 13, INK);
        }
    } else {
        g.label(Rect(18, 475, 404, 26), rationale(s, p, n), 13, TEAL);
    }
    g.label(
        Rect(18, 507, 404, 25),
        "下一轮实际发牌后重新计算，请以新建议为准。",
        13,
        MUTED,
    );
}

fn equipment(u: &Value, n: &Names) -> String {
    let Some(e) = list(u, "equips")
        .first()
        .or_else(|| u.get("trialEquip").filter(|e| num(e, "equipId") > 0))
    else {
        return "未记录心相".into();
    };
    let id = num(e, "equipId");
    format!(
        "心相  {}   Lv.{}   增幅 {}",
        n.equip
            .get(&id)
            .cloned()
            .unwrap_or_else(|| format!("#{id}")),
        num(e, "equipLv"),
        num(e, "refineLv")
    )
}
fn effect(b: &Value, name: &str) -> String {
    let mut s = name.to_owned();
    let (layers, turns) = (num(b, "layer"), num(b, "duration"));
    if layers > 0 {
        s.push_str(&format!(" ×{layers}"))
    }
    if turns > 0 {
        s.push_str(&format!(" ({turns}回合)"))
    }
    s
}
fn buffs(u: &Value, n: &Names) -> Vec<String> {
    let mut names = Vec::new();
    for b in list(u, "buffs") {
        if let Some(name) = n.buff.get(&num(b, "buffId")) {
            let label = effect(b, name);
            if !names.contains(&label) {
                names.push(label)
            }
        }
    }
    names
}
fn detail_lines(u: &Value, n: &Names) -> Vec<String> {
    let mut rows: Vec<_> = list(u, "buffs")
        .iter()
        .map(|b| {
            let id = num(b, "buffId");
            let name = n.buff.get(&id).cloned().unwrap_or_else(|| format!("#{id}"));
            format!("状态   {}", effect(b, &name))
        })
        .collect();
    rows.sort_by_key(|s| s.contains('#'));
    rows.extend(
        list(u, "passiveSkillIds")
            .iter()
            .filter_map(Value::as_i64)
            .map(|id| {
                let name = n.skill.get(&id).map(|x| x.0.as_str()).unwrap_or("");
                format!("被动   {name}  #{id}")
            }),
    );
    rows
}

fn rationale(s: &Snapshot, p: &Plan, n: &Names) -> String {
    let first = &p.steps[0];
    let kind = n
        .skill
        .get(&first.skill_id)
        .map(|entry| entry.2.as_str())
        .unwrap_or("");
    let who = s.entity(n, first.uid);
    let l = &p.metrics["liang"];
    if !list(l, "claws").is_empty() {
        let (r, g) = parts(&l["remaining"]);
        return format!(
            "{}爪击伤害 {}   ·   结余红 {}  绿 {}",
            claw_steps(p),
            number(num(l, "clawDamage")),
            half(r),
            half(g)
        );
    }
    if let Some(link) = link_summary(s, p, n) {
        return link;
    }
    if p.won {
        return "按本轮试算，这套牌序可以结束战斗。".into();
    }
    if let Some(step) = p
        .steps
        .iter()
        .find(|x| x.choice_uid.is_some() && x.choice.is_some())
    {
        return s.target(n, step);
    }
    if let Some(step) = p.steps.iter().find(|x| x.move_to.is_some()) {
        let hero = s.entity(n, step.uid);
        if p.next_ultimates.contains(&step.uid) {
            return format!("这套牌序结算后，下轮可用{hero}的大招。");
        }
        if let Some(m) = p
            .next_moxie
            .iter()
            .find(|m| m.uid == step.uid && m.to != m.from)
        {
            return format!("整轮结算后，{hero}的激情从 {} 变为 {}。", m.from, m.to);
        }
        return format!(
            "将第 {} 张牌移至第 {} 位，再核对手牌位置。",
            step.index,
            step.move_to.unwrap()
        );
    }
    if p.steps
        .iter()
        .skip(1)
        .any(|x| n.skill.get(&x.skill_id).is_some_and(|e| e.0 == "底火振翼"))
    {
        return "先集中打同一目标，再接「底火振翼」结算伤害。".into();
    }
    if let Some(choice) = p.steps.iter().find_map(|x| x.choice) {
        return format!("需要额外选牌，记得选「{}」。", s.spell(n, 0, choice));
    }
    if first.cost == 0 && s.cards()[first.index - 1]["tempCard"] == true {
        return "先用免行动点的临时牌，保留后续出牌次数。".into();
    }
    match kind {
        "群盾"
            if s.ai_cards.iter().any(|c| {
                n.skill
                    .get(&num(c, "skillId"))
                    .is_some_and(|e| e.2 == "群攻")
            }) =>
        {
            return "敌方预备群攻，先给全队加盾再输出。".into();
        }
        "群盾" => return format!("先用{who}给全队加盾，再安排后续行动。"),
        "护盾" => return format!("先给{}加盾。", s.target(n, first)),
        "治疗" => return format!("先用{who}的治疗，优先保证队伍血量。"),
        "自身" | "增益" => return format!("先让{who}施加增益，再衔接后续咒语。"),
        "群攻" => return "先用群攻，同时压低多名敌人的血量。".into(),
        _ => {}
    }
    let count = p
        .steps
        .iter()
        .filter(|a| {
            a.target == first.target && n.skill.get(&a.skill_id).is_some_and(|e| e.2 == "单攻")
        })
        .count();
    if count > 1 && s.enemy(first.target) {
        return format!("{count} 次单体攻击集中打{}。", s.entity(n, first.target));
    }
    let saved = p.steps.iter().filter(|a| a.cost == 0).count();
    if saved > 0 {
        return format!("这套牌序中有 {saved} 张牌不消耗行动点。");
    }
    format!("先用{who}的「{}」。", s.spell(n, first.uid, first.skill_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn texts(g: &Scene) -> Vec<&str> {
        g.marks
            .iter()
            .filter_map(|m| {
                if let Mark::Text(_, s, ..) = m {
                    Some(s.as_str())
                } else {
                    None
                }
            })
            .collect()
    }
    #[test]
    fn plan_selection_and_compact_mode_keep_dynamic_slots() {
        let s = demo();
        let n = names();
        let mut ui = Ui::default();
        assert!((2..=3).contains(&s.plans.len()));
        for (idx, plan) in s.plans.iter().enumerate() {
            ui.apply(Act::Plan(idx), &s);
            if !plan.tuning.is_empty() {
                for _ in 0..2 {
                    let scene = ui.render(&s, &n, Status::Connected, false);
                    assert!(!scene.actions.iter().any(|(_, a)| *a == Act::Next));
                    assert!(texts(&scene).iter().any(|t| t.contains("调律")));
                    ui.apply(Act::Next, &s);
                    assert_eq!(ui.step, 0);
                    ui.apply(Act::Small, &s);
                }
                continue;
            }
            for step in &plan.steps {
                for _ in 0..2 {
                    let scene = ui.render(&s, &n, Status::Connected, false);
                    let action = if let Some(to) = step.move_to {
                        format!("移牌  {} → {to}", step.index)
                    } else {
                        format!("选第 {} 张", step.index)
                    };
                    assert!(texts(&scene).iter().any(|txt| txt.contains(&action)));
                    assert_eq!(scene.at(352, scene.height - 31), Some(Act::Next));
                    ui.apply(Act::Small, &s);
                }
                ui.apply(Act::Next, &s)
            }
            assert_eq!(ui.step, 0)
        }
    }
    #[test]
    fn interrupted_turn_resets_selection_and_exits_example() {
        let mut s = demo();
        let n = names();
        let mut ui = Ui::default();
        ui.apply(Act::Demo, &s);
        ui.apply(Act::Plan(s.plans.len() - 1), &s);
        ui.apply(Act::Next, &s);
        s.event = "paused".into();
        s.plans.clear();
        ui.new_board(&s);
        assert!(!ui.demo && ui.plan == 0 && ui.step == 0);
        let scene = ui.render(&s, &n, Status::Connected, false);
        assert!(!scene.actions.iter().any(|(_, a)| *a == Act::Next));
        assert!(texts(&scene).iter().any(|s| s.contains("QTE")));
    }
    #[test]
    fn a_preview_in_use_survives_late_alternatives_but_not_a_redeal() {
        let mut first = demo();
        first.event = "first".into();
        first.decision = 11;
        let before = first.plans.len();
        let mut alt = first.plans.pop().unwrap();
        alt.tuning.clear();
        first.plans = vec![alt.clone()];
        let mut ui = Ui::default();
        ui.apply(Act::Next, &first);
        let mut solved = demo();
        solved.decision = 11;
        ui.update(&mut solved, first.pending_key());
        assert_eq!(ui.step, 1);
        assert_eq!(solved.plans[0], alt);
        assert_eq!(solved.plans.len(), before);
        let mut other = demo();
        other.decision = 12;
        ui.update(&mut other, first.pending_key());
        assert_eq!(ui.step, 0);
        assert!(ui.pinned.is_none());
        assert_ne!(other.plans[0], alt);
    }

    fn future_fixture() -> Snapshot {
        let mut v: Value = serde_json::from_slice(include_bytes!("../assets/demo.json")).unwrap();
        v["version"] = 2.into();
        v["plans"][0] = serde_json::json!({
            "damage":3000,"score":0,"incoming":101,"survivors":4,"defeated":0,"won":false,
            "nextUltimates":[1],"nextPrecasts":5,"nextDamage":212000,
            "nextMoxie":[{"uid":1,"from":3,"to":5},{"uid":3,"from":5,"to":0}],
            "steps":[
                {"index":8,"moveTo":3,"uid":1,"skillId":31580117,"cost":1,"target":0},
                {"index":4,"uid":3,"skillId":31390134,"cost":1,"target":3,"choice":31345111,"choiceUid":2},
                {"index":3,"uid":2,"skillId":31345111,"cost":0,"target":-2}
            ]
        });
        parse(v.to_string().as_bytes()).unwrap()
    }
    #[test]
    fn movement_and_print_are_explicit_in_both_modes() {
        let s = future_fixture();
        let n = names();
        let mut ui = Ui::default();
        for small in [false, true] {
            ui.small = small;
            ui.apply(Act::Step(0), &s);
            let scene = ui.render(&s, &n, Status::Connected, false);
            assert!(texts(&scene).iter().any(|s| s.contains("移牌  8 → 3")));
            assert!(!texts(&scene).iter().any(|s| s.contains("选第 8 张")));
            assert!(texts(&scene).iter().any(|s| s.contains("德雷克可开大")));
            assert!(texts(&scene).iter().any(|s| s.contains("预备牌 5 张")));
            assert!(texts(&scene).iter().any(|s| s.contains("消耗 1 行动点")));
            ui.apply(Act::Next, &s);
            let scene = ui.render(&s, &n, Status::Connected, false);
            assert!(
                texts(&scene)
                    .iter()
                    .any(|s| s.contains("印牌  贝丽尔 · 晶状体之灾"))
            );
            ui.apply(Act::Next, &s);
            let scene = ui.render(&s, &n, Status::Connected, false);
            assert!(texts(&scene).iter().any(|s| s.contains("免消耗")));
            for (r, _) in &scene.actions {
                assert!(r.0 >= 0 && r.1 >= 0 && r.0 + r.2 <= W && r.1 + r.3 <= scene.height);
            }
        }
    }
    #[test]
    fn outlook_shows_spent_moxie_and_no_fabricated_future_damage() {
        let mut s = future_fixture();
        let n = names();
        let mut ui = Ui::default();
        let scene = ui.render(&s, &n, Status::Connected, false);
        assert_eq!(scene.at(401, 290), Some(Act::Outlook));
        ui.apply(Act::Outlook, &s);
        let scene = ui.render(&s, &n, Status::Connected, false);
        assert!(texts(&scene).contains(&"5 → 0"));
        assert!(texts(&scene).contains(&"3 → 5"));
        assert!(
            texts(&scene)
                .iter()
                .any(|txt| txt.contains("下轮伤害  212,000"))
        );
        s.plans[0].next_damage = None;
        let scene = ui.render(&s, &n, Status::Connected, false);
        assert!(
            texts(&scene)
                .iter()
                .any(|txt| txt.contains("下轮伤害未试算"))
        );
        ui.apply(Act::Back, &s);
        assert!(ui.panel == Panel::Play);
        s.plans[0].steps[1].choice_uid = None;
        let target = s.target(&n, &s.plans[0].steps[1]);
        assert!(target.starts_with("选择") && !target.contains("印牌"))
    }
    #[test]
    fn fixed_plan_gets_updated_second_trial_without_jump() {
        let mut s = future_fixture();
        s.decision = 21;
        s.event = "first".into();
        s.plans[0].next_damage = None;
        s.plans.truncate(1);
        let mut ui = Ui::default();
        ui.apply(Act::Next, &s);
        let mut solved = future_fixture();
        solved.decision = 21;
        let before = solved.plans.len();
        solved.plans.swap(0, before - 1);
        ui.update(&mut solved, s.pending_key());
        assert_eq!(ui.step, 1);
        assert_eq!(solved.plans[0].next_damage, Some(212000));
        assert_eq!(solved.plans[0].steps, s.plans[0].steps);
        assert_eq!(solved.plans.len(), before);
    }
    #[test]
    fn compare_both_turns_only_if_both_trials_exist() {
        let s = future_fixture();
        let mut other = s.plans[0].clone();
        other.damage += 2000;
        other.next_damage = Some(200000);
        assert!(
            forecast_delta(&s.plans[0], &other)
                .unwrap()
                .contains("两轮预计多 10,000")
        );
        other.next_damage = None;
        assert_eq!(forecast_delta(&s.plans[0], &other), None);
    }

    #[test]
    fn next_sequence_keeps_damage_before_consecutive_records() {
        let mut s = future_fixture();
        let n = names();
        let sample = |uid, skill_id| ForecastSpell { uid, skill_id };
        s.plans[0].next_sequence = vec![
            sample(2, 313451314),
            sample(4, 31270135),
            sample(3, 31390118),
            sample(3, 31390118),
        ];
        let lines = follow_lines(&s, &s.plans[0], &n).join(" ");
        assert!(lines.starts_with("贝丽尔大招 → 玛尔纱大招"), "{lines}");
        assert!(lines.ends_with("底火振翼 ×2"));
        let mut ui = Ui::default();
        ui.apply(Act::Outlook, &s);
        assert!(
            texts(&ui.render(&s, &n, Status::Connected, false))
                .iter()
                .any(|t| t.contains("下轮接法参考"))
        );
        s.plans[0].next_damage = None;
        assert!(
            !texts(&ui.render(&s, &n, Status::Connected, false))
                .iter()
                .any(|t| t.contains("下轮接法参考"))
        );
    }

    #[test]
    fn alternatives_keep_selected_plan_position_and_reset_on_tuning() {
        let mut s = demo();
        s.event = "comparing".into();
        let mut ui = Ui::default();
        ui.apply(Act::Plan(1), &s);
        ui.apply(Act::Next, &s);
        let previous = ui.step;
        let mut final_board = demo();
        final_board.plans.swap(0, 1);
        ui.update(&mut final_board, s.pending_key());
        assert_eq!(ui.plan, 1);
        assert_eq!(ui.step, previous);
        assert_eq!(s.plans[1], final_board.plans[ui.plan]);
        final_board.decision += 1;
        ui.update(&mut final_board, s.pending_key());
        assert_eq!(ui.step, 0);
        assert!(ui.pinned.is_none());
    }

    #[test]
    fn cycle_and_mixed_team_panels_are_accessible() {
        let mut s = demo();
        s.profiles = vec![(114, 2, 28), (112, 2, 30)];
        let mut ui = Ui::default();
        let n = names();
        let scene = ui.render(&s, &n, Status::Connected, false);
        assert_eq!(scene.at(201, 24), Some(Act::Profiles));
        ui.apply(Act::Profiles, &s);
        let view = ui.render(&s, &n, Status::Connected, false);
        for name in ["余辉", "电能"] {
            assert!(texts(&view).iter().any(|t| t.contains(name)))
        }
        ui.apply(Act::Back, &s);
        ui.apply(Act::Cycle, &s);
        let view = ui.render(&s, &n, Status::Connected, false);
        assert!(texts(&view).iter().any(|t| t.contains("回合推演")));
        for (r, _) in view.actions {
            assert!(r.0 + r.2 <= W && r.1 + r.3 <= view.height)
        }
    }

    #[test]
    fn manual_refresh_hides_old_steps_until_a_new_decision_even_after_tuning() {
        let n = names();
        let mut ui = Ui::default();
        let mut scene = examples().remove(5);
        scene.pid = 88;
        scene.decision = 6;
        scene.event = "comparing".into();
        ui.apply(Act::Plan(1), &scene);
        ui.apply(Act::Next, &scene);
        assert!(ui.pinned.is_some() && ui.step > 0);
        let render = |ui: &Ui, s: &Snapshot| ui.render(s, &n, Status::Connected, false);
        assert_eq!(render(&ui, &scene).at(158, 65), Some(Act::Refresh));
        ui.start_refresh(&scene, true);
        assert!(ui.pinned.is_none());
        assert_eq!((ui.step, ui.plan), (0, 0));
        let key = scene.pending_key();
        scene.event = "ready".into();
        ui.update(&mut scene, key);
        ui.apply(Act::Next, &scene);
        assert_eq!(ui.step, 0);
        let busy = render(&ui, &scene);
        assert!(texts(&busy).contains(&"正在重新生成建议"));
        assert!(
            !busy
                .actions
                .iter()
                .any(|(_, a)| matches!(a, Act::Next | Act::Refresh | Act::Compare | Act::Step(_)))
        );
        scene.decision += 1;
        ui.update(&mut scene, None);
        let done = render(&ui, &scene);
        assert!(texts(&done).contains(&"已刷新"));
        assert!(done.actions.iter().any(|(_, a)| *a == Act::Next));
        ui.refresh = Refresh::Received(Instant::now() - Duration::from_secs(2));
        assert!(ui.tick());
        ui.apply(Act::Small, &scene);
        assert_eq!(render(&ui, &scene).at(158, 65), Some(Act::Refresh));
        ui.start_refresh(&scene, true);
        scene.event = "ended".into();
        scene.round = 0;
        ui.update(&mut scene, None);
        assert!(
            !render(&ui, &scene)
                .actions
                .iter()
                .any(|(_, a)| *a == Act::Refresh)
        );
    }

    #[test]
    fn refresh_is_live_only_and_offers_retry_on_failure_or_timeout() {
        let n = names();
        let mut s = examples().remove(1);
        s.pid = 23;
        s.decision = 8;
        let mut ui = Ui::default();
        for (demo, preview) in [(true, false), (false, true)] {
            ui.demo = demo;
            let g = ui.render(&s, &n, Status::Connected, preview);
            assert!(!g.actions.iter().any(|(_, a)| *a == Act::Refresh));
        }
        ui.demo = false;
        ui.start_refresh(&s, false);
        assert!(texts(&ui.render(&s, &n, Status::Connected, false)).contains(&"重试刷新"));
        ui.refresh = Refresh::Waiting(
            Instant::now() - Duration::from_secs(4),
            23,
            s.fight_id,
            s.round,
            8,
        );
        assert!(ui.tick());
        assert_eq!(
            ui.render(&s, &n, Status::Connected, false).at(151, 65),
            Some(Act::Refresh)
        );
        assert_eq!(
            field_text(&serde_json::json!({"level":3,"progress":126,"threshold":120})),
            "3级 累计126"
        );
    }

    #[test]
    fn examples_open_all_comparisons_and_choose_a_sequence() {
        let boards = examples();
        let n = names();
        let mut ui = Ui::default();
        ui.apply(Act::Demo, &boards[0]);
        assert_eq!(boards.len(), SAMPLE_NAMES.len());
        let topics = [
            "队友联动",
            "即兴咒语总倍率",
            "能量与伤害",
            "血池变化",
            "电场循环",
            "区域与额外行动",
            "挂毒后转化",
            "增益接追击",
            "敌方出手与追加反击",
            "本轮爆发与下轮蓄力",
            "敌方出手与追加反击",
        ];
        for (i, s) in boards.iter().enumerate() {
            ui.apply(Act::Samples, s);
            let menu = ui.render(s, &n, Status::Connected, false);
            assert!(menu.actions.iter().any(|(_, a)| *a == Act::Sample(i)));
            ui.apply(Act::Sample(i), s);
            assert_eq!(ui.sample, i);
            let main = ui.render(s, &n, Status::Connected, false);
            assert_eq!(main.at(152, 20), Some(Act::Compare));
            ui.apply(Act::Compare, s);
            let scene = ui.render(s, &n, Status::Connected, false);
            assert!(
                texts(&scene).iter().any(|t| t.contains(topics[i])),
                "{i}: {:?}",
                texts(&scene)
            );
            for (r, _) in &scene.actions {
                assert!(r.0 >= 0 && r.1 >= 0 && r.0 + r.2 <= W && r.1 + r.3 <= scene.height)
            }
            assert_eq!(scene.at(62, 320), Some(Act::Plan(1)));
            ui.apply(Act::Plan(1), s);
            assert!(ui.panel == Panel::Play && ui.plan == 1 && ui.step == 0);
        }
    }

    #[test]
    fn ritual_compares_actual_spend_with_next_turn_and_unknown_damage() {
        let mut s = examples().remove(9);
        let n = names();
        let mut ui = Ui::default();
        ui.apply(Act::Compare, &s);
        let panel = ui.render(&s, &n, Status::Connected, false);
        let display = texts(&panel).join(" ");
        for key in ["仪式 3 次", "耗激情 15", "下轮可开 4 人", "两轮仪式合计"] {
            assert!(display.contains(key), "{display}");
        }
        for p in &mut s.plans {
            p.cycle.clear();
        }
        let panel = ui.render(&s, &n, Status::Connected, false);
        let text = texts(&panel).join(" ");
        assert!(text.contains("下轮未试算") && !text.contains("两轮仪式合计"));
    }

    #[test]
    fn hybrid_compare_separates_hit_absorption_from_health_and_can_switch_to_rituals() {
        let s = examples().remove(10);
        let n = names();
        let mut ui = Ui::default();
        ui.apply(Act::Compare, &s);
        let panel = ui.render(&s, &n, Status::Connected, false);
        let display = texts(&panel).join(" ");
        for key in [
            "预告 2 次",
            "出手 2 次",
            "盾吸收 2,880",
            "掉血 2,880",
            "敌方出手时反击",
        ] {
            assert!(display.contains(key), "{display}");
        }
        ui.apply(Act::Page(1), &s);
        let panel = ui.render(&s, &n, Status::Connected, false);
        assert!(
            texts(&panel)
                .iter()
                .any(|s| s.contains("本轮爆发与下轮蓄力"))
        );
        ui.apply(Act::Plan(0), &s);
        let panel = ui.render(&s, &n, Status::Connected, false);
        assert!(
            texts(&panel)
                .iter()
                .any(|s| s.contains("仪式") && s.contains("追加反击"))
        );
    }

    #[test]
    fn ritual_forecast_keeps_the_setup_spell_between_ultimates() {
        let s = examples().remove(9);
        let n = names();
        let mut ui = Ui::default();
        let save = s.plans.iter().position(|p| p.preset == 10802).unwrap();
        ui.apply(Act::Plan(save), &s);
        ui.apply(Act::Cycle, &s);
        let panel = ui.render(&s, &n, Status::Connected, false);
        let text = texts(&panel).join(" ");
        let setup = text.find("通灵之媒").unwrap();
        assert!(
            text.find("命名日大").unwrap() < setup && setup < text.find("虚构集大").unwrap(),
            "{text}"
        );
    }

    #[test]
    fn legacy_team_snapshots_without_breakdowns_still_use_the_link_page() {
        let mut s = examples().remove(8);
        s.version = 4;
        for p in &mut s.plans {
            p.metrics = Value::Null;
        }
        assert_eq!(compare_topics(&s), vec!["links"]);
        let mut ui = Ui::default();
        ui.apply(Act::Compare, &s);
        let panel = ui.render(&s, &names(), Status::Connected, false);
        assert!(texts(&panel).iter().any(|s| s.contains("队友联动")));
    }

    #[test]
    fn multipliers_include_all_hits_and_do_not_mislabel_points_as_damage() {
        let n = names();
        let s = &examples()[1];
        let mut ui = Ui::default();
        ui.apply(Act::Compare, s);
        let scene = ui.render(s, &n, Status::Connected, false);
        let text = texts(&scene).join(" ");
        for label in [
            "即兴倍率最高",
            "总倍率 1225%",
            "总倍率 1220%",
            "245%",
            "305%",
            "5 次",
            "4 次",
        ] {
            assert!(text.contains(label), "{text}")
        }
        assert_eq!(percent(1105), "110.5%");
    }

    #[test]
    fn liang_counts_played_cards_after_moves_and_can_page_to_links() {
        let mut s = examples().remove(5);
        let n = names();
        let mut ui = Ui::default();
        let p = &mut s.plans[0];
        let mut movement = p.steps[0].clone();
        movement.move_to = Some(2);
        p.steps.insert(0, movement);
        p.metrics["liang"] = serde_json::json!({"initial":[3,3],"colors":[1,2,3,0],"claws":[2],"triggers":[3],"clawDamage":5400,"threshold":6,"remaining":[0,0]});
        assert_eq!(region_at(p, 0), None);
        assert_eq!(region_at(p, 1), Some("绿"));
        assert_eq!(region_at(p, 2), Some("红"));
        assert_eq!(region_at(p, 3), Some("叠"));
        assert_eq!(region_at(p, 4), None);
        assert_eq!(areas(&p.metrics["liang"]), (1, 1, 1));
        p.link = Some((0, 999, "extra".into()));
        assert!(link_summary(&s, &s.plans[0], &n).is_none());
        ui.apply(Act::Compare, &s);
        let panel = ui.render(&s, &n, Status::Connected, false);
        let text = texts(&panel).join(" ");
        for label in [
            "第4步后 平衡·疾×1",
            "红1.5 绿1.5",
            "其中爪击 5,400",
            "重叠 1",
        ] {
            assert!(text.contains(label), "{text}")
        }
        ui.apply(Act::Page(1), &s);
        let view = ui.render(&s, &n, Status::Connected, false);
        assert!(texts(&view).iter().any(|t| t.contains("队友联动")));
    }

    #[test]
    fn insight_replaces_card_operations_with_one_qte_action() {
        let mut s = demo();
        s.plans.clear();
        s.event = "qte".into();
        s.ai_cards.clear();
        s.qte_action = serde_json::json!({"enter":true});
        let n = names();
        let ui = Ui::default();
        let view = ui.render(&s, &n, Status::Connected, false);
        assert!(texts(&view).contains(&"进入弱点洞穿"));
        assert!(texts(&view).iter().all(|v| !v.is_empty()));
        s.qte_action = serde_json::json!({"uid":1,"target":-2});
        let view = ui.render(&s, &n, Status::Connected, false);
        assert!(texts(&view).iter().any(|t| t.contains("洞知技能")));
        assert!(!view.actions.iter().any(|(_, a)| *a == Act::Next));
    }

    #[test]
    fn detail_paging_and_long_hands() {
        let mut s = demo();
        let n = names();
        let mut ui = Ui::default();
        let card = s.cards()[0].clone();
        s.hand["cards"] = vec![card; 23].into();
        ui.apply(Act::Cards, &s);
        ui.apply(Act::Page(1), &s);
        let scene = ui.render(&s, &n, Status::Connected, false);
        assert!(texts(&scene).iter().any(|s| s.starts_with("23 ")));
        for side in [true, false] {
            ui.apply(Act::Side(side), &s);
            for i in 0..s.side(side).len() {
                ui.apply(Act::Detail(side, i), &s);
                for _ in 0..ui.pages(&s) {
                    let scene = ui.render(&s, &n, Status::Connected, false);
                    for (Rect(x, y, w, h), _) in &scene.actions {
                        assert!(*x >= 0 && *y >= 0 && x + w <= W && y + h <= scene.height)
                    }
                    ui.apply(Act::Page(1), &s)
                }
                ui.apply(Act::Back, &s)
            }
        }
    }
}
