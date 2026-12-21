# Design

How Toki looks and moves, where it is more than the standards say (`../standards/docs/design.md`, which holds for everything not here).

## Rules

- **The card is as tall as what it holds.** The month has its own weeks and no more, and the day's list its rows, up to 720 in all, past which the list scrolls. It is never shorter than the month over a day with nothing on it, on the Reminders tab too: two reminders alone made a sliver of a card. A day, a month or a tab chosen takes the card to its new height over 220 ms, its top and everything above the change where they are. This is the one place a press moves an edge (`AGENTS.md`, A press moves nothing), and only the card's foot.
- **A row opens beside the card.** An event's and a reminder's details are a window of their own at the card's left, its arrow at the row, or at its right where the screen has no room. The next press on the card puts it away, as does the list moving under it, and the calendar takes it along when it goes.
- **The head** is four cells across the card's top: at its ends the way to the main window (⌘O) and the pin, each a square as tall as the tabs, an icon on a cell washed whole under the pointer, its outer corner going round with the card's and the others 6; between them the two tabs, each with its icon before its name, corners 6. The cells stand apart by the room around them, 8. There is no way to the settings on the card: the item's menu and ⌘, are. A newer version that waits is a line of that menu and a dot in the settings.
- **Something new is a press away on the card**, beside the right click's menu: a plus at the end of the day's name makes an event on the day (⌘N), and the Reminders tab's first line makes a reminder, as the main window's last line does.
- **A calendar's color is the person's.** It comes from the system and marks what belongs to that calendar, nothing else. It is taken toward the ink only where it could not be told from the card (`card::seen`).
- **The bar in a row stands inside the plate's corners.** At the plate's edge it would be square past the curve.

## The main window

Toki is the calendar and the reminders at full size in a window of its own (`shell.rs`), and the card under the menu bar item is the quick look beside it. It is built as Onyx's window is, to the studio's frame (`../standards/template`): the person asked for it on December 21, 2026, with Onyx as the model.

- **An app of the Dock with an item in the menu bar**, as Onyx is: the bundle has no `LSUIElement`. A launch opens the main window, and a launch at login opens none (`sys::launched_at_login`). Closing it leaves Toki running, and a press on its Dock icon opens it again. Settings, General, Show in menu bar puts the item out of the bar or back (`sys::set_menu_bar_shown`); it is made once and kept, hidden. The item's menu has Open Toki, and ⌘O on the card does the same.
- **The frame** is the template's: a graphite frame, the sidebar on it folding to a rail with the traffic lights stacked (⌘B), and the content a card of corner 12 on a band of 4. The strip's one button beside the lights is the sidebar's.
- **The sidebar** is Emaki's: the app's icon and name at the right of its strip, then a small month (its week on a plate in the week's view, today on the accent, a dot where something is), then two cards, each with its head: Calendars, the calendars by their account, each a tick in its color that shows it or hides it; and Reminders, whose head is the list of all of them with how many are open, then Today and Scheduled, then each list, with what is open in each. Which calendars are shown is chosen once and seldom changed, so the tick alone changes it, on a plate of its own under the pointer. A press on the rest of a calendar's row chooses it, as the system's Calendar does: a plate and its name in the heavier weight, and a new event from the main window goes in it; two presses rename it where it stands (Return or a press away keeps the name, Escape leaves it). A list is chosen by a press and renamed by two the same way. A calendar followed at an address has a mark of a feed at its row's end, and one shared, either way, a mark of people. A card's head shows what it holds (the calendar in its last view, or the reminders), its words in the ink while that is shown; pressed then, it is the card's own page, all the reminders or no calendar chosen. The other card stands back whole, its head and its rows at 60%, both fading over the same moment as the view changes (`shell::DIM`), and while it stands back it is one thing to the pointer: under it the card lifts whole and takes a wash, and a press anywhere on it brings it forward as it was left, the list shown then or the calendar chosen then, and changes nothing else (`Toki::come_back`). One gone since is the card's own page. The chosen list and the chosen calendar keep their plates in the card standing back, as the place a press brings back. The calendars and the lists stand in groups under their account's name, as the system's Calendar has them, and a press on the name folds its group to it, a chevron at its end turning to say so, the rows closing from their height (all rows are one height, `ROW_H`) and the fold kept. The cards are as tall as what they hold, the reminders up to half the room, and both give way and scroll under their heads when there is not room for all. A right click, as the system's Calendar has it: on a calendar, Get Info and Rename; for one followed, Subscription Settings… and Copy URL to Clipboard; for one of the person's own in an account that shares, Sharing Settings… and, while anyone has it, Stop Sharing…; New Event in it; Show Only This Calendar, Show All Calendars, Hide or Show This Calendar; Unsubscribe or Delete; and the seven colors in a row, its own ringed, then Custom Color…, which opens the system's panel of colors. On a list the same less what lists do not have. On an account's name, New Calendar (or New List) in it and New Calendar Subscription…; on a head, what is new in the card. The File menu has New Calendar, New Calendar Subscription… and New List. A calendar's info (`info.rs`) opens beside its row in the details' window: its name, its colors, its account, the address it is followed at with a button to copy it, who shares it with the person, its notes, the people it is shared with, each with View & Edit or View Only and a way to stop, a field to add one by their address, and whether it is public; nothing is written until Done, and only what changed. Delete, Unsubscribe and Stop Sharing ask on the card first, since none can be taken back. The same card makes a calendar or a list (its name, its color, its account) and follows a calendar at an address. What the system has not been allowed yet is asked for on its card. At the foot, the person's picture and name (General, You), the studio's, kept once for every app in `~/.alkaline/you/` (`toki_core::you`, the standards' `docs/you.md`): read at launch, as the main window comes to the front and as the settings open, so a change in another app shows there; what Toki kept of its own before is handed there once (`avatar.rs`, `adopt_you`), the picture opening General, and the gear for the settings, with a dot while a newer Toki waits. Folded, the rail has the app's icon and the picture at its foot, the dot on the picture.
- The sidebar draws with the frame's theme (`shell::frame_theme`), whose ground is the frame's: a calendar's color is made to stand out from that ground (`card::seen`), and measured against the page's white in the dark frame's mode every color was lightened to white.
- **The card's strip** has the page's name with the ways to the pages beside it (⌘[ and ⌘]), then at its right the calendar's views (Day, Week, Month: ⌥⌘1 to ⌥⌘3), Today (⌘T), Calendar and Reminders (⌘1 and ⌘2, as on the menu bar's card), New (⌘N), and the day's panel (⌥⌘I). The arrows move the day chosen. While the reminders are shown, the views, Today and the panel stay where they are, quiet, and a view pressed goes back to the calendar in it. General's Day and week views puts the views away, and the calendar is the month alone; the View menu follows. New is one width for its two words (`widgets::steady_pill`), in every language, and fades from one to the other, so nothing on the strip moves as Calendar and Reminders change.
- **The month** is its weeks, each day a square with its number, its lunar day or festival, and as many things as it has room for, then how many more: an event all day on a plate of its color, one with a time after a dot, a reminder after its ring.
- **The week and the day** are the hours down the page, 48 points each, scrolled to the morning, with a band over them for what lasts all day and the reminders with no time. Each event stands from its start to its end; those at the same time stand side by side (`views::lanes`). A line marks now. Two presses on an hour make an event at its half hour.
- **The reminders** are the list chosen, in the groups the card has, each with its tick, its day (in red once past), its repeat and its list, and a line at the foot for a new one.
- **The day's panel** at the card's right is the day chosen whole: its number large, its weekday, its lunar date with its festivals and term, and everything on it.
- **A thing anywhere in the window** opens its details beside it at a press, its editor at two and its menu at a right click, in the same window the card's rows use (`detail::Beside`); from the day's panel they open over the page.
- The window keeps its own day and view (`shell::Main`), so a step in it never moves the card, and remembers its bounds, its sidebar, its view, its list and its panel (`ui_state.rs`).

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
| The row over everything | 47: 30 tall and 8 in from the card, the cells 8 apart; the main window's way and the pin at the ends, 30 square, corner 10 on the outer side and 6 on the others; the tabs between them, corner 6 |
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
| A hover's ground, a link's color, a tile's edge | 180, in and out, from wherever it stood (`widgets::lit`) |
| What a press turns on or off: a tab's wash and its words, the pin, a section's plate, a chosen tile | 180 to 200 (`Motion::amount`, `widgets::chosen`) |
| A row made or put away | grows in, or shrinks where it stood, 200 ms, an event's as a reminder's |
| A tooltip | in over 160 ms, rising 4, its card solid before its shadow; out over 120, its shadow first (`widgets::lift`) |
| A menu, the editor's list of days | in over 140, out over 110, the same way |

## Editing

Toki makes, changes and puts away events and reminders of the person's own; one of a calendar or a list that is only followed, and an event with people invited, it only shows, and the system's app is a press away (`Event::fixed`).

- **The editor is the details' window** (`edit.rs`), beside the row, or for something new beside its day's square or the top of the list. It takes the keyboard, its name selected; Tab and ⇧Tab go through the fields that take words, Return in a line saves, ⌘↩ saves from anywhere, and Escape puts away a list it dropped, then the editor. A press on the calendar leaves it open: only Save, Cancel, Escape and the calendar going put it away. Nothing typed for a name, it is called New Event or New Reminder.
- **Each thing is on a line under its name**, in a column of 68: the calendar or the list (with its color's dot), all day, the start and the end (a date that drops a list of days, a time typed as people type one: 9, 930, 9pm, 下午3点), repeat, alert, place, and the notes; a reminder has a date and a time, each with its switch, and a priority. What does not apply stands pale in its place (the times of an event all day, a reminder's time with no date), so a switch moves nothing.
- **A repeating event** has a line of its own: this time, or it and every one after.
- **A right click** on a day offers something new on it and its date to copy; on a row, to edit, copy, tick, move a reminder to today or tomorrow, open it in the system's app, and put it away; on empty room, something new. A double press on a day makes an event on it and on a row opens the editor. ⌘N makes something new on the tab showing, and the menu bar item's menu has both.
- **Put away is at once, and ⌘Z brings it back**, a notice saying so; a repeating event asks which of its times first. ⌘Z takes back ticks, new things, changes and removals in their order; a change or a removal of every future time of a repeating event clears what could be taken back, since what it replaced cannot be written again whole.
