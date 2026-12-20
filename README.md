<p align="center"><img src=".github/readme.gif" alt="A press on Toki's icon in the menu bar opens the month under it. A day is chosen and shows what it holds, an event opens its details beside it, and on the Reminders tab a reminder is ticked off." width="100%"></p>

# Toki 時

*A calendar in your menu bar.*

[Download](https://github.com/alkaline-software/toki/releases/latest) · [Changelog](CHANGELOG.md)

Toki shows your events, your reminders, and the Chinese calendar's dates. Its name is Japanese for time.

Click the icon and the month opens under it. Each day has its lunar date, solar term or festival, and a dot for every calendar with something on it. Under the month is what the chosen day holds. The other tab has every open reminder, grouped by how often it repeats.

- **Events:** press one for its details, beside the calendar. Links, phone numbers and addresses in them open in the browser, the Phone app and Google Maps.
- **Reminders:** tick one off in either tab. ⌘Z takes it back.
- **Getting around:** scroll over the month, or use the arrow keys. ⌘T returns to today.
- **Pin:** keep the window open while you work in another app.
- **Settings:** which calendars and lists are shown, the day a week starts on, lunar dates, appearance, fonts, how much shows through the glass, language. Right-click the icon, or press ⌘,.

Toki reads the calendars and reminders your Mac already has, so there is no account to add. It asks for both the first time, and Settings, General shows what you allowed. What is in them stays on your Mac.

## Build it

Toki is for the Mac, macOS 14 or later. Building it needs Rust and Xcode's command line tools.

```
cargo build -p toki-app && scripts/dev-app.sh
```

## Thanks

Toki began as MiniCalendar, a Swift app forked from [MacCalendar](https://github.com/bylinxx/MacCalendar) by [bylinxx](https://github.com/bylinxx). Toki is written anew in Rust, and its history here still starts with their work. Thank you, bylinxx.

MIT licensed.
