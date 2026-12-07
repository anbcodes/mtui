// The log: one line per entry, `YYYY-MM-DD HH:MM NAME`, the same format as
// utt. An entry marks the END of an activity: it ran from the entry before it
// to this one. `hello` starts the day, `NAME**` is a break, `NAME***` is
// ignored, and `project: task` groups tasks into projects.

/// A local wall-clock moment: days since 1970-01-01 and minutes into the day.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct At {
    pub day: i64,
    pub min: i64,
}

impl At {
    pub fn abs(self) -> i64 {
        self.day * 1440 + self.min
    }
    pub fn show(self) -> String {
        format!("{} {}", date_str(self.day), hm(self.min))
    }
}

pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

pub fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, d)
}

/// 0 = Monday.
pub fn weekday(day: i64) -> i64 {
    (day + 3).rem_euclid(7)
}

pub const WDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

pub fn date_str(day: i64) -> String {
    let (y, m, d) = civil(day);
    format!("{:04}-{:02}-{:02}", y, m, d)
}

/// "Mon Dec 7"
pub fn date_long(day: i64) -> String {
    let (_, m, d) = civil(day);
    format!("{} {} {}", WDAYS[weekday(day) as usize], MONTHS[(m - 1) as usize], d)
}

pub fn hm(min: i64) -> String {
    format!("{:02}:{:02}", min / 60, min % 60)
}

/// A duration: "2h05", "45m", "0m".
pub fn dur(m: i64) -> String {
    if m >= 60 {
        format!("{}h{:02}", m / 60, m % 60)
    } else {
        format!("{}m", m)
    }
}

pub fn now() -> At {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        At { day: days_from_civil(tm.tm_year as i64 + 1900, tm.tm_mon as i64 + 1, tm.tm_mday as i64), min: tm.tm_hour as i64 * 60 + tm.tm_min as i64 }
    }
}

pub fn parse_date(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let y = s[0..4].parse().ok()?;
    let m: i64 = s[5..7].parse().ok()?;
    let d: i64 = s[8..10].parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, m, d))
}

/// "9:05", "09:05", "905", "1430"
pub fn parse_hm(s: &str) -> Option<i64> {
    let (h, m) = match s.split_once(':') {
        Some((h, m)) => (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?),
        None if s.len() >= 3 && s.len() <= 4 && s.bytes().all(|c| c.is_ascii_digit()) => {
            let (h, m) = s.split_at(s.len() - 2);
            (h.parse().ok()?, m.parse().ok()?)
        }
        _ => return None,
    };
    if h > 23 || m > 59 || h < 0 || m < 0 {
        return None;
    }
    Some(h * 60 + m)
}

/// "10m", "1h", "1h30m", "90" (minutes)
pub fn parse_ago(s: &str) -> Option<i64> {
    if let Ok(n) = s.parse::<i64>() {
        return Some(n);
    }
    let mut total = 0;
    let mut n = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            n.push(c);
        } else {
            let v: i64 = n.parse().ok()?;
            n.clear();
            total += match c {
                'h' => v * 60,
                'm' => v,
                _ => return None,
            };
        }
    }
    if !n.is_empty() {
        return None;
    }
    Some(total)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Hello,
    Work,
    Break,
    Ignore,
}

pub fn kind_of(name: &str) -> Kind {
    if name == "hello" {
        Kind::Hello
    } else if name.ends_with("***") {
        Kind::Ignore
    } else if name.ends_with("**") {
        Kind::Break
    } else {
        Kind::Work
    }
}

/// The project of a name: the part before ": ", else "".
pub fn project(name: &str) -> &str {
    let n = name.trim_end_matches('*');
    match n.find(": ") {
        Some(i) => n[..i].trim(),
        None => "",
    }
}

/// The name without break / ignore stars.
pub fn bare(name: &str) -> &str {
    name.trim_end_matches('*').trim_end()
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub at: At,
    pub name: String,
}

#[derive(Clone, Debug)]
pub enum Line {
    Entry(Entry),
    Other(String),
}

/// One activity: what was done between two entries.
#[derive(Clone, Debug)]
pub struct Span {
    pub idx: usize, // index into Log::lines of the closing entry
    pub start: At,
    pub end: At,
    pub name: String,
    pub kind: Kind,
}

impl Span {
    pub fn mins(&self) -> i64 {
        self.end.abs() - self.start.abs()
    }
}

#[derive(Clone, Default)]
pub struct Log {
    pub lines: Vec<Line>,
}

/// A day's activities can run past midnight; an entry with no hello before it
/// on its own day continues from the previous day if that was at most this long ago.
const CARRY: i64 = 8 * 60;

pub fn parse_line(l: &str) -> Option<Entry> {
    let day = parse_date(l.get(0..10)?)?;
    if l.as_bytes().get(10) != Some(&b' ') {
        return None;
    }
    let rest = &l[11..];
    let (t, name) = rest.split_once(' ')?;
    let min = parse_hm(t)?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    Some(Entry { at: At { day, min }, name: name.to_string() })
}

pub fn format_entry(e: &Entry) -> String {
    format!("{} {}", e.at.show(), e.name)
}

impl Log {
    pub fn parse(src: &str) -> Log {
        let lines = src
            .lines()
            .map(|l| match parse_line(l.trim_end()) {
                Some(e) => Line::Entry(e),
                None => Line::Other(l.to_string()),
            })
            .collect();
        Log { lines }
    }

    pub fn serialize(&self) -> String {
        let mut s = String::new();
        for l in &self.lines {
            match l {
                Line::Entry(e) => s.push_str(&format_entry(e)),
                Line::Other(o) => s.push_str(o),
            }
            s.push('\n');
        }
        s
    }

    pub fn entries(&self) -> impl Iterator<Item = (usize, &Entry)> {
        self.lines.iter().enumerate().filter_map(|(i, l)| match l {
            Line::Entry(e) => Some((i, e)),
            _ => None,
        })
    }

    pub fn entry(&self, i: usize) -> Option<&Entry> {
        match self.lines.get(i) {
            Some(Line::Entry(e)) => Some(e),
            _ => None,
        }
    }

    pub fn last(&self) -> Option<&Entry> {
        self.entries().last().map(|(_, e)| e)
    }

    /// Insert keeping time order (after any entries at the same minute).
    /// Returns the line index.
    pub fn insert(&mut self, e: Entry) -> usize {
        let mut at = self.lines.len();
        for (i, x) in self.entries() {
            if x.at > e.at {
                at = i;
                break;
            }
        }
        // keep trailing blank lines after the last entry
        if at == self.lines.len() {
            while at > 0 && matches!(&self.lines[at - 1], Line::Other(o) if o.trim().is_empty()) {
                at -= 1;
            }
            if at > 0 && !matches!(self.lines[at - 1], Line::Entry(_)) {
                at = self.lines.len();
            }
        }
        // a blank line between days, as utt writes them
        let new_day = e.name == "hello" && at > 0 && matches!(&self.lines[at - 1], Line::Entry(p) if p.at.day != e.at.day);
        self.lines.insert(at, Line::Entry(e));
        if new_day {
            self.lines.insert(at, Line::Other(String::new()));
            return at + 1;
        }
        at
    }

    /// Every activity, in order.
    pub fn spans(&self) -> Vec<Span> {
        let mut v = vec![];
        let mut prev: Option<At> = None;
        for (i, e) in self.entries() {
            let kind = kind_of(&e.name);
            if kind == Kind::Hello {
                prev = Some(e.at);
                continue;
            }
            if let Some(p) = prev {
                let ok = if p.day == e.at.day { true } else { e.at.abs() - p.abs() <= CARRY };
                if ok && e.at >= p {
                    v.push(Span { idx: i, start: p, end: e.at, name: e.name.clone(), kind });
                }
            }
            prev = Some(e.at);
        }
        v
    }

    /// Distinct names, most recent first, for completion.
    pub fn names(&self) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        let mut v = vec![];
        for (_, e) in self.entries().collect::<Vec<_>>().into_iter().rev() {
            if e.name != "hello" && seen.insert(e.name.as_str()) {
                v.push(e.name.clone());
            }
        }
        v
    }

    /// Where the current (not yet logged) activity began, if the day is open:
    /// the last entry, when it is today (or a late night carried over).
    pub fn open_since(&self, now: At) -> Option<At> {
        let l = self.last()?;
        if l.at.day == now.day || (l.at < now && now.abs() - l.at.abs() <= CARRY && l.name != "hello") {
            if l.at <= now {
                return Some(l.at);
            }
        }
        None
    }
}

/// Totals over a set of spans, by name and by project.
pub struct Totals {
    pub work: i64,
    pub brk: i64,
    pub projects: Vec<(String, i64)>,
    pub names: Vec<(String, i64)>,
    pub breaks: Vec<(String, i64)>,
}

pub fn totals<'a>(spans: impl Iterator<Item = &'a Span>) -> Totals {
    let mut t = Totals { work: 0, brk: 0, projects: vec![], names: vec![], breaks: vec![] };
    fn add(v: &mut Vec<(String, i64)>, k: &str, m: i64) {
        match v.iter_mut().find(|(n, _)| n == k) {
            Some(x) => x.1 += m,
            None => v.push((k.to_string(), m)),
        }
    }
    for s in spans {
        let m = s.mins();
        match s.kind {
            Kind::Work => {
                t.work += m;
                add(&mut t.projects, project(&s.name), m);
                add(&mut t.names, &s.name, m);
            }
            Kind::Break => {
                t.brk += m;
                add(&mut t.breaks, bare(&s.name), m);
            }
            _ => {}
        }
    }
    for v in [&mut t.projects, &mut t.names, &mut t.breaks] {
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    }
    t
}

/// The minutes of a span that fall on `day` (spans may cross midnight).
pub fn on_day(s: &Span, day: i64) -> Option<Span> {
    let a = s.start.abs().max(day * 1440);
    let b = s.end.abs().min(day * 1440 + 1440);
    if b <= a && !(s.start.abs() == s.end.abs() && s.end.day == day) {
        return None;
    }
    let mut c = s.clone();
    c.start = At { day: a.div_euclid(1440), min: a.rem_euclid(1440) };
    c.end = At { day: b.div_euclid(1440), min: b.rem_euclid(1440) };
    if c.end.min == 0 && c.end.day > day {
        c.end = At { day, min: 1440 };
    }
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip() {
        for d in [-1000, 0, 365, 20000, 20429] {
            let (y, m, dd) = civil(d);
            assert_eq!(days_from_civil(y, m, dd), d);
        }
        assert_eq!(date_str(parse_date("2026-12-07").unwrap()), "2026-12-07");
        assert_eq!(WDAYS[weekday(parse_date("2026-12-07").unwrap()) as usize], "Mon");
    }

    #[test]
    fn spans_and_totals() {
        let src = "2026-12-07 09:00 hello\n2026-12-07 10:30 acme: code review\n2026-12-07 10:45 coffee**\n2026-12-07 12:00 acme: planning\n2026-12-07 12:30 commute***\n2026-12-07 13:00 email\n";
        let log = Log::parse(src);
        assert_eq!(log.serialize(), src);
        let sp = log.spans();
        assert_eq!(sp.len(), 5);
        let t = totals(sp.iter());
        assert_eq!(t.work, 90 + 75 + 30);
        assert_eq!(t.brk, 15);
        assert_eq!(t.projects[0], ("acme".to_string(), 165));
        assert_eq!(t.projects[1], ("".to_string(), 30));
    }

    #[test]
    fn insert_in_order() {
        let mut log = Log::parse("2026-12-06 09:00 hello\n2026-12-06 10:00 a\n\n");
        let d = parse_date("2026-12-07").unwrap();
        log.insert(Entry { at: At { day: d, min: 540 }, name: "hello".into() });
        log.insert(Entry { at: At { day: d, min: 600 }, name: "b".into() });
        log.insert(Entry { at: At { day: d, min: 570 }, name: "c".into() });
        assert_eq!(log.serialize(), "2026-12-06 09:00 hello\n2026-12-06 10:00 a\n\n2026-12-07 09:00 hello\n2026-12-07 09:30 c\n2026-12-07 10:00 b\n\n");
    }

    #[test]
    fn parse_times() {
        assert_eq!(parse_hm("9:05"), Some(545));
        assert_eq!(parse_hm("1430"), Some(870));
        assert_eq!(parse_ago("1h30m"), Some(90));
        assert_eq!(parse_ago("15"), Some(15));
        assert_eq!(project("acme: review"), "acme");
        assert_eq!(kind_of("lunch**"), Kind::Break);
    }
}
