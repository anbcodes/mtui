mod app;
mod log;

use log::*;
use mtui::term;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

fn usage() -> ! {
    println!(
        "usage: mtt                         the viewer (today; h/l other days, w the week)
       mtt hello                   start the day
       mtt add NAME...             log NAME as what you did since the last entry
       mtt break NAME...           the same, as a break (NAME**)
       mtt report [WHEN]           print a report: today (default), yesterday,
                                   week, lastweek, month, -N (N days ago),
                                   YYYY-MM-DD or YYYY-MM-DD..YYYY-MM-DD
       mtt status                  one line: what's running and today's total
       mtt edit                    open the log in $EDITOR

options: --at HH:MM   log at that time instead of now (hello, add, break)
         --ago 10m    log that long ago (10, 10m, 1h30m)
         -f FILE      use FILE (default $MTT_LOG, else ~/.local/share/mtt/log)

Names: `project: task` groups tasks into a project; `NAME**` is a break,
`NAME***` is ignored. The log is utt's format, so `-f ~/.local/share/utt/utt.log`
works on an existing utt log."
    );
    std::process::exit(0);
}

fn die(msg: &str) -> ! {
    eprintln!("mtt: {}", msg);
    std::process::exit(1);
}

fn default_path() -> PathBuf {
    if let Some(p) = std::env::var_os("MTT_LOG") {
        return PathBuf::from(p);
    }
    let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))).unwrap_or_default();
    base.join("mtt/log")
}

fn load(path: &PathBuf) -> Log {
    match std::fs::read_to_string(path) {
        Ok(s) => Log::parse(&s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Log::default(),
        Err(e) => die(&format!("{}: {}", path.display(), e)),
    }
}

/// Append one entry without rewriting the file (unless it goes before the end).
fn append(path: &PathBuf, log: &mut Log, e: Entry) {
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let in_order = log.last().map_or(true, |l| l.at <= e.at);
    let r = if in_order {
        let mut s = String::new();
        if e.name == "hello" && log.last().is_some_and(|l| l.at.day != e.at.day) {
            s.push('\n');
        }
        s.push_str(&format_entry(&e));
        s.push('\n');
        log.insert(e);
        std::fs::OpenOptions::new().create(true).append(true).open(path).and_then(|mut f| f.write_all(s.as_bytes()))
    } else {
        log.insert(e);
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, log.serialize()).and_then(|_| std::fs::rename(&tmp, path))
    };
    if let Err(err) = r {
        die(&format!("{}: {}", path.display(), err));
    }
}

fn color() -> bool {
    unsafe { libc::isatty(1) != 0 }
}

fn bold(s: &str) -> String {
    if color() { format!("\x1b[1m{}\x1b[0m", s) } else { s.to_string() }
}

fn dim(s: &str) -> String {
    if color() { format!("\x1b[2m{}\x1b[0m", s) } else { s.to_string() }
}

/// The range of days WHEN names, inclusive.
fn range(when: &str, today: i64) -> Option<(i64, i64)> {
    let mon = today - weekday(today);
    Some(match when {
        "" | "today" => (today, today),
        "yesterday" => (today - 1, today - 1),
        "week" => (mon, mon + 6),
        "lastweek" => (mon - 7, mon - 1),
        "month" => {
            let (y, m, _) = civil(today);
            let first = days_from_civil(y, m, 1);
            let next = if m == 12 { days_from_civil(y + 1, 1, 1) } else { days_from_civil(y, m + 1, 1) };
            (first, next - 1)
        }
        s if s.starts_with('-') => {
            let n: i64 = s[1..].parse().ok()?;
            (today - n, today - n)
        }
        s => match s.split_once("..") {
            Some((a, b)) => (parse_date(a)?, parse_date(b)?),
            None => {
                let d = parse_date(s)?;
                (d, d)
            }
        },
    })
}

fn bar(m: i64, max: i64, w: usize) -> String {
    let n = if max > 0 { ((m as f64 / max as f64) * w as f64).round() as usize } else { 0 };
    "█".repeat(n.max(usize::from(m > 0)))
}

fn report(log: &Log, when: &str) {
    let now = now();
    let Some((a, b)) = range(when, now.day) else { die(&format!("not a date or range: {} (try --help)", when)) };
    let mut spans: Vec<Span> = vec![];
    for s in log.spans() {
        for d in s.start.day..=s.end.day {
            if d >= a && d <= b {
                if let Some(c) = on_day(&s, d) {
                    spans.push(c);
                }
            }
        }
    }
    let t = totals(spans.iter());
    let title = if a == b { date_long(a) } else { format!("{} – {}", date_long(a), date_long(b)) };
    println!("{}", bold(&title));
    let mut extra = String::new();
    if let Some(since) = log.open_since(now) {
        if now.day >= a && now.day <= b {
            extra = format!("  (+{} not logged yet, since {})", dur(now.abs() - since.abs()), hm(since.min));
        }
    }
    println!("worked {}   breaks {}{}", bold(&dur(t.work)), dur(t.brk), dim(&extra));
    if spans.is_empty() {
        return;
    }
    let max = t.projects.first().map_or(0, |p| p.1);
    println!("\n{}", bold("Projects"));
    for (p, m) in &t.projects {
        let name = if p.is_empty() { "(none)" } else { p };
        println!("  {:>6}  {:<24} {}", dur(*m), name, dim(&bar(*m, max, 30)));
    }
    if a == b {
        println!("\n{}", bold("Activities"));
        for (_, e) in log.entries() {
            if e.at.day != a {
                continue;
            }
            match spans.iter().find(|s| log.entry(s.idx).is_some_and(|x| x.at == e.at && x.name == e.name)) {
                Some(s) => {
                    let line = format!("  {}–{}  {:>6}  {}", hm(s.start.min), hm(s.end.min), dur(s.mins()), e.name);
                    println!("{}", if s.kind == Kind::Work { line } else { dim(&line) });
                }
                None => println!("{}", dim(&format!("  {}        {:>6}  {}", hm(e.at.min), "", e.name))),
            }
        }
    } else {
        println!("\n{}", bold("Activities"));
        for (n, m) in &t.names {
            println!("  {:>6}  {}", dur(*m), n);
        }
        println!("\n{}", bold("Days"));
        let max = (a..=b).map(|d| spans.iter().filter(|s| s.start.day == d && s.kind == Kind::Work).map(|s| s.mins()).sum::<i64>()).max().unwrap_or(0);
        for d in a..=b {
            let m: i64 = spans.iter().filter(|s| s.start.day == d && s.kind == Kind::Work).map(|s| s.mins()).sum();
            if m > 0 {
                println!("  {:<11} {:>6}  {}", date_long(d), dur(m), dim(&bar(m, max, 30)));
            }
        }
    }
    if !t.breaks.is_empty() {
        println!("\n{}", bold("Breaks"));
        for (n, m) in &t.breaks {
            println!("  {:>6}  {}", dur(*m), n);
        }
    }
}

fn status(log: &Log) {
    let now = now();
    let worked: i64 = log.spans().iter().filter_map(|s| on_day(s, now.day)).filter(|s| s.kind == Kind::Work).map(|s| s.mins()).sum();
    match log.open_since(now) {
        Some(since) => println!("{} since {} · {} today", dur(now.abs() - since.abs()), hm(since.min), dur(worked)),
        None => println!("not started · {} today", dur(worked)),
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut path = None;
    let mut at: Option<At> = None;
    let now = now();
    let mut i = 0;
    while i < args.len() {
        let take = |args: &mut Vec<String>, i: usize| -> String {
            if i + 1 >= args.len() {
                die(&format!("{} needs a value", args[i]));
            }
            let v = args.remove(i + 1);
            args.remove(i);
            v
        };
        match args[i].as_str() {
            "-h" | "--help" => usage(),
            "-v" | "--version" => {
                println!("mtt {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "-f" | "--file" => path = Some(PathBuf::from(take(&mut args, i))),
            "--at" => {
                let v = take(&mut args, i);
                let m = parse_hm(&v).unwrap_or_else(|| die(&format!("not a time: {} (HH:MM)", v)));
                at = Some(At { day: now.day, min: m });
            }
            "--ago" => {
                let v = take(&mut args, i);
                let m = parse_ago(&v).unwrap_or_else(|| die(&format!("not a duration: {} (10, 10m, 1h30m)", v)));
                let t = now.abs() - m;
                at = Some(At { day: t.div_euclid(1440), min: t.rem_euclid(1440) });
            }
            _ => i += 1,
        }
    }
    let path = path.unwrap_or_else(default_path);
    let cmd = args.first().cloned().unwrap_or_default();
    let rest = if args.len() > 1 { args[1..].join(" ") } else { String::new() };
    let at = at.unwrap_or(now);
    match cmd.as_str() {
        "hello" => {
            let mut log = load(&path);
            append(&path, &mut log, Entry { at, name: "hello".into() });
            println!("hello at {}", hm(at.min));
        }
        "add" | "a" | "break" | "b" => {
            let mut name = rest.trim().to_string();
            if name.is_empty() {
                die(&format!("{} what? (mtt {} NAME)", cmd, cmd));
            }
            if cmd.starts_with('b') && !name.ends_with("**") {
                name.push_str("**");
            }
            let mut log = load(&path);
            let since = log.entries().filter(|(_, e)| e.at <= at).last().map(|(_, e)| e.at);
            append(&path, &mut log, Entry { at, name: name.clone() });
            match since {
                Some(s) if s.day == at.day || at.abs() - s.abs() <= 8 * 60 => println!("{}  {}–{}  {}", dur(at.abs() - s.abs()), hm(s.min), hm(at.min), name),
                _ => eprintln!("mtt: logged {}, but nothing was started today: run `mtt hello` at the start of the day", name),
            }
        }
        "report" | "r" => report(&load(&path), rest.trim()),
        "status" | "s" => status(&load(&path)),
        "edit" | "e" => {
            let ed = std::env::var("VISUAL").or_else(|_| std::env::var("EDITOR")).unwrap_or_else(|_| "mvi".into());
            let st = std::process::Command::new("sh").arg("-c").arg(format!("{} \"$0\"", ed)).arg(&path).status();
            if let Err(e) = st {
                die(&format!("{}: {}", ed, e));
            }
        }
        "" => {
            let log = load(&path);
            if !term::is_tty() {
                return report(&log, "today");
            }
            tui(path, log);
        }
        c => die(&format!("unknown command {} (try --help)", c)),
    }
}

fn tui(path: PathBuf, log: Log) {
    term::install_panic_hook("mtt");
    let (w, h) = term::size();
    let mut app = app::App::new(w, h, path, log);
    mtui::theme::init("mtt");
    if let Err(e) = term::enable_raw() {
        die(&format!("cannot enter raw mode: {}", e));
    }
    let mut input = term::Input::new();
    loop {
        app.tick();
        app.render();
        if let Some(k) = input.next_key(1000) {
            if k == term::Key::Ctrl('z') {
                term::suspend();
                app.screen.invalidate();
                continue;
            }
            app.handle_key(k);
            let mut n = 0;
            while !app.quit && n < 4096 && input.ready() {
                match input.next_key(0) {
                    Some(k) => app.handle_key(k),
                    None => break,
                }
                n += 1;
            }
        }
        if term::RESIZED.swap(false, Ordering::Relaxed) {
            let (w, h) = term::size();
            app.screen.resize(w, h);
        }
        if mtui::theme::poll() {
            app.screen.invalidate();
        }
        if app.edit_file {
            app.edit_file = false;
            app.run_editor();
        }
        if app.quit {
            break;
        }
    }
    term::disable_raw();
}
