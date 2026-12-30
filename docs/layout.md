# Layout

Where each part is, a line a file.

```
Cargo.toml                 the workspace and the one version
crates/toki-core/       everything without a window: paths, config, process, update, what is on each day (agenda.rs, kept by day in by_day.rs), the faces fetched (faces.rs, packs.rs), the person kept once for every app of the studio (you.rs, the standards' copy), the weather fetched from MET Norway and summed by day (weather.rs), a city found by its name for it (cities.rs), the CLI
crates/icons/           the studio's icons and their motion, the standards' copy (`../standards/docs/components.md`)
crates/file-browser/    the studio's file browser, the standards' copy
crates/settings-panel/  what the settings are built from, the standards' copy: the sizes, a group, a row, a list's field, the plan of the sections
crates/toki-app/        the window
  src/main.rs                key bindings, menus, the menu bar item, a script's copy
  src/toki.rs                the app's one state: the days, what they hold, ticking, updates
  src/card.rs                the calendar under the item: its window, the month, the lists
  src/detail.rs              a row's details, in a window beside it
  src/edit.rs                the editor in that window, a right click's menus, the writes and their ⌘Z
  src/begun.rs               what is begun in the editor and not saved, kept when its window goes
  src/shown.rs               what was just written, brought back or found shown where it is and marked; where something new goes
  src/repeating.rs           the card under the editor's repeat: an interval, weekdays, an end, and a rule's name
  src/days.rs                the small month the editor's day, a repeat's end and Go to a date are chosen on
  src/carry.rs               an event carried to another day or time, and pulled longer
  src/share.rs               calendar files in and out, copy, paste, duplicate, an invitation's answer
  src/over.rs                a thing's name, place and notes written over where the details have them
  src/print.rs               the page on paper, as marks on a sheet
  src/browser.rs             the file browser's host: small pictures, calendar files, where it was left
  src/stand.rs               the made-up days written in, in the system's place
  src/avatar.rs              the person's picture and name, the studio's (`toki_core::you`), at the sidebar's foot and in General
  src/shell.rs               the main window: its frame, the sidebar, the head's line, the panel
  src/sources.rs             the calendars and lists themselves: made, renamed, colored, shared, followed, put away
  src/info.rs                a calendar's or a list's info in the details' window, and the card that makes one
  src/views.rs               the main window's month and day, and the hours they share
  src/goto.rs                Go to a date
  src/week.rs                the main window's week
  src/pages.rs               the main window's year and the search
  src/panel.rs               the panel beside the calendar's pages: the week's and the year's sums
  src/second.rs              the second calendar: the Chinese lunar (toki-core's almanac) or another the system keeps, under a day, beside it and beside the year
  src/weather.rs             the weather heading the panel: the day's card, the week's lines, its symbols drawn in layers (assets/icons/weather/)
  src/cities.rs              the weather's city, found by its name (Settings, Calendar)
  src/tasks.rs               the main window's reminders
  src/bubble.rs              the outline of both: a card with an arrow; how they fade and grow
  src/settings.rs            the settings window: its rail and pages, on the crate settings-panel
  src/widgets.rs             the shared drawing: choice_pill, key_text, tip, page_in, edge_fade, Motion
  src/menu.rs                the app's own menu, in and out in motion
  src/scroll.rs              a gesture stays in the scroller it began in
  src/sight.rs               a long list drawn where it shows
  src/look.rs                appearance, accents, code's inks
  src/fonts.rs               the faces carried and fetched, and what the calendar is set in
  src/faces.rs               Settings, Fonts
  src/assets.rs              the icons (the studio's, and Toki's own in assets/icons/) and pictures built in
  src/i18n.rs                the window's words in eight languages
  src/licenses.rs            the notices of what the app is made with (assets/licenses.txt), opened from About
  src/sample.rs              made-up days for a script's picture
  src/sys.rs                 per-system calls
  src/sys/store.rs           the system's calendars and reminders (docs/calendar.md)
  src/sys/no_store.rs        the same names where the system has none
  src/sys/backing.rs         the blur, the ground and the shadow under a window
  src/sys/no_backing.rs      the same names where the system has none
  src/sys/paper.rs           a sheet made a PDF, and the system's printing panel
  src/sys/aside.rs           a script's copy out of the person's way (TOKI_BEHIND)
  src/sys/dates.rs           dates and times written as the system writes them
  src/sys/status_item.rs     the item in the menu bar and its menu
  src/csd.rs                 the window's own buttons where the system draws none
  src/ui_state.rs            what the windows remember
  assets/ themes/ locales/   icons, fonts, the app icon; the palette; the words
  macos/ windows/ linux/     what each system's package needs
vendor/                    gpui and the toolkit, each with an UPSTREAM.md
scripts/                   the dev build, the weather's icons (icons/tools.tsv, drawn by crates/icons/draw), the icon, the README's picture (make-readme-gif.sh, readme/), the release and the virtual machines emptied after it (vm-clean.R), the checks on a press and a corner (press-diff.R, corners.R), the notices of all that is linked in (licenses.R, the usual texts in licenses/), records.R (records/)
appcast.xml                MiniCalendar's update feed, kept for the copies still installed (release.md)
docs/                      principles.md (the rules whole), layout.md, running.md, release.md, probing.md, calendar.md (the dates and the system's calendar), design.md (how Toki looks and moves), optimize.md (the optimization passes), attribution.md (the code and ideas taken from others)
records/                   what every optimization pass timed, looked at and left, a row a thing (optimize.csv), read and written with scripts/records.R
```
