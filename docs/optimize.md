# Optimization

About keeping Toki fast and light: the three aims of a pass, how one is done, and the record that makes each pass start where the last one stopped: `records/optimize.csv`, read and written with `scripts/records.R` (the standards' `docs/optimize.md`, The record). What the engine, the toolkit and the shared crates cost is in the standards' own record.

## Rules

- **A pass has three aims:** the best speed; the least use of the computer (CPU, memory, power, wakeups, disk, network, processes); and nothing the app does lost. The third is never traded for the other two.
- **Measured before and after,** with a stopwatch in a copy or a throwaway test, taken out when done (`docs/probing.md`, Measuring). The numbers go in the record.
- **Incremental.** A pass asks the record for the last one and looks only at what changed since its commit, plus what is `left`. With no row, the pass covers everything.
- **A row's call runs once a row a frame,** and a lookup made at every frame is answered from memory: the app's own writes go into the memory as they go to the disk, and the disk is looked at no more than every half second for another process's write.
- **A path is a name, not a look at the disk.** Whatever the path's root once did to the disk is done once a run.
- **A frame costs what it lays out,** far more than what Toki works out for it. A page of many small parts is painted on one canvas, and the pointer's place says which part it is over (`pages.rs`, `widgets::point_at`): the year laid out 1,800 elements a frame. Rows away from what shows are boxes of the height they were last drawn at (`card::Seen`, `PANEL_AROUND`).
- **What is on a day is asked of `by_day::ByDay`,** never by going through every event and reminder: a month asks for 42 days a frame. The lists are `Watched`, which says by itself that they changed.
- **What is found among the events or the reminders is kept with their last change** (`Watched::change`): the search's list (`Toki::search_found`) and the reminders ticked off (`Toki::completed_reminders`). A frame, a hover and an arrow key each ask for it, and the ticked off ones only grow in number.
- **What is typed is written down once it is still** (`begun.rs`), and every four seconds for one who types on: each write waits for the disk to have it whole.
- **A save reads the calendar once.** The page goes to the day saved to with its own reading held (`Toki::reads_held`), since the one after the write takes that day along.
- **A search asks an event for its words alone** (`Held::search`), and reads whole the ones that have them; one that another letter has made old is passed over.
- **What the system answers is kept until it says the answer changed** (`sys::kept`, let go in `forget_dates`): a zone's name, the languages, the first day of the week, how a time is written. Each is a call into the system, and a frame asked the same many times.

## A pass

1. `Rscript scripts/records.R optimize`: the last pass's commit and what is left. With none, take everything.
2. List what is new since its commit.
3. Find the hot paths: what `render` and each row call, clocks that wake with nothing to move, waits on the main thread, loops and what each turn costs, what grows with use.
4. Time each suspect.
5. Fix the cause where every caller goes through.
6. Time it again.
7. Check nothing is lost: `cargo test -p toki-core -p toki-app`, and a probe copy of each part changed.
8. Write the rows (`Rscript scripts/records.R optimize --add …`), and what was learned as a rule above.
