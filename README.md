<p align="center"><img src="crates/toki-app/assets/icon/icon-256.png" alt="Toki's icon: a calendar's page with its days in the sky over a range of hills." width="128"></p>

# Toki

A calendar in the Mac's menu bar, with your events, your reminders, and the Chinese calendar's dates. Toki (時) is Japanese for time.

Click the icon and the month opens under it. Each day has its lunar date, solar term or festival, and a dot for every calendar with something on it. Under the month is what the chosen day holds. The other tab has every open reminder, grouped by how often it repeats.

- **Events:** press one for its details, beside the calendar. Links, phone numbers and addresses in them open in the browser, the Phone app and Google Maps.
- **Reminders:** tick one off in either tab. ⌘Z takes it back.
- **Getting around:** scroll over the month, or use the arrow keys. ⌘T returns to today.
- **Pin:** keep the window open while you work in another app.
- **Settings:** which calendars and lists are shown, the day a week starts on, lunar dates, appearance, fonts, how much shows through the glass, language. Right-click the icon, or press ⌘,.

Toki reads the calendars and reminders your Mac already has, so there is no account to add. What is in them stays on your Mac.

## Build it

Toki needs macOS 14 or later, Rust and Xcode's command line tools.

```
cargo build -p toki-app && scripts/dev-app.sh
```

## Thanks

Toki began as MiniCalendar, a Swift app forked from [MacCalendar](https://github.com/bylinxx/MacCalendar) by [bylinxx](https://github.com/bylinxx). Toki is written anew in Rust, and its history here still starts with their work. Thank you, bylinxx.

MIT licensed.
