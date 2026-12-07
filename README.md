# m* — tiny terminal tools

A small family of fast, low-bandwidth terminal programs written in Rust. They share a support crate (`mtui`, libc only). `mvi` needs nothing else (and is also a library, which mmail embeds); `mslack`, `mgh`, `mmail`, `mjira` and `msql` also use `mhttp`, a small HTTP client over rustls, and `mimg` for inline images.

| Tool | What it is | Size |
|---|---|---|
| [`mvi`](crates/mvi) | A vim-like modal editor with syntax highlighting, diagnostics, completion, a fuzzy finder and grep | ~0.9 MB |
| [`mslack`](crates/mslack) | A Slack client: live updates (Socket Mode or RTM), channels, DMs, threads, reactions, edits, unread tracking | ~2 MB |
| [`mgh`](crates/mgh) | A GitHub client: review requests, your PRs and issues, the notification inbox and any repo; a code review view with a file tree, syntax-highlighted diffs and inline comments, a repo code browser; approve, request changes, close, merge | ~1.5 MB |
| [`mmail`](crates/mmail) | A Fastmail client over JMAP, live-synced with the web client: folders, conversations, search, compose in your editor, drafts, attachments, archive / trash / move / label / star | ~2 MB |
| [`mjira`](crates/mjira) | A Jira client (Cloud and Server): your issues, favourite filters and JQL search, a project board where `<` `>` move cards through the workflow, issue view with transitions, assign, comment, labels, work logs, attachments inline | ~2 MB |
| [`msql`](crates/msql) | A SQL client: write queries in mvi with completion from the database's schema (tables after `FROM`, `alias.` columns, functions), save them, run them and browse the results. Cloudflare D1, PostgreSQL (via `psql`) and local SQLite files | ~2 MB |
| [`mgrade`](crates/mgrade) | A grade predictor: a course's grading rules and your scores in one text file; shows where you stand, projects the rest and says what average you need on the remaining work for each letter. Drop-lowest, minimum-exam-average rules, absence penalties, what-if scores | ~0.6 MB |
| [`mtt`](crates/mtt) | A time tracker in the spirit of utt: log what you just finished and it counts the time since the last entry. A day view with a project-coloured timeline, a week view, completion of past names, edit / move / undo, and a utt-compatible log | ~0.6 MB |
| [`mtheme`](crates/mtheme) | Pick a colour theme for each app independently (Classic and the four Evergarden seasons), with a live preview, and switch terminals such as kitty, ghostty and alacritty, and Firefox, too. Running apps follow within a second; `Ctrl-T` in any app steps to the next theme, `:theme NAME` in mvi | ~0.4 MB |
| [`mdiff`](crates/mdiff) | mvi with a live diff drawn in: the changed files of a git tree beside the file itself, removed lines shown inline, unchanged stretches folded, editable as you watch; plus a notes file and the code it points at, and an explanation log | ~1.5 MB |
| [`mmd`](crates/mmd) | A markdown renderer: clean printable HTML, a live-reloading browser preview, and scroll sync with mvi (`:mmd`) | ~0.6 MB |
| [`mtui`](crates/mtui) | The shared terminal library (not a program) | |
| [`mhttp`](crates/mhttp) | The shared HTTP/1.1 client (not a program) | |
| [`mimg`](crates/mimg) | Image decoding and the image cache for the kitty graphics protocol (not a program) | |

```sh
cargo build --release              # builds everything into target/release/
cargo build --release -p mslack    # or just one tool
cargo test
```

## What `mtui` provides

| Module | |
|---|---|
| `term` | Raw mode, key decoding (CSI/SS3, UTF-8, Alt, bracketed paste, opt-in SGR mouse), resize flag, Ctrl-Z suspend, a panic hook that restores the terminal, and a `Waker` self-pipe so background threads can interrupt a blocking key read |
| `kitty` | Kitty graphics protocol (also ghostty and WezTerm): transmit once, place with cropping so images scroll |
| `markdown` | Markdown to styled, word-wrapped lines: headings, emphasis, links, images, quotes, nested lists with task boxes, highlighted code fences, tables, rules and some HTML. mgh renders descriptions, comments and READMEs with it; mvi's `:preview` uses it |
| `syntax` | Table-driven syntax highlighting, shared by mvi and mgh's code view |
| `screen` | A double-buffered cell grid. `flush` diffs it against the previous frame and sends only the changed cells in one `write`. Also handles OSC 52 clipboard |
| `picker` | A generic fuzzy picker (`Picker<T: Label>`) with its keys and bottom-docked drawing. mvi uses it for files, buffers, symbols and grep results; mslack uses it for channels and links, and mgh for repos. It also handles wheel and click |
| `theme` | Colour themes shared by every app: the apps keep drawing with xterm-256 indices and the theme re-maps greys to its surface/text ramp and hues to its accents (dark shades become tinted backgrounds), keeping 4.5:1 contrast; saved per app in `~/.config/mtui/themes`, polled so running apps switch live |
| `sidebar` | A scrollable sidebar of rows (tree depth, marks, right-aligned counts, a "current" bar vs. the selection) with divider, scroll state that survives wheel scrolling, and click-to-row mapping. mgh uses it for the review file list and the code tree; mslack for the channel list; mmail for the folder list, and for the open folder's conversations while you read; mjira for the open list's issues while you read one |
| `lineedit` | A text input with readline keys, history, multi-line text and wrapped drawing |
| `fuzzy` | Subsequence scoring and filtering |
| `regex` | A backtracking PCRE-style regex engine |
| `json` | A JSON parser and string quoting |
| `wrap` | Word wrapping by display width |
| `base64` | Base64 encoding (OSC 52, WebSocket handshake) |

All the tools look and behave alike: the same picker, the same status-line style, and `Ctrl-Z` to suspend.

## Layout

```
Cargo.toml          workspace (shared release profile: LTO, panic=abort, stripped)
crates/mtui/        shared library
crates/mvi/         editor
crates/mslack/      Slack client
crates/mgh/         GitHub client
crates/mmail/       Fastmail client
crates/mjira/       Jira client
crates/msql/        SQL client (D1, PostgreSQL, SQLite)
crates/mmd/         markdown to HTML, live preview server
crates/mdiff/       live git diff viewer with an editor pane
crates/mtt/         time tracker
crates/mgrade/      grade predictor and viewer
crates/mtheme/      per-app and terminal colour themes
crates/mhttp/       shared HTTP client
crates/mimg/        shared image support
```

To add a tool, create `crates/<name>` with `mtui.workspace = true` in its dependencies.
