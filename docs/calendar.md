# The calendar

What Toki shows comes from two places: the system's calendars and reminders (`sys/store.rs` in the app), and the dates themselves (`day.rs`, `almanac.rs` in the core). The app reads the system into the plain values of `agenda.rs`, and everything that decides what is shown works on those.

## Rules

- **One thread owns the system's store, and the window's never asks it.** A search of events holds its thread until it is done. Everything is asked through `Store::ask`, and nothing of EventKit's leaves that thread.
- **What the person allowed is in Settings, General, Permissions,** a row for the calendars and one for the reminders, in every state: allowed, not asked yet, or refused, where the button opens System Settings. It is read again each time the window comes in front (`settings.rs`, `permit`). General wears a dot while one is not asked for.
- **Every build is signed hardened and with `macos/Toki.entitlements`,** the dev build too. A hardened app without the calendar and reminder entitlements is refused with no question shown, and a dev build signed another way would hide it until the release.
- **An empty list of calendars is never handed to a search.** The system takes it for all of them, so with every calendar hidden nothing is searched (`Held::shown`).
- **A repeating reminder is another row once it is ticked** (`toki::row_key`): the system moves it on to its next day under the same identifier.
- **A bare executable never asks for the calendar** (`sys::bundled`). It has no words for the system's question, and the system ends an app that asks without them.
- **A leap month keeps its number and says so** (`Lunar::leap`). It shows as 闰六月 and has no festivals of its own, or 七夕节 comes twice in 2006.
- **除夕 is the day before the new year,** found by looking at the next day. The last month has 29 days in some years and 30 in others.
- **A month is its own weeks, whole** (`day::grid`): four to six, the ends of the months beside it filling the first and the last.

- **A title may be missing,** though the system's headers say it cannot be, so it is asked for as one that may (`store::title`). One with none is shown as Untitled.

## Reading

`Toki::read` (`toki.rs`) asks for the events of the month shown and the months beside it, and for the reminders. It runs at launch, each time the calendar opens, when a month comes that was not read, after a tick, and when the system says something changed while a window is open. The system's notice comes in bursts, so one read follows each. One read runs at a time.

On a Mac with nine calendars and three lists, a read took about 10 ms.

Ticking was tried on December 20, 2026 on reminders made for it and deleted after: one that does not repeat, and one a week with a time, an alarm and an end after five times, each step confirmed by a store opened fresh.

**A tick on a reminder that repeats is taken back by hand.** The system answers the tick by moving the reminder to its next day, its alarm with it and one fewer time left, and leaves a copy ticked off on the old day. Unticking the reminder then does nothing at all. So its day, start, alarms and rules are kept before the tick (`store::Was`), and ⌘Z puts them back and deletes the copy: the one thing new in its list since, of its name, ticked off and due on its old day. Where there is any doubt the copy stays, and a reminder someone has moved since is left where it is. Unticking the copy, which is the row its day shows, does the same.

## The reminders' groups

`agenda::groups` puts each open reminder in one group: one-time, overdue, how often it repeats, or later. One that repeats is for the days from its due day to the one before it is due again, and is overdue only once those have passed. MiniCalendar had no group for a daily one, or one every three weeks or two months, and left it out while it was due.

## The dates

The lunar dates are ICU4X's, which carries the Purple Mountain and Hong Kong observatories' tables to 2100. The system's own Chinese calendar differs in one month of each of 1914, 1916, 1920, 2057 and 2097, where the new moon falls close to midnight, and gives a day 0 in the last two.

The solar terms are worked out from the sun's longitude at each midnight in China. The short formula in common use needs a list of exceptions, and its leap-day correction is another for January and February; MiniCalendar had neither right, so 立春 was a day early in most leap years. A term that falls within a minute or so of midnight (立春 of 2083) is uncertain for anyone, since the earth's turning is not known that far ahead.

`toki-core almanac 1901 2100` prints a line a day, to hold against another calendar.
