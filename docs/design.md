# Design

How Toki looks and moves, where it is more than the standards say (`../standards/docs/design.md`, which holds for everything not here).

## Rules

- **The card is as tall as what it holds.** The month has its own weeks and no more, and the day's list its rows, up to 720 in all, past which the list scrolls. It is never shorter than the month over a day with nothing on it, on the Reminders tab too: two reminders alone made a sliver of a card. A day, a month or a tab chosen takes the card to its new height over 220 ms, its top and everything above the change where they are. This is the one place a press moves an edge (`AGENTS.md`, A press moves nothing), and only the card's foot.
- **A row opens beside the card.** An event's and a reminder's details are a window of their own at the card's left, its arrow at the row, or at its right where the screen has no room. The next press on the card puts it away, as does the list moving under it, and the calendar takes it along when it goes.
- **The head is MiniCalendar's.** Two tabs fill the card's top with the pin between them. A tab's outer corner goes round with the card's, the gap between them even all the way, and its other three are square: the person's own wish, over No sharp corners. There is no way to the settings on the card: the item's menu and ⌘, are. A newer version that waits is a line of that menu and a dot in the settings.
- **A calendar's color is the person's.** It comes from the system and marks what belongs to that calendar, nothing else. It is taken toward the ink only where it could not be told from the card (`card::seen`).
- **The bar in a row stands inside the plate's corners.** At the plate's edge it would be square past the curve.

## The accent

Rose, the one the family had free, and near the red MiniCalendar had for today. It marks today (a whole disc) and the chosen day (a pale one, a little larger, so a chosen today shows both). The person can choose another.

## The icon

A calendar's page drawn as a landscape: three ranges of hills at its foot in the accent, the nearer the deeper, and the days in the sky over them, today in the studio's amber. There is no spark, since no model works in Toki. `scripts/icon/icon.html` draws it (`VARIANT` 0) and `scripts/make-icon.sh --menubar` renders every size. Below 32 pixels the days are one row of three.

The menu bar's item is plainer than the icon and no copy of it, since all it has to say at 18 points is a calendar: a page with a solid head and two short rings, a hill and the sun in it (`icons/menubar.png`), drawn on a grid of 36 so every edge is sharp. While the calendar is open it is turned inside out, the sky solid and the hill and the sun cut out (`menubar-open.png`).

Tried and dropped: the moon on a page, the first icon; a page of days alone, which reads as any calendar's; a cherry blossom, its page lifting in the wind, which leaned too far on Japan (the three are in the page's `CANDIDATES`); hills without days, which said nothing of a calendar; and in the menu bar the icon's own drawing in one color, whose tall rings and three dots read as a deer's face.

## The card

| Part | Size |
|---|---|
| The card | 364 wide, corner 18 |
| The row over everything | 47: the tabs, 30 tall and 8 in from the card, corner 10, the pin between them |
| A day | 48 by 44; the chosen disc 42, today's 37 |
| The column a row's time stands in | 70, and up to 128 for a list with longer ones: measured in the calendar's font (`Toki::set_when_width`) |
| A row's details | 330 wide, up to 520 tall |

- **The square of a day** has the number, under it one word (the festival, else the solar term, else the lunar day), and up to three dots. The day's whole lunar date, with every festival and term, stands at the right of its name under the month.
- **An event on several days** is on each of them. Its start stands on the first and its end on the last, with "…" for the other.
- **The wheel over the month** turns it: a flick goes a month and a long one goes on (`Toki::turn_wheel`).
- **Opening** always shows today on the Calendar tab, as MiniCalendar did.

## The glass

What is behind the calendar shows through it, blurred by the system (`sys/backing.rs`), under a ground whose strength the person sets: Settings, General, Frosted glass, from none to all, 50 until they say. At none the ground is whole and nothing is blurred, and at all it keeps 15 in 100, which the words need. The calendar comes by itself while the slider is moved or a font is chosen, and goes 2.6 s after.

- The ground, the hairline round it, the blur and the shadow are the system's layers under gpui's, all cut from one outline (`bubble.rs`). gpui adds up the alpha of what it lays on something half clear, so a pale wash on a ground drawn by gpui came out gray.
- A list cut at its top has a hairline there. The fade (`edge_fade`) needs one color to fade into, and is for a whole ground alone (`card::cut_edges`).

## The fonts

The calendar and the details are in a face for every script but Chinese, Japanese and Korean, and one for those (`fonts.rs`), each the system's until the person chooses. Digits and symbols follow the one or the other, as the person says. The settings stay in the system's face.

On the font page a line stands between the studio's faces and the machine's own: the system's under "On this Mac", and under "Custom" the one the person chose, or "Not chosen". The row for Chinese, Japanese and Korean leaves the line's room, so the tiles of both stand in the same columns.

- **Every text of the two windows is a `fonts::words`.** It cuts the text where its writing changes and sets each stretch in its own face. A string handed to a box as it is has the Latin face, and its digits with it.
- **No face is carried but the wordmark's.** Each is fetched at its tile's press from the studio's font release (`toki_core::faces`, `packs.rs`), which the standards keep (`../standards/docs/fonts.md`).

## Links

What a person wrote is read once, as the details open (`detail::Said`), and everything in it that can be opened is a link:

| In the text | Opens |
|---|---|
| an address, with its scheme or without (`meet.google.com/abc`) | the browser, or the app whose scheme it is |
| an email address | a new message |
| a phone number, with what is keyed after it | the Phone app |
| a street address, and an event's place | Google Maps in the browser |
| the words of a link in notes kept as a page's source | what the link says, named in a tooltip |

The core finds the first two (`agenda::links`), and the system the next two in the forms of every country it knows (`sys::links_in`). A number just after "Meeting ID", 密码 or the like is no phone's (`agenda::not_a_phone`). A place that is a call or a room in a building is not on the map (`agenda::place_links`). `file:` and `javascript:` are never opened: what is in a calendar may come from a stranger.

## Motion

| What | How |
|---|---|
| The month | rises or sinks 8 into place, the way the months go, 240 ms |
| The chosen day's disc | slides from the day before it, 220 ms |
| The card's height, and the month's weeks | 220 ms |
| A row's details | fade in at their place over 150 ms, and out over 110 |
| A day's list | rises 6 and fades in, 240 ms |
| A ticked reminder | its mark fills, stands 420 ms, then its row folds away, and its group's name with the last row |
