use crate::log::*;
use mtui::lineedit::LineEdit;
use mtui::screen::{Screen, Style, BOLD, ITALIC};
use mtui::term::Key;
use std::path::PathBuf;
use std::time::SystemTime;

const TEXT: u8 = 252;
const DIM: u8 = 244;
const FAINT: u8 = 238;
const ACCENT: u8 = 180;
const LIVE: u8 = 114;
const WARN: u8 = 209;
const BAR: u8 = 236;
const SEL: u8 = 237;
const POP: u8 = 235;
const NOPROJ: u8 = 146;
const BREAK: u8 = 242;
const PALETTE: [u8; 10] = [110, 180, 175, 114, 139, 173, 109, 216, 150, 181];

const HELP: &[&str] = &[
    "a           log what you just finished (time since the last entry)",
    "b           log a break (NAME**)",
    "H           hello: start the day now",
    "Enter .     log the selected activity again (prefilled)",
    "",
    "            In the prompt: Up/Down pick a past name, Tab completes it,",
    "            '@14:30 NAME' logs at a time, '-10m NAME' logs 10 minutes ago.",
    "            'project: task' groups by project, NAME** is a break,",
    "            NAME*** is ignored.",
    "",
    "j k  g G    select an entry",
    "r           rename it          m  move it to another time",
    "d           delete it          u  undo",
    "h l  ← →    previous / next day (or week)",
    "t           today              w  day / week view",
    "Tab         totals / list when the window is narrow",
    "E           edit the log in $EDITOR (mvi)",
    "q           quit",
    "",
    "The log is saved on every change and reloaded when something else changes it",
    "(like `mtt add` in another terminal).",
];

#[derive(Clone, Copy, PartialEq)]
enum PKind {
    Add,
    Break,
    Rename(usize),
    Move(usize),
}

struct Prompt {
    kind: PKind,
    label: String,
    edit: LineEdit,
    pick: Option<usize>,
}

/// A row of the day view: an entry (with the activity it closes, if any), or
/// the activity running now.
struct Row {
    idx: Option<usize>,
    start: Option<At>,
    end: At,
    name: String,
    kind: Kind,
}

pub struct App {
    pub screen: Screen,
    pub quit: bool,
    pub edit_file: bool,
    path: PathBuf,
    log: Log,
    spans: Vec<Span>,
    names: Vec<String>,
    undo: Vec<Log>,
    stamp: Option<SystemTime>,
    day: i64,
    week: bool,
    sel: usize,
    top: usize,
    follow: bool, // keep the selection on the last row as rows are added
    prompt: Option<Prompt>,
    msg: String,
    help: bool,
    totals: bool,
}

fn file_time(p: &PathBuf) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

pub fn color_of(name: &str, kind: Kind) -> u8 {
    if kind == Kind::Break || kind == Kind::Ignore {
        return BREAK;
    }
    let p = project(name);
    if p.is_empty() {
        return NOPROJ;
    }
    let mut h: u32 = 2166136261;
    for b in p.bytes() {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    PALETTE[(h % PALETTE.len() as u32) as usize]
}

/// "@14:30 NAME", "-10m NAME" or "NAME": when, and the name.
fn split_when(text: &str, day: i64, now: At) -> Result<(Option<At>, &str), String> {
    let t = text.trim();
    if let Some(r) = t.strip_prefix('@') {
        let (tm, name) = r.split_once(' ').unwrap_or((r, ""));
        let m = parse_hm(tm).ok_or(format!("not a time: {} (@HH:MM NAME)", tm))?;
        return Ok((Some(At { day, min: m }), name.trim()));
    }
    if let Some(r) = t.strip_prefix('-') {
        let (d, name) = r.split_once(' ').unwrap_or((r, ""));
        if let Some(m) = parse_ago(d) {
            let a = now.abs() - m;
            return Ok((Some(At { day: a.div_euclid(1440), min: a.rem_euclid(1440) }), name.trim()));
        }
    }
    Ok((None, t))
}

impl App {
    pub fn new(w: usize, h: usize, path: PathBuf, log: Log) -> App {
        let stamp = file_time(&path);
        let mut a = App {
            screen: Screen::new(w, h),
            quit: false,
            edit_file: false,
            path,
            log,
            spans: vec![],
            names: vec![],
            undo: vec![],
            stamp,
            day: now().day,
            week: false,
            sel: usize::MAX,
            top: 0,
            follow: true,
            prompt: None,
            msg: String::new(),
            help: false,
            totals: false,
        };
        a.derive();
        a
    }

    fn derive(&mut self) {
        self.spans = self.log.spans();
        self.names = self.log.names();
    }

    pub fn tick(&mut self) {
        let m = file_time(&self.path);
        if m != self.stamp {
            self.stamp = m;
            if let Ok(s) = std::fs::read_to_string(&self.path) {
                self.log = Log::parse(&s);
                self.derive();
            }
        }
    }

    fn save(&mut self) {
        if let Some(d) = self.path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let tmp = self.path.with_extension("tmp");
        let r = std::fs::write(&tmp, self.log.serialize()).and_then(|_| std::fs::rename(&tmp, &self.path));
        if let Err(e) = r {
            self.msg = format!("cannot save: {}", e);
        }
        self.stamp = file_time(&self.path);
    }

    fn change(&mut self, f: impl FnOnce(&mut Log)) {
        self.undo.push(self.log.clone());
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        f(&mut self.log);
        self.derive();
        self.save();
    }

    pub fn run_editor(&mut self) {
        let ed = std::env::var("VISUAL").or_else(|_| std::env::var("EDITOR")).unwrap_or_else(|_| "mvi".into());
        mtui::term::disable_raw();
        let st = std::process::Command::new("sh").arg("-c").arg(format!("{} \"$0\"", ed)).arg(&self.path).status();
        let _ = mtui::term::enable_raw();
        self.screen.invalidate();
        if let Err(e) = st {
            self.msg = format!("{}: {}", ed, e);
        }
        self.stamp = None;
    }

    // ---- data for the views ----

    fn rows(&self, day: i64, now: At) -> Vec<Row> {
        let mut v = vec![];
        for (i, e) in self.log.entries() {
            if e.at.day != day {
                continue;
            }
            let sp = self.spans.iter().find(|s| s.idx == i);
            v.push(Row { idx: Some(i), start: sp.map(|s| s.start), end: e.at, name: e.name.clone(), kind: sp.map_or(kind_of(&e.name), |s| s.kind) });
        }
        if day == now.day {
            if let Some(since) = self.log.open_since(now) {
                v.push(Row { idx: None, start: Some(since), end: now, name: String::new(), kind: Kind::Work });
            }
        }
        v
    }

    /// The day's spans clipped to it, plus the running one.
    fn day_spans(&self, day: i64, now: At) -> Vec<Span> {
        let mut v: Vec<Span> = self.spans.iter().filter(|s| s.start.day <= day && s.end.day >= day).filter_map(|s| on_day(s, day)).collect();
        if let Some(since) = self.log.open_since(now) {
            let live = Span { idx: usize::MAX, start: since, end: now, name: String::new(), kind: Kind::Work };
            if let Some(c) = on_day(&live, day) {
                v.push(c);
            }
        }
        v
    }

    fn week_start(&self) -> i64 {
        self.day - weekday(self.day)
    }

    // ---- keys ----

    pub fn handle_key(&mut self, k: Key) {
        self.msg.clear();
        if self.prompt.is_some() {
            return self.prompt_key(k);
        }
        if self.help {
            self.help = false;
            return;
        }
        let now = now();
        let n = if self.week { 7 } else { self.rows(self.day, now).len() };
        let last = n.saturating_sub(1);
        let step = if self.week { 7 } else { 1 };
        match k {
            Key::Char('q') | Key::Ctrl('c') => self.quit = true,
            Key::Char('?') => self.help = true,
            Key::Char('j') | Key::Down => self.sel = (self.sel.min(last) + 1).min(last),
            Key::Char('k') | Key::Up => self.sel = self.sel.min(last).saturating_sub(1),
            Key::Char('g') | Key::Home => self.sel = 0,
            Key::Char('G') | Key::End => self.sel = last,
            Key::Char('h') | Key::Left | Key::Char('[') => self.goto(self.day - step),
            Key::Char('l') | Key::Right | Key::Char(']') => self.goto(self.day + step),
            Key::Char('t') => self.goto(now.day),
            Key::Char('w') => {
                self.week = !self.week;
                self.sel = if self.week { weekday(self.day) as usize } else { usize::MAX };
            }
            Key::Tab => self.totals = !self.totals,
            Key::Char('E') => self.edit_file = true,
            Key::Char('a') | Key::Char('i') => self.ask_add(PKind::Add, ""),
            Key::Char('b') => self.ask_add(PKind::Break, ""),
            Key::Char('H') => {
                let at = now;
                self.change(|l| {
                    l.insert(Entry { at, name: "hello".into() });
                });
                self.goto(now.day);
                self.msg = format!("hello at {}", hm(at.min));
            }
            Key::Char('u') => match self.undo.pop() {
                Some(l) => {
                    self.log = l;
                    self.derive();
                    self.save();
                    self.msg = "undone".into();
                }
                None => self.msg = "nothing to undo".into(),
            },
            _ if self.week => {
                if k == Key::Enter {
                    let d = self.week_start() + self.sel.min(6) as i64;
                    self.week = false;
                    self.goto(d);
                }
            }
            _ => self.row_key(k, now),
        }
        if self.week {
            self.day = self.week_start() + self.sel.min(6) as i64;
        } else {
            let n = self.rows(self.day, now).len();
            self.follow = n == 0 || self.sel >= n - 1;
        }
    }

    fn goto(&mut self, day: i64) {
        self.day = day;
        if self.week {
            self.sel = weekday(day) as usize;
        } else {
            self.sel = usize::MAX;
            self.follow = true;
        }
        self.top = 0;
    }

    fn row_key(&mut self, k: Key, now: At) {
        let rows = self.rows(self.day, now);
        let Some(r) = rows.get(self.sel.min(rows.len().saturating_sub(1))) else {
            return;
        };
        let (idx, name, kind, at) = (r.idx, r.name.clone(), r.kind, r.end);
        match (k, idx) {
            (Key::Enter | Key::Char('.'), None) => self.ask_add(PKind::Add, ""),
            (Key::Enter | Key::Char('.'), Some(_)) => match kind {
                Kind::Break => self.ask_add(PKind::Break, bare(&name)),
                Kind::Hello => self.ask_add(PKind::Add, ""),
                _ => self.ask_add(PKind::Add, &name),
            },
            (Key::Char('r'), Some(i)) => self.ask(PKind::Rename(i), "Rename: ", &name),
            (Key::Char('m'), Some(i)) => self.ask(PKind::Move(i), &format!("Move {} to (HH:MM): ", name), &hm(at.min)),
            (Key::Char('d') | Key::Delete, Some(i)) => {
                self.change(|l| {
                    l.lines.remove(i);
                });
                self.msg = format!("deleted {} {} (u undoes)", hm(at.min), name);
            }
            (Key::Char('r' | 'm' | 'd'), None) => self.msg = "that's the activity running now: a logs it".into(),
            _ => {}
        }
    }

    fn ask(&mut self, kind: PKind, label: &str, text: &str) {
        let mut edit = LineEdit::new();
        edit.set(text);
        self.prompt = Some(Prompt { kind, label: label.to_string(), edit, pick: None });
    }

    fn ask_add(&mut self, kind: PKind, text: &str) {
        let now = now();
        let mut t = text.to_string();
        let label = if kind == PKind::Break { "Break: " } else { "Done: " };
        if self.day != now.day {
            // another day: the time has to be given
            t = format!("@{} {}", self.rows(self.day, now).last().map_or("09:00".to_string(), |r| hm(r.end.min)), t);
        }
        self.ask(kind, label, &t);
    }

    /// Past names that match what's typed, best first.
    fn matches(&self, p: &Prompt) -> Vec<String> {
        let now = now();
        let q = match split_when(&p.edit.text, self.day, now) {
            Ok((_, n)) => n.to_string(),
            Err(_) => return vec![],
        };
        let pool: Vec<String> = match p.kind {
            PKind::Add => self.names.iter().filter(|n| kind_of(n) != Kind::Break).cloned().collect(),
            PKind::Break => {
                let mut v: Vec<String> = vec![];
                for n in &self.names {
                    if kind_of(n) == Kind::Break && !v.iter().any(|x| x == bare(n)) {
                        v.push(bare(n).to_string());
                    }
                }
                v
            }
            _ => return vec![],
        };
        let idx = mtui::fuzzy::filter(&q, pool.iter().map(|s| s.as_str()));
        let mut out: Vec<String> = idx.into_iter().take(8).map(|i| pool[i].clone()).collect();
        if out.len() == 1 && out[0] == q {
            out.clear();
        }
        out
    }

    fn prompt_key(&mut self, k: Key) {
        let Some(mut p) = self.prompt.take() else { return };
        let m = self.matches(&p);
        match k {
            Key::Esc | Key::Ctrl('c') => return,
            Key::Up | Key::Ctrl('p') if !m.is_empty() => p.pick = Some(p.pick.map_or(0, |i| (i + 1).min(m.len() - 1))),
            Key::Down | Key::Ctrl('n') if !m.is_empty() => p.pick = p.pick.and_then(|i| i.checked_sub(1)),
            Key::Tab if !m.is_empty() => {
                let c = &m[p.pick.unwrap_or(0).min(m.len() - 1)];
                p.edit.set(&self.with_prefix(&p.edit.text, c));
                p.pick = None;
            }
            Key::Enter => {
                if let Some(i) = p.pick {
                    if let Some(c) = m.get(i) {
                        let t = self.with_prefix(&p.edit.text, c);
                        p.edit.set(&t);
                    }
                }
                return self.commit(p.kind, p.edit.text.trim().to_string());
            }
            k => {
                p.edit.key(&k);
                p.pick = None;
            }
        }
        self.prompt = Some(p);
    }

    /// Replace the name part of `text`, keeping a leading "@14:30 " or "-10m ".
    fn with_prefix(&self, text: &str, name: &str) -> String {
        let t = text.trim_start();
        let has = t.starts_with('@') || (t.starts_with('-') && t[1..].split(' ').next().and_then(parse_ago).is_some());
        match t.split_once(' ') {
            Some((pre, _)) if has => format!("{} {}", pre, name),
            None if has => format!("{} {}", t, name),
            _ => name.to_string(),
        }
    }

    fn commit(&mut self, kind: PKind, text: String) {
        let now = now();
        match kind {
            PKind::Add | PKind::Break => {
                let (when, name) = match split_when(&text, self.day, now) {
                    Ok(x) => x,
                    Err(e) => {
                        self.msg = e;
                        return;
                    }
                };
                let mut name = name.to_string();
                if name.is_empty() {
                    return;
                }
                if kind == PKind::Break && !name.ends_with("**") {
                    name.push_str("**");
                }
                let at = when.unwrap_or(now);
                if at > now {
                    self.msg = format!("{} is in the future", at.show());
                    return;
                }
                let since = self.log.entries().filter(|(_, e)| e.at <= at).last().map(|(_, e)| e.at);
                let e = Entry { at, name: name.clone() };
                self.change(|l| {
                    l.insert(e);
                });
                if at.day != self.day {
                    self.goto(at.day);
                }
                self.msg = match since {
                    Some(s) if name != "hello" && (s.day == at.day || at.abs() - s.abs() <= 8 * 60) => format!("{}  {}–{}  {}", dur(at.abs() - s.abs()), hm(s.min), hm(at.min), name),
                    _ if name == "hello" => format!("hello at {}", hm(at.min)),
                    _ => format!("logged {}, but there's no hello before it today (H says hello)", name),
                };
                self.follow = true;
                self.sel = usize::MAX;
            }
            PKind::Rename(i) => {
                if !text.is_empty() {
                    self.change(|l| {
                        if let Some(Line::Entry(e)) = l.lines.get_mut(i) {
                            e.name = text;
                        }
                    });
                }
            }
            PKind::Move(i) => {
                let Some(m) = parse_hm(&text) else {
                    self.msg = format!("not a time: {} (HH:MM)", text);
                    return;
                };
                let Some(mut e) = self.log.entry(i).cloned() else { return };
                e.at.min = m;
                self.change(|l| {
                    l.lines.remove(i);
                    l.insert(e);
                });
            }
        }
    }

    // ---- drawing ----

    pub fn render(&mut self) {
        let (w, h) = (self.screen.w, self.screen.h);
        if w < 30 || h < 8 {
            return;
        }
        let now = now();
        self.screen.clear();
        let bar = Style::new(TEXT, BAR, 0);
        self.screen.fill(0, w, 0, bar);

        if self.help {
            self.screen.puts(1, 0, "mtt — keys", Style::new(ACCENT, BAR, BOLD), w);
            for (i, l) in HELP.iter().enumerate().take(h - 2) {
                self.screen.puts(2, 2 + i, l, Style::fg(TEXT), w);
            }
        } else if self.week {
            self.draw_week(now);
        } else {
            self.draw_day(now);
        }

        // bottom line
        self.screen.fill(0, w, h - 1, bar);
        let mut cursor = None;
        if let Some(p) = self.prompt.take() {
            let m = self.matches(&p);
            let ph = m.len().min(h.saturating_sub(4));
            if ph > 0 {
                let pw = m.iter().map(|s| s.chars().count()).max().unwrap_or(0).max(20) + 6;
                let px = 1;
                for (i, s) in m.iter().take(ph).enumerate() {
                    let y = h - 2 - i;
                    let on = p.pick == Some(i);
                    let bg = if on { SEL } else { POP };
                    self.screen.fill(px, (px + pw).min(w), y, Style::new(TEXT, bg, 0));
                    let c = color_of(s, kind_of(s));
                    self.screen.put(px + 1, y, '●', Style::new(c, bg, 0));
                    self.name_at(px + 3, y, s, bg, px + pw, if on { BOLD } else { 0 });
                }
            }
            let lx = self.screen.puts(1, h - 1, &p.label, Style::new(ACCENT, BAR, BOLD), w);
            let (cx, cy) = p.edit.draw(&mut self.screen, lx, h - 1, w.saturating_sub(lx + 1), 1, Style::new(TEXT, BAR, 0));
            cursor = Some((cx, cy, true));
            self.prompt = Some(p);
        } else if !self.msg.is_empty() {
            self.screen.puts(1, h - 1, &self.msg, Style::new(WARN, BAR, 0), w);
        } else {
            let keys = if self.week { "h/l week  Enter day  w day view  a log  b break  t today  ? keys  q quit" } else { "a log  b break  H hello  h/l day  w week  r rename  m move  d delete  u undo  ? keys" };
            self.screen.puts(1, h - 1, keys, Style::new(DIM, BAR, 0), w);
        }
        self.screen.flush(cursor);
    }

    /// A name with its project part coloured; returns the x after it.
    fn name_at(&mut self, x: usize, y: usize, name: &str, bg: u8, max: usize, attr: u8) -> usize {
        let k = kind_of(name);
        if k == Kind::Break || k == Kind::Ignore {
            return self.screen.puts(x, y, name, Style::new(DIM, bg, attr | ITALIC), max);
        }
        let p = project(name);
        if p.is_empty() {
            return self.screen.puts(x, y, name, Style::new(TEXT, bg, attr), max);
        }
        let i = name.find(": ").unwrap_or(0) + 1;
        let x = self.screen.puts(x, y, &name[..i], Style::new(color_of(name, k), bg, attr | BOLD), max);
        self.screen.puts(x, y, &name[i..], Style::new(TEXT, bg, attr), max)
    }

    fn header(&mut self, left: &str, right: &str) {
        let w = self.screen.w;
        let x = self.screen.puts(1, 0, "mtt ", Style::new(DIM, BAR, 0), w);
        self.screen.puts(x, 0, left, Style::new(ACCENT, BAR, BOLD), w);
        let rw = right.chars().count();
        self.screen.puts(w.saturating_sub(rw + 1), 0, right, Style::new(TEXT, BAR, BOLD), w);
    }

    /// The minute range [lo, hi) to draw `spans` in, whole hours.
    fn window(spans: &[Span]) -> Option<(i64, i64)> {
        let lo = spans.iter().map(|s| s.start.min).min()?;
        let hi = spans.iter().map(|s| if s.end.day > s.start.day { 1440 } else { s.end.min }).max()?;
        let lo = lo / 60 * 60;
        let hi = ((hi + 59) / 60 * 60).max(lo + 60);
        Some((lo, hi.min(1440)))
    }

    /// A ribbon of coloured blocks: `spans` on [lo, hi) across x0..x0+rw.
    fn ribbon(&mut self, x0: usize, y: usize, rw: usize, lo: i64, hi: i64, spans: &[Span], bg: u8) {
        for x in 0..rw {
            let a = lo + (x as i64 * (hi - lo)) / rw as i64;
            let b = lo + ((x as i64 + 1) * (hi - lo)) / rw as i64;
            // the span covering most of this cell
            let mut best: Option<(&Span, i64)> = None;
            for s in spans {
                let e = if s.end.day > s.start.day { 1440 } else { s.end.min };
                let ov = e.min(b.max(a + 1)) - s.start.min.max(a);
                if ov > 0 && best.map_or(true, |(_, o)| ov > o) {
                    best = Some((s, ov));
                }
            }
            let (ch, st) = match best {
                Some((s, _)) if s.idx == usize::MAX => ('▒', Style::new(LIVE, bg, 0)),
                Some((s, _)) if s.kind == Kind::Break => ('░', Style::new(BREAK, bg, 0)),
                Some((s, _)) if s.kind == Kind::Ignore => (' ', Style::new(FAINT, bg, 0)),
                Some((s, _)) => ('█', Style::new(color_of(&s.name, s.kind), bg, 0)),
                None if (a + 59) / 60 * 60 < b.max(a + 1) => ('┊', Style::new(FAINT, bg, 0)),
                None => ('·', Style::new(FAINT, bg, 0)),
            };
            self.screen.put(x0 + x, y, ch, st);
        }
    }

    /// Hour numbers under a ribbon.
    fn hours(&mut self, x0: usize, y: usize, rw: usize, lo: i64, hi: i64) {
        let hours = (hi - lo) / 60;
        let per = (rw as i64 / hours.max(1)).max(1);
        let step = if per >= 3 { 1 } else if per * 2 >= 3 { 2 } else if per * 3 >= 3 { 3 } else { 6 };
        let mut hr = lo / 60;
        while hr * 60 <= hi {
            if hr % step == 0 {
                let x = x0 + (((hr * 60 - lo) * rw as i64) / (hi - lo)) as usize;
                let label = (hr % 24).to_string();
                if x + label.len() <= x0 + rw + 2 {
                    self.screen.puts(x, y, &label, Style::fg(DIM), x0 + rw + 2);
                }
            }
            hr += 1;
        }
    }

    fn draw_day(&mut self, now: At) {
        let (w, h) = (self.screen.w, self.screen.h);
        let day = self.day;
        let spans = self.day_spans(day, now);
        let t = totals(spans.iter().filter(|s| s.idx != usize::MAX));
        let live = spans.iter().find(|s| s.idx == usize::MAX).map_or(0, |s| s.mins());
        let mut title = date_long(day);
        if day == now.day {
            title.push_str("  today");
        } else if day == now.day - 1 {
            title.push_str("  yesterday");
        }
        let right = if live > 0 { format!("{} + {} running   breaks {}", dur(t.work), dur(live), dur(t.brk)) } else { format!("worked {}   breaks {}", dur(t.work), dur(t.brk)) };
        self.header(&title, &right);

        let mut y = 2;
        if let Some((lo, hi)) = Self::window(&spans) {
            let rw = w.saturating_sub(4);
            self.ribbon(2, y, rw, lo, hi, &spans, 0);
            self.hours(2, y + 1, rw, lo, hi);
            if day == now.day && now.min >= lo && now.min <= hi {
                let x = 2 + (((now.min - lo) * rw as i64) / (hi - lo)) as usize;
                self.screen.put(x.min(1 + rw), y - 1, '▾', Style::fg(LIVE));
            }
            y += 3;
        }

        let rows = self.rows(day, now);
        let wide = w >= 96;
        let lw = if wide { w - 40 } else { w };
        if !wide && self.totals {
            self.draw_totals(2, y, w, h - 1, &t, live);
            return;
        }
        if wide {
            for yy in y..h - 1 {
                self.screen.put(lw, yy, '│', Style::fg(FAINT));
            }
            self.draw_totals(lw + 2, y, w, h - 1, &t, live);
        }
        if rows.is_empty() {
            let m = if day == now.day { "Nothing logged today. H says hello and starts the clock; a logs what you just did." } else { "Nothing logged this day." };
            self.screen.puts(2, y, m, Style::fg(DIM), lw);
            return;
        }
        let body = h - 1 - y;
        if self.follow || self.sel >= rows.len() {
            self.sel = rows.len() - 1;
        }
        if self.sel < self.top {
            self.top = self.sel;
        }
        if self.sel >= self.top + body {
            self.top = self.sel + 1 - body;
        }
        for (n, r) in rows.iter().enumerate().skip(self.top).take(body) {
            let yy = y + n - self.top;
            let on = n == self.sel;
            let bg = if on { SEL } else { 0 };
            self.screen.fill(0, lw, yy, Style::new(TEXT, bg, 0));
            if on {
                self.screen.put(0, yy, '▌', Style::new(ACCENT, bg, 0));
            }
            let st = Style::new(DIM, bg, 0);
            match (r.idx, r.start) {
                (None, Some(s)) => {
                    let x = self.screen.puts(2, yy, &format!("{}–now    ", hm(s.min)), Style::new(LIVE, bg, 0), lw);
                    let x = self.screen.puts(x, yy, &format!("{:>6}  ", dur(now.abs() - s.abs())), Style::new(LIVE, bg, BOLD), lw);
                    self.screen.puts(x, yy, "▒ running — a logs it", Style::new(LIVE, bg, ITALIC), lw);
                }
                (_, Some(s)) => {
                    let x = self.screen.puts(2, yy, &format!("{}–{}  ", hm(s.min), hm(r.end.min)), st, lw);
                    let m = r.end.abs() - s.abs();
                    let dst = if r.kind == Kind::Work { Style::new(TEXT, bg, 0) } else { st };
                    let x = self.screen.puts(x, yy, &format!("{:>6}  ", dur(m)), dst, lw);
                    let ch = match r.kind {
                        Kind::Break => '░',
                        Kind::Ignore => ' ',
                        _ => '█',
                    };
                    self.screen.put(x, yy, ch, Style::new(color_of(&r.name, r.kind), bg, 0));
                    self.name_at(x + 2, yy, &r.name, bg, lw, 0);
                }
                (_, None) => {
                    let x = self.screen.puts(2, yy, &format!("{}        ", hm(r.end.min)), st, lw);
                    if r.kind == Kind::Hello {
                        self.screen.puts(x + 8, yy, "hello", Style::new(ACCENT, bg, 0), lw);
                    } else {
                        let x = self.screen.puts(x + 8, yy, &r.name, st, lw);
                        self.screen.puts(x + 1, yy, "(no start: no hello before it)", Style::new(WARN, bg, ITALIC), lw);
                    }
                }
            }
        }
    }

    fn draw_totals(&mut self, x0: usize, mut y: usize, w: usize, ymax: usize, t: &Totals, live: i64) {
        let cw = w.saturating_sub(x0 + 1);
        let max = t.projects.first().map_or(1, |p| p.1).max(1);
        let section = |s: &mut Self, y: &mut usize, title: &str| {
            if *y < ymax {
                s.screen.puts(x0, *y, title, Style::new(DIM, 0, BOLD), w);
            }
            *y += 1;
        };
        if t.work == 0 && t.brk == 0 && live == 0 {
            return;
        }
        section(self, &mut y, "PROJECTS");
        for (p, m) in &t.projects {
            if y >= ymax {
                return;
            }
            let name = if p.is_empty() { "—" } else { p.as_str() };
            let c = if p.is_empty() { NOPROJ } else { color_of(&format!("{}: x", p), Kind::Work) };
            self.screen.puts(x0, y, &format!("{:>6} ", dur(*m)), Style::fg(TEXT), w);
            let bw = cw.saturating_sub(8).min(14);
            let n = ((*m as usize * bw) / max as usize).max(1);
            self.screen.puts(x0 + 7, y, &"█".repeat(n), Style::fg(c), w);
            self.screen.puts(x0 + 8 + bw, y, name, Style::new(c, 0, BOLD), w);
            y += 1;
        }
        if t.names.is_empty() {
            return;
        }
        y += 1;
        section(self, &mut y, "ACTIVITIES");
        for (n, m) in &t.names {
            if y >= ymax {
                return;
            }
            self.screen.puts(x0, y, &format!("{:>6} ", dur(*m)), Style::fg(TEXT), w);
            self.name_at(x0 + 8, y, n, 0, w, 0);
            y += 1;
        }
        if !t.breaks.is_empty() {
            y += 1;
            section(self, &mut y, "BREAKS");
            for (n, m) in &t.breaks {
                if y >= ymax {
                    return;
                }
                self.screen.puts(x0, y, &format!("{:>6}  {}", dur(*m), n), Style::fg(DIM), w);
                y += 1;
            }
        }
    }

    fn draw_week(&mut self, now: At) {
        let (w, h) = (self.screen.w, self.screen.h);
        let mon = self.week_start();
        let days: Vec<Vec<Span>> = (0..7).map(|i| self.day_spans(mon + i, now)).collect();
        let all: Vec<Span> = days.iter().flatten().cloned().collect();
        let t = totals(all.iter().filter(|s| s.idx != usize::MAX));
        let title = format!("week of {}", date_long(mon));
        self.header(&title, &format!("worked {}   breaks {}", dur(t.work), dur(t.brk)));
        let (lo, hi) = Self::window(&all).unwrap_or((9 * 60, 17 * 60));
        let x0 = 12;
        let rw = w.saturating_sub(x0 + 10);
        self.sel = self.sel.min(6);
        for i in 0..7usize {
            let day = mon + i as i64;
            let y = 2 + i;
            let on = i == self.sel;
            let bg = if on { SEL } else { 0 };
            self.screen.fill(0, w, y, Style::new(TEXT, bg, 0));
            if on {
                self.screen.put(0, y, '▌', Style::new(ACCENT, bg, 0));
            }
            let (_, _, dd) = civil(day);
            let today = day == now.day;
            let lab = format!("{} {:>2}", WDAYS[weekday(day) as usize], dd);
            self.screen.puts(2, y, &lab, Style::new(if today { LIVE } else { TEXT }, bg, if today { BOLD } else { 0 }), w);
            self.ribbon(x0, y, rw, lo, hi, &days[i], bg);
            let work: i64 = days[i].iter().filter(|s| s.kind == Kind::Work && s.idx != usize::MAX).map(|s| s.mins()).sum();
            if work > 0 {
                self.screen.puts(x0 + rw + 2, y, &format!("{:>6}", dur(work)), Style::new(TEXT, bg, BOLD), w);
            }
        }
        self.hours(x0, 9, rw, lo, hi);
        let y = 11;
        let wide = w >= 80;
        if wide {
            // projects on the left, activities on the right
            let half = w / 2;
            let pt = Totals { work: t.work, brk: 0, projects: t.projects.clone(), names: vec![], breaks: vec![] };
            self.draw_totals(2, y, half - 1, h - 1, &pt, 0);
            let mut yy = y;
            self.screen.puts(half + 1, yy, "ACTIVITIES", Style::new(DIM, 0, BOLD), w);
            yy += 1;
            for (n, m) in &t.names {
                if yy >= h - 1 {
                    break;
                }
                self.screen.puts(half + 1, yy, &format!("{:>6} ", dur(*m)), Style::fg(TEXT), w);
                self.name_at(half + 9, yy, n, 0, w, 0);
                yy += 1;
            }
            if !t.breaks.is_empty() && yy + 2 < h - 1 {
                self.screen.puts(half + 1, yy + 1, "BREAKS", Style::new(DIM, 0, BOLD), w);
                yy += 2;
                for (n, m) in &t.breaks {
                    if yy >= h - 1 {
                        break;
                    }
                    self.screen.puts(half + 1, yy, &format!("{:>6}  {}", dur(*m), n), Style::fg(DIM), w);
                    yy += 1;
                }
            }
        } else {
            self.draw_totals(2, y, w, h - 1, &t, 0);
        }
    }
}
