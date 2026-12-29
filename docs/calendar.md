# The calendar

What Toki shows comes from two places: the system's calendars and reminders (`sys/store.rs` in the app), and the dates themselves (`day.rs`, `almanac.rs` in the core). The app reads the system into the plain values of `agenda.rs`, and everything that decides what is shown works on those.

## Rules

- **Dates go to and from the system in the Gregorian calendar, never the person's own** (`store::gregorian`, `sys::moment_in`, `sys::seconds_in`). `NSCalendar::currentCalendar` is the calendar chosen in the Mac's Language & Region: on a Mac set to the Buddhist, Japanese or Chinese calendar its year 2026 is another year, and a start, an end or a due day written through it lands there. A reminder's due day kept in another calendar is read back in the Gregorian (`store::due`). `tests/dates.rs` holds the day arithmetic at a year's turn, a leap day and a month's end.

- **One thread owns the system's store, and the window's never asks it.** A search of events holds its thread until it is done. Everything is asked through `Store::ask`, and nothing of EventKit's leaves that thread.
- **What the person allowed is in Settings, Accounts.** The calendars and the reminders' lists stand there once they are given, and until then a row with the one thing to do: Allow, or after a refusal Open System Settings. It is read again each time the window comes in front (`settings.rs`, `permit`). Accounts wears a dot while one is not asked for.
- **Every build is signed hardened and with `macos/Toki.entitlements`,** the dev build too. A hardened app without the calendar and reminder entitlements is refused with no question shown, and a dev build signed another way would hide it until the release.
- **A change another app makes is read for every window that shows the calendar**: the store's `EKEventStoreChangedNotification`, settled, reads again while the card, the main window or the settings is open (`Toki::new`). It was read for the card and the settings alone, and the main window kept what it had until it was opened again (December 21, 2026).
- **Today moves on when the system says the day changed** (`sys::on_day_changed`: `NSCalendarDayChangedNotification`, at midnight or at waking when the day changed in sleep, `NSSystemTimeZoneDidChangeNotification`, and `NSCurrentLocaleDidChangeNotification` for the region and the 24-hour time); `Toki::day_changed` moves today and a day chosen that was today, and reads again what the windows open show. The clock is never asked on a timer: the card asked it every 30 seconds, 2,880 times a day and up to 30 seconds late (December 21, 2026).
- **An empty list of calendars is never handed to a search.** The system takes it for all of them, so with every calendar hidden nothing is searched (`Held::shown`).
- **A repeating reminder is another row once it is ticked** (`toki::row_key`): the system moves it on to its next day under the same identifier.
- **A repeating reminder put away asks which, as an event does** (as the person asked, December 22, 2026, as the system's Reminders does): Delete This Reminder skips this time, the reminder moved on to its next (`Held::skip`: the tick the system answers by moving it on, and the ticked copy that tick leaves put away, so nothing ticked is left), and ⌘Z brings that time back (`Held::unskip`); Delete All Future Reminders puts the reminder away. Made-up days move it by its repeat (`Due::next`).
- **A bare executable never asks for the calendar** (`sys::bundled`). It has no words for the system's question, and the system ends an app that asks without them.
- **A leap month keeps its number and says so** (`Lunar::leap`). It shows as 闰六月 and has no festivals of its own, or 七夕节 comes twice in 2006.
- **除夕 is the day before the new year,** found by looking at the next day. The last month has 29 days in some years and 30 in others.
- **A month is its own weeks, whole** (`day::grid`): four to six, the ends of the months beside it filling the first and the last.

- **A title may be missing,** though the system's headers say it cannot be, so it is asked for as one that may (`store::title`). One with none is shown as Untitled.

## Reading

Every reminder is read, those ticked off too, with a day or without: its day shows one that had a day, and its list has them all under Completed.

`Toki::read` (`toki.rs`) asks for the events of the month shown and the months beside it, and for the reminders. It runs at launch, each time the calendar opens, when a month comes that was not read, after a tick, and when the system says something changed while a window is open. The system's notice comes in bursts, so one read follows each. One read runs at a time.

On a Mac with nine calendars and three lists, a read took about 10 ms.

Ticking was tried on December 20, 2026 on reminders made for it and deleted after: one that does not repeat, and one a week with a time, an alarm and an end after five times, each step confirmed by a store opened fresh.

**A tick on a reminder that repeats is taken back by hand.** The system answers the tick by moving the reminder to its next day, its alarm with it and one fewer time left, and leaves a copy ticked off on the old day. Unticking the reminder then does nothing at all. So its day, start, alarms and rules are kept before the tick (`store::Was`), and ⌘Z puts them back and deletes the copy: the one thing new in its list since, of its name, ticked off and due on its old day. Where there is any doubt the copy stays, and a reminder someone has moved since is left where it is. Unticking the copy, which is the row its day shows, does the same.

## Writing

The editor writes through `Held::save_event`, `remove_event`, `save_reminder` and `remove_reminder` (`sys/store.rs`), from a draft (`toki_core::edit`). Several made by one press, a calendar file's, are written in one job (`Toki::run_together`).

- **Only what changed is written** (`EventDraft::changed`). A field the editor does not show, a second alarm, a place picked on a map, people, stays as the system has it.
- **An occurrence is found by its identifier and its start**: every time of a repeating event has the series' identifier.
- **An event with people invited is not written**: a change or a removal would be sent to them, which is the system's app's to ask about.
- **A reminder's time is a time to be told at**: given a time, it is told at it, or as many minutes before as its alert says, one alarm at a moment, as the system's Reminders writes it; a day with no time has none. Its alert is read from its first alarm (`store::reminder_alert`).
- **A rule is the whole of it** (`ics::Rule`, `toki_core::repeat`): how often, every how many, which weekdays, the day of the month or its place in it (the last Sunday), and when it ends. It is read from the system and written to it whole (`store::rule_of`, `store::rule`), so an event's rule from a calendar file or from another app is kept as it is while the editor names it. The system keeps the times of a repeating event; `Rule::days_from` works them out for what the system does not say (the times one was taken out of, for a file) and for the made-up days.
- **An event carried takes its rule along** (`EventDraft::carry`): a weekly one of Tuesdays carried to a Thursday, it and every one after, is one of Thursdays.
- **A link is written as the web's**: one typed with no scheme is given `https` (`store::link`).
- **A moment becomes a date through the system's calendar** (`store::date`), so a day of summer time counts its own hours.
- **An event's time zone is written first, then its times on that zone's clocks** (`EventZone`): its own zone named, the zone shown for one that keeps it, none for one that floats, whose hours the system then keeps in whatever zone is shown. The hours of one in its own zone are made by a calendar set to that zone (`sys::seconds_in`), and read back the same way for the editor (`sys::moment_in`, `sys::event_draft`). An event read keeps the system's zone for it (`Event::zone`, none when it floats). A moment on the person's clock is worked out for its own hour (`sys::at`, `mktime`), so a time after the change to or from summer time is not an hour off.
- Tried on December 21, 2026, by `TOKI_STORE_EDIT=zones` on the person's calendar: one in Tokyo's zone at 10:00 there read back in that zone at 12:00 in Melbourne; one floating at 09:00 read back with no zone; with the calendar shown in Los Angeles' zone the first stood at 17:00 the day before (the same moment) and the floating one still at 09:00; both put away by their identifiers, and a count after found none named Toki test left.

Tried on December 21, 2026, by `TOKI_STORE_EDIT=1` (`docs/probing.md`) four times: an event made, changed (its name, an hour on, an alert, its place kept, its identifier the same) and put away; a weekly one, one of its times changed alone, the third and on put away, then all; a reminder made, given a time with its alarm, a priority, a note and a monthly repeat, and put away. Each made a month away, named "Toki test", found by the identifier its making gave back, and put away at the end whatever happened; a count after found none left. The first run counted the weekly event's times by identifier alone and found one fewer: the time changed alone may for a moment carry another, so it is counted by its name too.

## The calendars themselves

The sidebar makes, renames, colors, shares, follows and puts away calendars and lists through `Held::new_source`, `change_source`, `subscribe` and `remove_source` (`sys/store.rs`), from a `SourceChange` of only what differs (`Source::changes`), driven by `sources.rs` and the info card (`info.rs`).

- **Sharing, following at an address and making a calendar public are not in the system's published interface.** EventKit has them on its own objects: a calendar's `sharingStatus` (0 not shared, 1 shared by the person, 2 shared with them), `sharees`, `addSharee:` and `removeSharee:` with `EKSharee` (`shareeWithName:emailAddress:`, an access of 1 to view and 2 to edit, a status of 1 invited, 2 accepted, 3 declined), `subcalURL` and `setSubcalURL:`, `isPublished` and `publishURLString`, `notes`; and on the store, `getSubscribedCalendarsSourceCreateIfNeededWithError:` for the account calendars followed at an address are kept in. Each is asked only where the object answers to it (`store::answers`), and what is not answered is not offered, so a later system that drops one loses the line, never the app.
- **A list of reminders refuses the question of its sharing with an exception,** though it says it answers: `sharedOwnerName` on one ended the calendar's thread. A list is read for its name, color and account alone, and every such question is asked inside `objc2::exception::catch` (`store::read`), as every job on the store's thread is: an exception ends the job, whose asker hears nothing, and the calendar goes on.
- **Who shares a calendar with the person is its owner only when `sharingStatus` is 2.** Every iCloud calendar has an owner's name, the person's own among them.
- **An address is followed as the web's** (`agenda::subscription_url`): `webcal` is read as `https`, and one with no scheme is given it. A calendar followed and not named takes the last part of its address.

Read on December 21, 2026 from the person's calendars as counts (`TOKI_STORE`): nine calendars, two followed with their addresses, one shared by the person with one invited, two shared with them; three lists.

## The reminders' groups

`agenda::groups` puts each open reminder in one group: one-time, overdue, how often it repeats, or later. One that repeats is for the days from its due day to the one before it is due again, and is overdue only once those have passed. MiniCalendar had no group for a daily one, or one every three weeks or two months, and left it out while it was due.

## The dates

The lunar dates are ICU4X's, which carries the Purple Mountain and Hong Kong observatories' tables to 2100. The system's own Chinese calendar differs in one month of each of 1914, 1916, 1920, 2057 and 2097, where the new moon falls close to midnight, and gives a day 0 in the last two.

The solar terms are worked out from the sun's longitude at each midnight in China. The short formula in common use needs a list of exceptions, and its leap-day correction is another for January and February; MiniCalendar had neither right, so 立春 was a day early in most leap years. A term that falls within a minute or so of midnight (立春 of 2083) is uncertain for anyone, since the earth's turning is not known that far ahead.

`toki-core almanac 1901 2100` prints a line a day, to hold against another calendar.
- **What the system hands over** (`arrive.rs`, `toki_core::ics`): a calendar file and a `webcal:` address, both in Info.plist and in `scripts/dev-app.sh`'s copy of it. Nothing is written before the person says so. One event opens in the editor on its day, several are on a card with one calendar for them all, one that is there already is said to be, one called off too, and an address opens the card a calendar is followed from. What comes waits (`show_arrived`) for the window, the calendars and an editor in use. A repeating event's rule is kept whole. EventKit writes no invited people and no `UID`, so those are lost, and a file is known to have been added by its title and start.
- **What goes out** (`share.rs`, `toki_core::ics::write`): an event, or a calendar whole (twenty years back and ten on), as a calendar file. An event's hours are on its own zone's clocks, with the zone's turns beside them; a repeating event is there once, by its rule, with the times it was taken out of and those changed after it. A copied event is its words to every other app and such a file to Toki, which pastes it on the day chosen, at its hour and in its calendar.
- **An invitation is answered in the system's Calendar.** EventKit gives no way to: "EventKit cannot add participants to an event nor change participant information" (Apple's `EKParticipant`), and an event's `attendees` is read only. So Answer in Calendar, in the details and on the row's menu, opens Calendar on the event (`Toki::answer_in_calendar`, `ical://ekevent/<id>?method=show&options=more`, a repeating one's time before its identifier). The address is not in Apple's documentation: where it stops working, Calendar opens without the event.

## The made-up store

A script's copy with `sample` has no store: what is done to an event is done to the made-up days (`stand.rs`), which act as the system does. A repeating event has a time on each day its rule falls on, one changed alone stands by itself, and a change of every one after parts the row in two. The editor, a drag, a paste, a file put in and ⌘Z are all tried there, with nothing of the person's calendar near.
