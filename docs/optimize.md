# Optimization

About keeping Toki fast and light: the three aims of a pass, how one is done, and the log that makes each pass start where the last one stopped.

## Rules

- **A pass has three aims:** the best speed; the least use of the computer (CPU, memory, power, wakeups, disk, network, processes); and nothing the app does lost. The third is never traded for the other two.
- **Measured before and after,** with a stopwatch in a copy or a throwaway test, taken out when done (`docs/probing.md`, Measuring). The numbers go in the log.
- **Incremental.** A pass reads the log's last entry and looks only at what changed since the commit it names, plus anything it left for later. With no entry, the pass covers everything.
- **A row's call runs once a row a frame,** and a lookup made at every frame is answered from memory: the app's own writes go into the memory as they go to the disk, and the disk is looked at no more than every half second for another process's write.
- **A path is a name, not a look at the disk.** Whatever the path's root once did to the disk is done once a run.

## A pass

1. Read the log's last entry, or with none, take everything.
2. List what is new since its commit.
3. Find the hot paths: what `render` and each row call, clocks that wake with nothing to move, waits on the main thread, loops and what each turn costs, what grows with use.
4. Time each suspect.
5. Fix the cause where every caller goes through.
6. Time it again.
7. Check nothing is lost: `cargo test -p toki-core -p toki-app`, and a probe copy of each part changed.
8. Write the log entry: version and date, the commits covered, what was looked at, what was found with numbers before and after, what was left as it is and why, what was left for later.

## Log

Newest first.

### v2.0.1, December 29, 2026: the calendars on one page

From the entry below to the commit that adds this one: the calendars' settings on one page, one highlight at a time, and the engine. With those settings open and untouched, the build of `2eb57c8` beside this one: 0.00 and 0.01 s of the processor in ten seconds, 91 MB both. A day of the month asks how lit each of its events in sight is, a lookup in memory; it was read and not timed.

The engine: words cut short are looked at once more as they are shaped. Timed for every app at once with the Mac's own fonts and no window (forty names a page, Chinese, Latin and mixed, on one line and on two), a page of new ones, a roll and a width pulled are what they were, but for Chinese on two lines in a face of its own, 0.61 to 0.82 ms a page of twenty; two thirds of those are looked at again as they first come, and a fifth or fewer of the rest. The check for lit plates is a debug build's alone. A large SVG is drawn in pages that go back to the system, and a picture drawn larger than it is has its own color to its edge (`vendor/gpui/UPSTREAM.md`, 35 to 38).

Left for later: nothing.

### v2.0.1, December 28, 2026: round clips and the settings

From the entry below to the commit that adds this one: Today at the lower right, the card's foot as two buttons, and the settings. With the settings open and untouched: 0.01 s of the processor in ten seconds, 79 MB, as at an earlier pass. A box cuts what it holds to its curves in the engine now (`vendor/gpui`, `scene_mask.rs`), which asks of everything drawn whether it reaches a round corner. Timed in Sekai, three builds turn about (`sekai/docs/optimize.md`): no frame is longer for it.

Left for later: nothing.

### v2.0.1, December 28, 2026: written over in place, and what fades stays

From the entry below to the commit that adds this one: a name, a place and notes written over where they stand (`over.rs`), one page a stroke of the wheel, the lines and the fades, the bars and the corners. Looked at: the details' frame with what is hardest to draw, read and written over (`sweepdetail=60`, dev builds, the Mac busy with other builds).

| A frame of the details | Before | This pass |
|---|---|---|
| Notes of 120 lines with 240 links, read | 1.6 ms | 1.6 ms |
| The same, written over | 28.4 ms | 2.4 ms |

Where the links stand in each row was looked for again at every frame, every link in every row: kept now by the row's words (`fonts::split_with_links`).

The engine's part of it (a box's round corners told to what is laid in it, a scroll bar that asks for them, a frame owed when no drawable was had) was timed in Sekai, the build before this work beside this one, turn about: a frame of six kinds of file within 0.03 ms of what it was, the launch the same, nothing taken at rest (`sekai/docs/optimize.md`). The look for what clashes is a debug build's alone.

Left for later: nothing.

### v2.0.1, December 27, 2026: the studio's standards

`78e2de7..` the commit that adds this entry: the release of v2.0.0, gpui 0.3.0 and the toolkit from `vendor/`, the studio's icons and file browser, and what came with the standards (an event carried by the hand, repeats, calendar files, print, Go to a date, week numbers, long lists drawn where they show). Looked at: each page's frame and its first frame as it turns, with ordinary days and with 5,000 events and 1,000 reminders spread over a year; the card opened from the menu bar; at rest with a window and with none; what a new day does; the footprint over 60 pages turned; what is written to the disk and what is fetched. Release builds run as probe copies, the old and the new turn about, three rounds each. Several other builds ran on the machine (load average 70 to 150), so the medians of the rounds are given as a spread.

| | Before | This pass |
|---|---|---|
| The year turned, 5,000 events, its first frame | 6.4 to 6.8 ms | 3.1 to 3.3 ms |
| The month turned, the same | 8.6 to 8.9 ms | 7.8 to 8.2 ms |
| The week turned, the same | 9.0 to 9.6 ms | 8.5 to 9.2 ms |
| A frame of the month, the same | 3.5 to 3.6 ms | 3.2 ms |
| A frame of the reminders, 5,000 of them | 3.3 to 3.4 ms | 2.8 to 2.9 ms |
| The month's squares made, 5,000 events | 0.31 ms | 0.03 ms |
| What the windows remember written, on the main thread (a view, the sidebar, the pin, a window moved) | 4.6 to 5.1 ms, 9 at the longest | 0.02 ms at most |
| The year's temperatures fetched, each day but one in thirty | 134 KB, 1.2 s | 13 KB, 0.7 s |
| The program | 41.4 MB | 31.3 MB |

Found and fixed:

- **Every day asked for went through every event and reminder.** The month asks for 42 days a frame and the year for each of its own as it turns. Each day's are found once now and kept until either list changes (`by_day::ByDay`); a list says so by itself, whatever way it is changed (`Watched`). A test holds a day found this way to one looked for in the whole lists. The month and the week gain little by it: what is left of a turn is the shaping of names not seen before.
- **The sidebar copied every open reminder at each frame** to count them, and the reminders' page copied each twice: counted in one going through, and copied once.
- **The weather's days were worked out from the forecast again at each frame,** and the week's page copied the forecast and a year's record: worked out once for a forecast and a zone (`Toki::by_day` in `weather.rs`). Left for later by the last pass. Its part of a frame was not timed alone.
- **What the windows remember was written on the main thread,** at the press that sets a page moving, and a write waits for the disk to have it whole. It is held in memory and written by a thread of its own, the last of several changes once, what is remembered already not at all, and the quit waits for it (`ui_state.rs`). A write that fails is said as before. Left for later by the last pass.
- **The ten years before were fetched again each day** with this year's temperatures. They are kept for thirty days (`Climate::usual_holds`), and not before January 15, when NASA has the last year whole. Left for later by the last pass.

- **Two engines for SVGs were linked in,** 0.46 for the menu's pictures and the shared crates and 0.49 for gpui: one now. All 1,060 pictures it draws of the icons, at the menu's two sizes, are the same byte for byte.
- **The release is linked as one** (`lto = "fat"`, `codegen-units = 1`), a quarter smaller with the engine. From its start to its model made it takes as long, 177 ms and 178 (twelve starts each, turn about), and a frame costs the same within what each run differs.

Left as it is:

- The card from its press to its first frame: 25 to 32 ms, with 5,000 events as with a few; it is the making of the window.
- At rest: none to 0.02 s of CPU over 20 s, with the main window, with the card and with none. Memory: 106 to 121 MB with the main window, 77 with the card, 60 with none, in a bare copy. After 60 pages turned with 5,000 events the footprint is what it was.
- A new day with nothing open reads no calendar: the zone and what was written of dates are let go, and today moves on. With a window open the calendar is read once.
- A setting is written on the main thread at its press, 5 ms: one press, and the disk's answer is said beside it. The slider writes as it is let go.
- The avatar looks at its file twice a frame, which is two looks at the disk's memory.

For later, since a probe has no calendar of the system's to time:

- A write of Toki's own reads the calendar, and the store's notice of it reads it again.
- Every read takes every done reminder in the lists, a number that only grows; and works out each event's meeting and people again.

### v2.0.0, December 22, 2026: the main window

Covered what is new since `v1.7.0` (the main window with its sidebar, its four pages and its panel, the editor, the weather, the calendars' sharing), with the list left at v1.7.0. Looked at: each page's frame with ordinary, hardest (`hard`) and crowded (`crowd=60`) days, the card, the details and the editor; what each frame asks of the system; the calendar's reads; the weather's files and fetches; at rest; memory; the main window opened and closed 40 times. Three readings of the code first, then each suspect timed in release builds, and a profile of the hardest frames with `sample` on a build with line tables. The machine was busy with other builds (load average 10 to 23).

What a frame costs is mostly gpui's layout and the shaping and cutting of its words: a frame costs what it lays out, more than what Toki works out.

Found and fixed:

- **The year laid out 1,800 elements a frame,** five a day. Each month's days are painted on one canvas now (`pages.rs`), the pointer's place picking the day it lights (`widgets::point_at`) and presses: 8.2 ms a frame, median, before, 4.6 after; with the hardest days 11.1 and 6.5. The weeks keep their gap of 2, now counted in their height, so a month of six weeks shows its last.
- **The month's panel laid out every row of its day,** in sight or not: with 60 events 14.6 ms a frame, 5.2 now, its rows away from what shows boxes of their height as the card's are (`PANEL_AROUND`).
- **Each frame asked the system the same things many times:** the zone's name and city (a formatter each), its offset, how long things last (a formatter each), the languages (a copy of the global settings, for each day's square), the first day of the week, the units. Each answer is kept now until the system says it may have changed (`sys::kept`, let go in `forget_dates`): at a new day, a new zone, a new language, and now at a change of the region or its formats too (`NSCurrentLocaleDidChangeNotification`), in place of at each opening of the card. The week 4.5 to 3.6 ms, the crowded week 9.8 to 7.2, the crowded day 9.2 to 6.2.
- **The weather read the system's table of zones from disk** three to five times a frame: read once a run now (`weather::place_of`).
- **The calendar was read twice at launch,** by the model and by the main window as it opened, and twice at a change of zone: once now.

Left as it is:

- Frames, median: the month 4.4 ms, 6.8 with the hardest days; the week 3.6 and 5.6; the day 3.0 and 4.8; the reminders 3.1; the card 2.3, 3.3 with the hardest day and 3.7 with 500 reminders; the details 0.6; the editor 1.6. What is left is gpui's layout of what shows.
- At rest: 0.2 to 0.3% CPU with the main window open and no wakeups; 0.3% and 2 a second with the card. Memory: 118 MB with the main window, 70 with the card, in a bare copy. Opened and closed 40 times, the main window leaves one `GPUIView` and one `CAMetalLayer`, and the footprint comes back to 122 MB.
- The editor's whole table of zones takes 10 ms the first time it opens in a run, the system naming each zone; 0.1 after, from what was kept.

For later:

- A write of Toki's own reads the calendar, and the store's notice of it reads it again.
- Every read takes every done reminder in the lists, a number that only grows; and works out each event's meeting and people again.
- The climate's ten years are fetched again each day the year is shown, when only this year's days change.
- Small files read and written on the main thread at a press: the settings, the window's state as it moves, the person's name as it is typed.
- A frame of the weather copies the forecast and works out its days again; the avatar looks at its file twice.

### v1.7.0, December 20, 2026: the first pass

Covered everything, to the commit tagged `v1.7.0`. Looked at: each page's frame, with the hardest made-up days (`hard`); what the main thread asks of the system; start-up; the app at rest with its window shut, open, with details and with the settings; the calendar opened and shut 60 times; every timer. Measured in release builds run as bare copies, on a machine busy with other builds (load average 10 to 40).

Found and fixed:

- **Whether Toki opens at login was asked on the main thread,** at launch and each time the settings came in front: 21 to 36 ms each, since the system's service answers from another process. It is asked in the background now (`Toki::ask_at_login`), and turning it on or off too, the switch moving at the press. Start-up to the model made: 155 ms before, 132 after, 60 of both being the Dock picture only a bare copy makes.
- **The links in an event's words were found on the main thread** at the press that opens its details: 20 ms for 12 KB of notes. Found in the background before the window opens now (`detail.rs`), by one detector for every thread. The links of the hardest days are the same, word for word.
- **A newer version was looked for only at launch,** and a menu bar app runs for weeks. It is looked for at an opening of the calendar too, once a day, and no more than once an hour when GitHub cannot be reached. No clock was added.

Left as it is:

- Frames, median: the card 3.1 ms with the hardest day and 1.7 to 2.0 with the reminders, the details 0.3 to 0.7, the settings 0.4 to 1.8.
- At rest: 0.0% CPU shut, 0.2% open, 0.2 to 0.3% with the settings. The calendar's one timer, 30 s for midnight, runs while it is open.
- Memory: 58 MB shut, 69 to 74 open, 79 with the settings, in a bare copy, 32 MB of each the Dock picture a bundle never makes. The dev bundle in use stood at 16 MB. After 60 openings, 75 against 70.
- For some seconds after a window comes in front the footprint may stand 110 MB higher, under "Owned physical footprint (graphics)": textures the system's graphics keep and give back by themselves. It does not grow with more openings.
- Making the month's squares with their lunar dates takes 0.02 ms, reading the settings file 0.01, opening the calendar 2 to 3.

- **December 20, 2026, the lists.** A frame with 500 reminders took 29 ms and with 60 events on a day 8.7. Rows out of sight are now boxes of the height they were last drawn at (`card::Seen`): 3.2 and 3.0 ms, and 2.1 with an ordinary day. Measured with `crowd` and `sweep`.
