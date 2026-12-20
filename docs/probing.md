# Probing

How to look at a state of the window from a script, without the person's hands.

## Rules

- Probe with a second copy, never the copy the person is using: `TOKI_HOME` at a scratch folder.
- A picture is taken with `TOKI_GO=sample`. The person's own calendar is never in one.
- Say what was checked and what was not. A synthetic click does not reach a click handler in a background window, so a picture of the state a click leads to does not show the click works.

## A copy

```
cargo build -p toki-app
TOKI_HOME=<scratch>/home TOKI_GO=sample TOKI_SHOT=<file.png> ./target/debug/Toki
```

| Variable | What it does |
|---|---|
| `TOKI_HOME` | the copy's own settings and state |
| `TOKI_APPEARANCE` | `light` or `dark`, for this launch only; never written back |
| `TOKI_LANG` | a language's code (`de`, `zh-Hans`), over the system's |
| `TOKI_SETTINGS` | open the settings on that section (`general`, `font`, `calendars`, `about`) in place of the calendar |
| `TOKI_GO` | steps, `;` between; any value keeps the calendar open when another app takes the keyboard. `sample` (made-up days, the system not asked: always the first step of a picture), `today=2026-02-17` (another day for today), `month=<n>` and `day=<n>` (so many on), `reminders` (the other tab), `tab=reminders` (the other tab, as a press chooses it), `detail=<n>` (the details of the nth row, from 0, after `later`), `shutdetail`, `links` (what each link in the open details opens), `hard` (what is hardest to draw, after `sample`), `crowd=<n>` (so many events today and reminders), `denied` (access refused), `key=<cmd-t>`, `wheel=<x>,<y>,<by>`, `stress=<n>` (so many steps faster than a hand), `sweep=<n>` (the pointer over the list, and what a frame costs), `say` (where things stand), `reopen`, `many` (more than the card may be tall), `scroll=<points>`, `glass=<0 to 100>`, `fontlist` (the list of the machine's fonts, with `TOKI_SETTINGS=font`), `press=<x>,<y>` (a press and its release through the window's own events, in points from the card's or the settings' top left; a third and a fourth number drag it there), `pressdetail=<x>,<y>` (the same in the details), `keydetail` (the details take the keyboard), `leaves` (the copy goes when another app takes the keyboard, as the person's does), `tick=<words>` (the reminder with those words in its name), `undo`, `refused` (a tick the system would not take), `unasked` (the permissions not asked for yet), `nothing` (no events, no reminders), `few=<n>` (so many events on the day and reminders, no more), `pin`, `click` (the menu bar item pressed, in place of opening by itself), `loginrefused`, and the Updates row's states: `updatefound`, `checking`, `uptodate`, `checkfailed`, `downloading`, `installing`, `installfailed`, `check` (a real check, fetched). Steps after a `later` run 1.2 s after those before it, so `TOKI_SHOT_WAIT=1300` catches the motion they start. A copy with steps opens no link: it prints what it would open |
| `TOKI_CLOCK` | `12` or `24`, over the person's clock |
| `TOKI_ITEM` | where the menu bar item stands: its middle from the screen's left, and after a comma the screen's foot (`40`, `420,520`) |
| `TOKI_FONTS` | another address for the font packs |
| `TOKI_SHOT` | a picture of the calendar (the settings when they are open) after it is drawn, then quit; `TOKI_SHOT_FRAME=1` keeps the system's shadow and rim; `TOKI_SHOT_WAIT=<ms>` takes it that long after launch instead (7000 shows a note gone after its six seconds) |

A process may take a picture of its own windows without Screen Recording access, which a terminal running a probe usually lacks.

A picture of the window alone has no blur in it, since the system blurs what is behind as it puts the screen together. The glass is looked at with `screencapture -R` over a window of one's own laid under the calendar, so nothing of the person's is in the picture. A copy stands at the top of the first screen's middle.

## A press, checked

A press moves nothing but what it changes (`AGENTS.md`, A press moves nothing), and a picture of each state alone does not show that: a row that grew by one line looks finished on its own. Each state a press leads to is shot beside the state before it, at the same section, language and appearance, and compared:

```
TOKI_HOME=<scratch>/home TOKI_SETTINGS=about TOKI_GO=x TOKI_SHOT=<dir>/rest.png ./target/debug/Toki
TOKI_HOME=<scratch>/home TOKI_SETTINGS=about TOKI_GO=uptodate TOKI_SHOT=<dir>/uptodate.png ./target/debug/Toki
Rscript scripts/press-diff.R <dir>/rest.png <dir>/uptodate.png
```

It prints, for the left column (the settings' rail, 190 wide) and the page apart, the box in points that holds every pixel that differs. The box must sit inside the control pressed (the Updates button is 224 by 28 at the right of its row), in the room beside the row's name on its own line for a note (`line_noted`), or in the rail for a dot. A note that has gone leaves nothing: a shot of it after its six seconds is the same as the state before the press. A box that reaches a row's or a card's edge, or anything under the control, is a press that moved the layout. The traffic lights differ when the copy was not in front as it was shot; that is not the press. The copy checks for updates as it opens, and the answer draws over a step's state, so the shots come from a home whose `config.json` says `{"app":{"check_updates":false}}`. Done in English and in German and Japanese, whose words are longest; the fixed widths were measured with the text system (`window.text_system().shape_line`) over every label each control can show, in every language.

## A corner, checked

A sharp corner is a few pixels at a box's corner and does not show in a picture of the whole window. Each rounded box's corners are cut from the probe's picture and enlarged eight times with no smoothing, in both appearances:

```
Rscript scripts/corners.R <dir>/main.png <dir>/corners.png card-bl=266,700 card-br=1058,700 box-tl=372,578
```

Each `name=x,y` is a 20-point square from its top left, in points. A corner is round in the strip: nothing of what is inside the box (a fade, a strip, a row, a line) shows square past the curve.

## Measuring

A speed-up starts from a number and ends with another. The stopwatch goes in a copy and comes out when it is done; none is kept.

- **At rest:** `top -pid <pid> -stats cpu,idlew,mem`, with the window closed and open. A product at rest is at about 0% with a few wakeups a second. What is left to find is in what it does at work: go through each path, and read what runs on a timer.
- **A frame:** the time from the top of `render` to a `canvas` painted last. A hover draws the window whole, so a frame asked for by a timer costs what a hover costs. A frame has about 16 ms.
- **A wait outside a frame:** a timer of 5 ms on the main thread that prints any gap over 30 ms. It finds a lock, a sound or a file that no frame shows.
- **A pointer with no hands:** a sweep through `window.dispatch_event` (`PlatformInput::MouseMove`, and a press and a release on each section), so the person's cursor stays where it is.
- **A wait that comes and goes:** the same thing done twice running, and done after a pause of several seconds. A system that has gone quiet takes a moment to wake.
- **A rate:** the app's CPU time and the window server's over the same seconds, doing nothing, as it was, and as it is. Frames cost the window server too, and with no baseline to take off, a saving does not show.
- **Work on the GPU:** a call that hands it work returns before the work is done, and the wait shows up under whatever comes next. Wait for it (`llama_synchronize`) before the clock stops.
- **What grows with use:** rows made up for the purpose at a size the person has and at several times it, never the person's own words.
- **Memory:** the physical footprint (`footprint <pid>`), never the resident size `top` and `ps` give. A window's drawing surfaces are IOSurfaces, which those leave out: a leak of 2 GB read there as 207 MB. `heap <pid>` counts the live objects of each Objective-C class (`GPUIView`, `CAMetalLayer`).
- **A window opened and closed** many times by a task in the copy (`remove_window`, then the window opened again), the footprint read before and after. A closed window that keeps its surfaces shows only so.
- **Launch:** the time from `main` to the first frame painted, and to each step of start-up between. A bundle's launch differs from a bare binary's (the Dock icon, the app's own defaults), so it is timed in a copy of the dev bundle with the build put in it and signed ad hoc (`codesign -s - --force --deep`).
- **Nothing lost:** what the product gives is compared with the old build's, word for word, kept beside the new one.

## The core from a terminal

```
cargo run -p toki-core -- paths | config | update
cargo run -p toki-core -- --try-update <version> <copy of Toki.app>
```

## The system's calendar

`TOKI_STORE=<file>` with `scripts/dev-app.sh` asks for both permissions and writes to the file what the store answers: the permissions, how many calendars, events and reminders, and how long each took. Counts alone, never what the person's calendar says.
