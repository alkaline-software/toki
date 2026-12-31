# AGENTS.md

## What this is

**Toki** (時, "time") is a menu bar calendar for the Mac: the month with its lunar dates, solar terms and festivals, and the day's events and reminders from the system's own calendar. It takes the place of MiniCalendar, a Swift app, and goes on in its repository: the versions before v1.7.0 are MiniCalendar's. Rust and GPUI, built to the Alkaline Software standards. It has a main window with the month, the week, the day and the reminders, and an item in the menu bar whose click opens the calendar as a quick look; the settings are its third window.

This file is the map: what the product is, the rules in a line each, and which doc to read before touching what. The detail is in `docs/`, each rule's whole story in `docs/principles.md`.

## Rules that hold everywhere

- **The person first.** Someone opens, presses, scrolls or closes a thing expecting something, and the product does that. Before building, write the expectation in one sentence; what was done for a moment (a zoom, a find) is not remembered; a fault reported is an expectation broken, looked for everywhere. (`docs/principles.md`, The person first)
- Nothing jumps, a hover and a press included: `widgets::hover_layer` and `lit`, never gpui's `hover` style.
- A card that floats is solid before its shadow comes (`widgets::lift`).
- Only what is on top answers the pointer.
- What the app can do is done in the app, never by sending the person to another; only what it cannot (a permission, the system's accounts) goes straight to System Settings' pane for it. (`docs/principles.md`)
- A hover lights all of what a press acts on, edge to edge, with its corners: never a plate set in from it, never a strip through it.
- A window draws only its own menu: `Menus::drawn`, never `open` and `gone` apart.
- What opens over the main window is its child (`sys::hold_over`); only the card and what opens from it float.
- The card stays on its desktop and goes when the person moves to another, pinned or not (`Toki::desktop_moved`).
- A press moves nothing. (`docs/probing.md`)
- A second press closes what the first opened (`Toki::opens`, `widgets::press_off`). (`docs/principles.md`)
- The accent fills with `theme.primary` and writes with `theme.link`.
- No sharp corners: what reaches a rounded box's edge (a band, a header, a hover, a picture) takes the box's radius less its border on its own corners, since `overflow_hidden` clips square; a rounded box a child fills to an edge is checked enlarged before it is called done. (`docs/probing.md`)
- A motion that repeats runs on a clock of the window's own, never `Animation::repeat`.
- What the system announces is heard, never polled: a new day, a time zone, a desktop, the calendar's store.
- A motion keeps no id.
- Nothing slow is asked while a frame is built, and the main thread never waits. (`docs/probing.md`, `docs/optimize.md`)
- Every scroller that goes up and down names itself to the router as it is drawn (`Scrollers::name`), or a flick in it scrolls whatever the pointer reaches next.
- A button is `choice_pill`, a pill with an icon before its word.
- Every word the window shows goes through `i18n::t` and is in `locales/words.json` in every language; `cargo test -p toki-app` fails otherwise.
- A key is drawn on caps through `key_text` or `tip`, named as the Mac has it and bound as `secondary-<key>`.
- Every child process starts through `toki_core::process::command`, never `Command::new`.
- Per-system calls live in `sys.rs`, each with a body for every system.
- One copy of gpui.
- `appcast.xml` stays at the root of `main`: every installed MiniCalendar reads it for updates. (`docs/release.md`)

(`docs/principles.md`, Rules that hold everywhere, has each in full.)

## Beginning and ending a piece of work

Work on the app begins on a new branch named for the version it will be, and ends on `main` once that version is out. The steps are the same in every product of the studio's: `docs/git.md` in the standards (`../standards/docs/git.md` where that repository is beside this one, else https://github.com/alkaline-software/standards/blob/main/docs/git.md). Read it before the first git command. In short:

- Where the person has not said whether they want a plan or the work begun, ask. A plan makes no branch.
- To begin: nothing uncommitted or unpushed is left on the branch at hand, `main` is switched to and level with GitHub (`git pull --ff-only`), and a new branch from it is pushed, `vX.Y.Z-<what it is about>`, one word or two in kebab case. A small version (小版本) adds one to the last number; a big one (大版本) adds one to the middle number and sets the last to 0.
- To end, after the release (`docs/release.md`, its last step): the branch is committed and pushed, merged into `main`, and `main` is switched to.

## Before you edit, read

| You are about to touch | Read first |
|---|---|
| The system's calendars and reminders, permissions, entitlements, lunar dates, solar terms, festivals, the month's grid (`sys/store.rs`, `agenda.rs`, `almanac.rs`, `day.rs`) | `docs/calendar.md` |
| How anything looks or moves (`card.rs`, `settings.rs`, the icon) | `docs/design.md` |
| The main window (`shell.rs`, `views.rs`, `tasks.rs`) | `docs/design.md`, The main window |
| Checking a change in the window from a script, measuring a speed | `docs/probing.md` |
| Making the product faster or lighter | `docs/optimize.md` |
| Cutting a release | `docs/release.md` |
| Where a file is, what a script does | `docs/layout.md` |
| Running the dev build, relaunching | `docs/running.md` |

A product adds a row and a doc for each part it grows (`docs/<part>.md`).

## Layout

The tree of the repository, a line a file: `docs/layout.md`.

## Running it

`docs/running.md` has the whole of it. In short:

- `cargo build -p toki-app && scripts/relaunch.sh` after a change to the app, as the last command; documents alone need no relaunch.
- One dev build at a time.

## Writing things down

- How a part works and its traps go in that part's doc, under `## Rules` when breaking it loses data or brings back a bug. This file gets a line only for a rule every session follows, or a row in its table: one sentence and the doc to read, the story in the doc (`docs/principles.md` for the rules). Codex reads at most 32 KB of instruction files and Claude Code reads this one at every session, so it stays short.
