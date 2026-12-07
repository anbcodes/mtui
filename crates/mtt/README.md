# mtt — a tiny time tracker

`mtt` works like [utt](https://github.com/larose/utt): when you finish something, you log it, and it counts the time since the last entry. Say `hello` when you start the day. There's no timer to start or stop and nothing to forget to turn off.

```sh
cargo build --release -p mtt
mtt hello                          # start the day
mtt add acme: code review          # what you did since the last entry
mtt break lunch                    # a break (logged as lunch**)
mtt add --ago 10m email            # it ended 10 minutes ago
mtt add --at 14:30 acme: planning  # it ended at 14:30
mtt report                         # today; also yesterday, week, lastweek, month, -3, 2026-12-01..2026-12-07
mtt status                         # "42m since 13:59 · 5h20 today", for a status bar
mtt                                # the viewer
```

Adding an entry appends one line to the file, so it returns at once (about a millisecond).

## The viewer

The day view shows a timeline ribbon coloured by project, with a marker at the current time. Below it is the list of activities, ending with the one running now. On the right are totals by project, by activity and for breaks. `w` switches to the week view: one ribbon per day on the same hour scale, with each day's total and the week's totals by project and activity.

| Key | |
|---|---|
| `a` | log what you just finished. Past names complete as you type: Up/Down picks one, Tab fills it in. `@14:30 NAME` logs at a time and `-10m NAME` logs 10 minutes ago |
| `b` | log a break |
| `H` | hello (start the day now) |
| `Enter` `.` | log the selected activity again, prefilled |
| `j` `k` `g` `G` | select an entry |
| `r` `m` `d` | rename, move to another time, delete |
| `u` | undo |
| `h` `l` (`←` `→`) | previous / next day, or week in the week view |
| `t` `w` | today; day / week view |
| `Tab` | totals / list when the window is narrow |
| `E` | edit the log in `$EDITOR` (mvi) |
| `?` `q` | keys, quit |

Every change is saved at once. The viewer reloads when another program changes the file, so `mtt add` in another terminal shows up straight away.

## The log

It's in `~/.local/share/mtt/log` (or `$MTT_LOG`, or `-f FILE`). Each line is `YYYY-MM-DD HH:MM NAME`, the same format as utt. To keep using an existing utt log, run `mtt -f ~/.local/share/utt/utt.log` or set `MTT_LOG` to that path.

```
2026-12-07 09:00 hello
2026-12-07 10:20 acme: standup         # 09:00–10:20, project "acme"
2026-12-07 10:35 coffee**              # a break
2026-12-07 12:30 acme: code review
2026-12-07 13:00 commute***            # ignored: counts as neither work nor break
```

- `project: task` puts the task in a project.
- `NAME**` is a break, and `NAME***` is ignored.
- An entry with no `hello` earlier that day counts from the previous day's last entry if that was at most 8 hours ago, so late nights work. Otherwise it has no start, and the viewer flags it.
