# Probing

How to look at a state of the window from a script, without the person's hands.

## Rules

- Probe with a second copy, never the copy the person is using: `TOKI_HOME` at a scratch folder.
- Every copy a script starts has `TOKI_BEHIND=1` beside `TOKI_GO`: no window of a probe's stands on the person's screen or takes the keyboard while they work. Only a look that needs the window in front (the glass, a real hover) goes without it, and the person is asked first.
- A picture is taken with `TOKI_GO=sample`. The person's own calendar is never in one.
- Say what was checked and what was not. A synthetic click does not reach a click handler in a background window, so a picture of the state a click leads to does not show the click works.

## A copy

```
cargo build -p toki-app
TOKI_BEHIND=1 TOKI_HOME=<scratch>/home ALKALINE_YOU=<scratch>/you TOKI_GO=sample TOKI_SHOT=<file.png> ./target/debug/Toki
```

| Variable | What it does |
|---|---|
| `TOKI_HOME` | the copy's own settings and state |
| `TOKI_BEHIND` | with `TOKI_GO`, the copy out of the person's way while they work: every window past the screen's right edge but for a strip a point wide (one wholly out of sight is not drawn), from before it is first shown; no icon in the Dock and no item in the menu bar (`click` opens the card itself); the keyboard and the app in front left as they are. It is held at the classes gpui makes its windows from (`sys/aside.rs`), so a window opened by any part, the file browser's crate included, is held too, and the system's own panels (its file panel, the colors) are not opened. A number is how many points of the strip stand over the screen's foot (`TOKI_BEHIND=24`, to 40), so another product's copy on the same corner does not cover it; a window that is covered all the same is drawn by the copy itself (`sys::Unseen`), as the system would ask for it, on a clock that `TOKI_STILL=1` leaves out for a look at rest. What opens beside a window is laid out as if that stood where it was asked to. No window has the keyboard, so none shows a caret and `focus` says a field all the same; keys come by `key` and `keyeditor` |
| `-AppleICUForce24HourTime '<true/>'` | an argument after the program, the system's own: this copy finds the Mac set to 24-hour time |
| `TOKI_APPEARANCE` | `light` or `dark`, for this launch only; never written back |
| `TOKI_LANG` | a language's code (`de`, `zh-Hans`), over the system's |
| `TOKI_MAIN` | `1`: the main window in the card's place; `TOKI_SHOT_OF=main` takes it. Steps for it: `view=<month|week|day|reminders>`, `goto=2026-12-24`, `mainstep=<n>`, `weatheropen` (the weather card at the right panel's head opened), `sidebar`, `list=<all|today|scheduled|a list's id>`, `thing=<n>` (the details of the nth thing of the day chosen), `mainnew` (something new, as its button makes it), `newat=<minute>` (an event at that minute of the day chosen, as two presses on an hour make it), `clock=<12|24|system>` (Settings' time format chosen, what is open following), `mode=<calendar|reminders>`, `fold=cal:<account>` or `fold=list:<account>` (an account's group folded or opened), `cardmenu=<calendars|lists>` and `sidemenu=cal=<n>` or `sidemenu=list=<key>` (a sidebar's menu, a line of it chosen with `pick=<id>`), `info=cal=<n>` or `info=list=<key>` (a calendar's or a list's info beside it, then in it `type=<name>`, `address=<url>`, `person=<email>`, `color=<0 to 6>`, `view-only=<email>`, `public=<on|off>`, `away` (Delete or Unsubscribe asked), `save`, `cancel`), `choose=cal=<n>` (a calendar chosen as a press does), `rename=cal=<n>` and `renameto=<name>` (renamed where it stands), `newsource=<calendar|list|subscribe>` (the card that makes one), `view=year`, `search=<words, + for a space>` (the search open with them typed), `zones` (the time zones' list), `zone=<a zone's name|system>`, `railfly=<calendars|reminders>` (a section's card flown out beside the folded sidebar, after `sidebar`), `groupmenu=cal:<account>`, `sources` (the calendars and lists as they are, a line each). The folds, the view and the rest of the window's state are not kept from a probe's copy: it has no main window of its own to measure. One copy at a time: a window covered by another gets no frames, and a fade under way in it stops where it is |
| `TOKI_SETTINGS` | open the settings on that section (`general`, `fonts`, `calendar`, `accounts`, `about`) in place of the calendar |
| `TOKI_GO` | steps, `;` between; any value keeps the calendar open when another app takes the keyboard. `sample` (made-up days, the system not asked: always the first step of a picture), `today=2026-02-17` (another day for today), `month=<n>` and `day=<n>` (so many on), `reminders` (the other tab), `tab=reminders` (the other tab, as a press chooses it), `detail=<n>` (the details of the nth row, from 0, after `later`), `shutdetail`, `links` (what each link in the open details opens), `hard` (what is hardest to draw, after `sample`), `crowd=<n>` (so many events today and reminders), `denied` (access refused), `key=<cmd-t>` (to the main window with `TOKI_MAIN`), `wheel=<x>,<y>,<by>` (to the main window with `TOKI_MAIN`), `width=<points>` or `width=<points>,<points>` (the main window, or the settings where they are open, that wide and that tall, after a `later`; two more numbers put its top left there on the screens, as its left edge pulled or the window moved), `beside` (where the open details are on the screens and what of the main window they stand beside, a line: after a `width` they are still by it), `hold=<x>,<y>,<x2>,<y2>` (a press dragged there and held, for a picture of a drag), `stress=<n>` (so many steps faster than a hand), `sweep=<n>` (the pointer over the list, or with `TOKI_MAIN` over the main window, and what a frame costs: its mean, its median and its longest), `sweepdetail=<n>` (the same in the details or the editor), `scrolldetail=<points>` (the open details scrolled that far down, their bar showing), `say` (where things stand, the details' top on the screens too), `reopen`, `many` (more than the card may be tall), `scroll=<points>`, `glass=<0 to 100>`, `fontlist` (the list of the machine's fonts, with `TOKI_SETTINGS=font`), `press2=<x>,<y>` (the second of two presses, which makes an event at an hour), `press=<x>,<y>` (a press and its release through the window's own events, in points from the card's or the settings' top left; a third and a fourth number drag it there), `pressdetail=<x>,<y>` (the same in the details), `presssources=<x>,<y>` (the same in the list a details' calendar drops, from its top left; `TOKI_SHOT_OF=sources` is a picture of that list's window), `rightpress=<x>,<y>` and `rightpressdetail=<x>,<y>` (the same with the right button), `hover=<x>,<y>` (the pointer brought there and left); with `TOKI_MAIN` a press and the pointer go to the main window, in points from its top left, `rowmenu=<n>` and `daymenu` (a right click's menu on the nth row or the day chosen), `pick=<id>` (a line of it chosen: `copy`, `due-tomorrow`, `delete`), `new=event` or `new=reminder` (the editor, on the day chosen), `edit=<n>` (the editor on the nth row), `delete=<n>`, `redo`, `keyeditor=<key>` (a key pressed in the editor, its name field holding the keyboard, or in the details), `over=<title|place|notes>` (that part of the open details written over where it stands, then `type=<words>`, `save` as Return and `cancel` as Escape), and in the editor once it is open (after a `later`): `type=<name>`, `place=<words>`, `link=<words>`, `starts=<time>`, `ends=<time>`, `hour=<from|to>` and `minute=<from|to>` (the keyboard in that field of a time, for `keyeditor=2` in a later step), `kind=<event|reminder>` (something new switched to the other kind), `draft` (the editor's draft, a line), `allday`, `repeat=<never|day|week|month|year>`, `alert=<minutes before|none>` (an event's first), `alertmore` (a line for one more), `alert1=`, `alert2=` (its second and third), `zonelist` (its zones' short list; `zonelist=all` the whole table), `floating` (its floating switch turned), `days` (the list of days), `focus` (which field has the keyboard, by its place in Tab's order), `save`, `cancel`; `rows` (what the day chosen holds, a line each, and the undo stacks),  `keydetail` (the details take the keyboard), `custom` (the repeat's Custom card), `custom=every:2,unit:weeks,day:1,place,on:2027-03-28,after:5,done` (what is set on it, a later step than the one that opens it), `carry=<nth>,<days>,<minutes>[,end|start|copy|hold|allday|hours]` (the nth thing of the main window's day carried so many days and minutes, by an end, as a copy, or held for a picture), `carried=<this|future>` (the answer a repeating one asks for), `ticked=<n>` (so many made-up reminders ticked off), `sweepkey=<key>,<n>` (a key, or several with + between, struck so many times in the main window, and what each cost with the frame after it), `frames` (how many frames every window has drawn since it was last asked: none, at rest), `begun` (what each window has begun and not saved, and what is open), `main` (the main window's page, day, list and search, a line), `shutmain`, `openmain` and `shutcard` (a window closed as its button closes it, and opened again), `turn=<a calendar's id>` and `only=<id>` (one shown or left out, and one shown alone), `shown` (which are left out, and the weather's city), `settings` or `settings=<section>`, `shutsettings` and `section` (the settings opened as ⌘, opens them, closed, and where they are), `city` (the card that finds the weather's city, `city=<words>` typed in it, `city=line:<n>` a line chosen; the network is not asked), `date=<words>` (Go to a date with that typed, `date` alone the card), `weeks` (week numbers shown), `copy`, `paste`, `duplicate`, `import`, `export`, `picture` (each as its key or button does), `browser=<step>` (the file browser's own steps, `browser=panelgo:<folder>`, `browser=panelclick:<x>:<y>`; `TOKI_SHOT_OF=browser` is its picture; set `HOME` to a folder of the probe's own), `print` (the page to the file `TOKI_PRINT` names), `unkept` (a setting the disk would not take), `unopened` (a link no app takes, a made-up one), `leaves` (the copy goes when another app takes the keyboard, as the person's does), `tick=<words>` (the reminder with those words in its name), `undo`, `refused` (a tick the system would not take), `unasked` (the permissions not asked for yet), `nothing` (no events, no reminders), `few=<n>` (so many events on the day and reminders, no more), `avatar=<file>` (that picture kept as the person's, as General's Choose… keeps it; `avatar=` takes it away; a probe's copy keeps the person in `<TOKI_HOME>/you`), `pin`, `moved` (the person moved to another desktop, as the system tells it), `newday` (the system's notice of a new day, posted in the app), `click` (the menu bar item pressed, in place of opening by itself), `loginrefused`, and the Updates row's states: `updatefound`, `checking`, `uptodate`, `checkfailed`, `downloading`, `installing`, `installfailed`, `check` (a real check, fetched). Steps after a `later` run 1.2 s after those before it, so `TOKI_SHOT_WAIT=1300` catches the motion they start. A copy with steps opens no link: it prints what it would open |
| `TOKI_ITEM` | where the menu bar item stands: its middle from the screen's left, and after a comma the screen's foot (`40`, `420,520`) |
| `TOKI_FONTS` | another address for the font packs |
| `TOKI_SHOT` | a picture of the calendar (the settings when they are open) after it is drawn, then quit; `TOKI_SHOT_FRAME=1` keeps the system's shadow and rim; `TOKI_SHOT_WAIT=<ms>` takes it that long after launch instead (7000 shows a note gone after its six seconds); `TOKI_SHOT_OF=detail` takes the details' window, the editor; `TOKI_SHOT_FILM=<n>` takes so many, one every `TOKI_SHOT_EVERY` ms (20 unless it says), as `<file>-00.png` and on, for a motion looked at frame by frame |

A process may take a picture of its own windows without Screen Recording access, which a terminal running a probe usually lacks.

A picture of the window alone has no blur in it, since the system blurs what is behind as it puts the screen together. The glass is looked at with `screencapture -R` over a window of one's own laid under the calendar, so nothing of the person's is in the picture. A copy stands at the top of the first screen's middle.

## Out of the way, checked

That a copy stays out of the way is read from the window server while it runs, by a program that asks every few milliseconds, from before the copy starts: `CGWindowListCopyWindowInfo` for the windows of the copy's process (each on the screen at the right edge less a point or further, never anywhere else, in no sample) and `NSWorkspace.frontmostApplication` (the same app all along). Done on December 29, 2026 for the main window, the details, the editor, the card, the settings and the file browser.

## A press, checked

A press moves nothing but what it changes (`AGENTS.md`, A press moves nothing), and a picture of each state alone does not show that: a row that grew by one line looks finished on its own. Each state a press leads to is shot beside the state before it, at the same section, language and appearance, and compared:

```
TOKI_BEHIND=1 TOKI_HOME=<scratch>/home TOKI_SETTINGS=about TOKI_GO=x TOKI_SHOT=<dir>/rest.png ./target/debug/Toki
TOKI_BEHIND=1 TOKI_HOME=<scratch>/home TOKI_SETTINGS=about TOKI_GO=uptodate TOKI_SHOT=<dir>/uptodate.png ./target/debug/Toki
Rscript scripts/press-diff.R <dir>/rest.png <dir>/uptodate.png
```

It prints, for the left column (the settings' rail, 190 wide) and the page apart, the box in points that holds every pixel that differs. The box must sit inside the control pressed (the Updates button is 224 by 28 at the right of its row), in the room beside the row's name on its own line for a note (`line_noted`), or in the rail for a dot. A note that has gone leaves nothing: a shot of it after its six seconds is the same as the state before the press. A box that reaches a row's or a card's edge, or anything under the control, is a press that moved the layout. The traffic lights differ when the copy was not in front as it was shot; that is not the press. The copy checks for updates as it opens, and the answer draws over a step's state, so the shots come from a home whose `config.json` says `{"app":{"check_updates":false}}`. Done in English and in German and Japanese, whose words are longest; the fixed widths were measured with the text system (`window.text_system().shape_line`) over every label each control can show, in every language.

## Words written over, checked

A name, a place or notes begun to be written in keep every letter on its pixels. The window is shot before the press and after it, and the letters of the one laid over the other's (`scripts/in-place.R`); 0,0 is the only good answer:

```
TOKI_BEHIND=1 TOKI_HOME=<scratch>/home TOKI_GO="sample;later;detail=2" TOKI_SHOT_OF=detail TOKI_SHOT_WAIT=3500 TOKI_SHOT=<dir>/rest.png ./target/debug/Toki
TOKI_BEHIND=1 TOKI_HOME=<scratch>/home TOKI_GO="sample;later;detail=2;later;pressdetail=80,40" TOKI_SHOT_OF=detail TOKI_SHOT_WAIT=5000 TOKI_SHOT=<dir>/over.png ./target/debug/Toki
Rscript scripts/in-place.R <dir>/rest.png <dir>/over.png 60,44,150,70
```

The caret and what is chosen show only while the copy has the keyboard, and a copy that loses it keeps what was written and shows plain words again: two pictures with no difference at all are taken anew.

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
cargo run -p toki-core -- paths | config | update | weather <zone> | cities <name> <language>
cargo run -p toki-core -- --try-update <version> <copy of Toki.app>
```

## The system's calendar

`TOKI_STORE=<file>` with `scripts/dev-app.sh` asks for both permissions and writes to the file what the store answers: the permissions, how many calendars, events and reminders, and how long each took. Counts alone, never what the person's calendar says.

`TOKI_STORE_EDIT=1` with it then tries every write the editor makes (a repeating reminder's time skipped and brought back among them), on things of its own a month away named "Toki test", each found by the identifier its making gave back and put away at the end whatever happened, and writes a line a step saying whether it held. `TOKI_STORE_EDIT=sources` does the same for the calendars and lists themselves: a calendar and a list of its own made, renamed, recolored and put away, and a public calendar of holidays followed and no longer followed; no one is shared with. `TOKI_STORE_EDIT=zones` makes an event in Tokyo's zone at ten there and one floating at nine, reads both back, shows the calendar in Los Angeles' zone (the one in Tokyo's keeping its moment, the floating one its hour), puts the zone back and puts both away by their identifiers. `TOKI_STORE_EDIT=count` counts what is named so in the next 70 days, and the calendars and lists, to see that nothing was left. Writing to the person's calendar is asked of them first.

## A motion, frame by frame

A motion is looked at in a film (`TOKI_SHOT_FILM`) and a pixel of it read in each frame (an R script with `png`): a fade runs one way from where it was to where it goes, and a value that dips or overshoots between them is a blink. The tooltip's darkening was found so: its card read 238, 241, 239, 247, then 255 over a page of 238.
