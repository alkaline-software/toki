<p align="center"><img src=".github/readme.gif" alt="In Toki's window a day of the month is chosen and the panel beside it shows the day, an event's details open, the day's weather unfolds into its hours, and the page turns to the year. Then a press on Toki's icon in the menu bar opens the month under it, its Reminders tab is chosen and a reminder is ticked off." width="100%"></p>

# Toki 時

*Your calendar, and the month in your menu bar.*

[Download](https://github.com/alkaline-software/toki/releases/latest) · [Changelog](CHANGELOG.md)

Toki shows your events, your reminders, and the Chinese calendar's dates, in a window of its own and under an icon in the menu bar. Its name is Japanese for time.

The window has the day, the week, the month and the year, with the sidebar's small month and your calendars at the left and a panel at the right with the day's weather and what it holds. The menu bar's icon opens the month from any app, with the chosen day's events under it and every open reminder on its other tab.

- **Events:** press one for its details. Links, phone numbers and addresses in them open in the browser, the Phone app and Google Maps. Make, change and delete events, with their time zone, repeats and alerts, drag one to another day or time, and undo with ⌘Z.
- **Reminders:** tick one off in place, skip one occurrence of a repeating one, or make a new one.
- **Calendars:** show or hide them, make, rename and recolor them, share them, and subscribe to public ones. Import `.ics` files, export an event or a whole calendar, and print any page.
- **Weather:** in your time zone's city or one you choose, the day's forecast and its hours beside the calendar, the weather of the past year, and the year's temperatures by month.
- **Getting around:** the scroll wheel, ⌘← and ⌘→ turn a page, ⌘1 to ⌘4 are the day, the week, the month and the year, and ⌘T returns to today.
- **Settings:** the calendars and lists shown, the day a week starts on, 12 or 24 hours, the alert new events begin with, lunar dates, units, appearance, fonts, language, and whether the menu bar icon is there.

Toki reads the calendars and reminders your Mac already has, so there is no account to add. It asks for both the first time, and Settings, Accounts shows what you allowed. What is in them stays on your Mac. For the weather, Toki sends the location of your time zone's city, or of the one you chose, to MET Norway and NASA POWER. As you type a city's name in Settings, the name goes to Open-Meteo, which finds it. Nothing else is sent.

## Build it

Toki is for the Mac, macOS 14 or later. Building it needs Rust and Xcode's command line tools.

```
cargo build -p toki-app && scripts/dev-app.sh
```

## Acknowledgments

Toki is built on the work of others. Our thanks to the people behind:

- **[MacCalendar](https://github.com/bylinxx/MacCalendar)** by [bylinxx](https://github.com/bylinxx). Toki began as MiniCalendar, a Swift app forked from it. Toki is written anew in Rust, and its history here still starts with their work. Thank you, bylinxx.
- **[GPUI](https://github.com/zed-industries/gpui)** by Zed Industries, which draws every window, and **[GPUI Kit](https://github.com/longbridge/gpui-kit)** by Longbridge, the controls in it. Toki carries copies of both with changes of its own.
- **[ICU4X](https://github.com/unicode-org/icu4x)** by the Unicode Consortium, for the calendars, and **[objc2](https://github.com/madsmtm/objc2)** by Mads Marquart and Steven Sheldon, for the calls to macOS.
- **[MET Norway](https://api.met.no)** and **[NASA POWER](https://power.larc.nasa.gov)**, for the weather, and **[Open-Meteo](https://open-meteo.com)** and **[GeoNames](https://www.geonames.org)**, for finding a city by its name.
- **[Kubai Icons](https://icons.kubai.design)**, the icons, with ours drawn in their hand, and **[Catppuccin's icons for VS Code](https://github.com/catppuccin/vscode-icons)**, for which file wears which.

Where each is used, with its license, is in [the attribution](docs/attribution.md) and [the notices](crates/toki-app/assets/licenses.txt).

MIT licensed.
