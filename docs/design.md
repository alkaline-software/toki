# Design

How Toki looks and moves, where it is more than the standards say (`../standards/docs/design.md`, which holds for everything not here).

## Rules

- **The card is one size.** The month is always six weeks and what is under it scrolls in its own room, so no day, month or tab moves anything.
- **A row opens in its own place.** An event's and a reminder's details fold open inside its plate, one row at a time, and the list goes along when the row would pass its foot. The details were a second popover in MiniCalendar.
- **A calendar's color is the person's.** It comes from the system and marks what belongs to that calendar, nothing else. It is taken toward the ink only where it could not be told from the card (`card::seen`).
- **The bar in a row stands inside the plate's corners.** At the plate's edge it would be square past the curve.

## The accent

Rose, the one the family had free, and near the red MiniCalendar had for today. It marks today (a whole disc) and the chosen day (a pale one, a little larger, so a chosen today shows both). The person can choose another.

## The icon

A calendar's page with two rings, its head in the accent, and a moon in the studio's amber, for the month and for the lunar dates. There is no spark, since no model works in Toki. The candidate beside it, a page with two weeks of days and today in the amber, reads as any calendar's icon, and its days blur at 16 pixels (`VARIANT` in `scripts/icon/icon.html`).

The menu bar's item is MiniCalendar's badge: 22 by 16, with the edge and the corner of the system's input menu badge and a small calendar in it, filled while the calendar is open (`icons/menubar.svg`, `menubar-open.svg`).

## The card

| Part | Size |
|---|---|
| The card | 364 by 640, corner 12, shorter on a screen with less room |
| The row over everything | 44: the two tabs, the settings, the pin |
| A day | 48 by 44; the chosen disc 42, today's 37 |
| The column a row's time stands in | 70 |

- **The square of a day** has the number, under it one word (the festival, else the solar term, else the lunar day), and up to three dots. The day's whole lunar date, with every festival and term, stands at the right of its name under the month.
- **An event on several days** is on each of them. Its start stands on the first and its end on the last, with "…" for the other.
- **The wheel over the month** turns it: a flick goes a month and a long one goes on (`Toki::turn_wheel`).
- **Opening** always shows today on the Calendar tab, as MiniCalendar did.

## Motion

| What | How |
|---|---|
| The month | rises or sinks 8 into place, the way the months go, 240 ms |
| The chosen day's disc | slides from the day before it, 220 ms |
| A day's list | rises 6 and fades in, 240 ms |
| A ticked reminder | its mark fills, stands 420 ms, then its row folds away, and its group's name with the last row |
