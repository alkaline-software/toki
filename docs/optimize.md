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
