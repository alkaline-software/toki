# Handoff

Updated on December 20, 2026. Delete this file, and the line in `AGENTS.md` that points to it, once what is here is done or its facts have moved into `docs/`.

## What it is for

The person wants MiniCalendar (a Swift menu bar calendar, in this repository at the tag `v1.6.2`) moved to Rust and GPUI as an app of its own, Toki. Other apps called Toki exist; they were told and do not mind.

## Where it stands

The app does what MiniCalendar does, with its settings, icon, eight languages and docs (`docs/design.md`, `docs/calendar.md`). The repository is MiniCalendar's, renamed, with its history and releases; the port is on the branch `v1.7.0-rust-gpui`, and `main` still holds the Swift app.

## What is left

1. **The person's own look at it:** the wheel over the month, the keys, and the new look of December 20 (the tabs, the glass, the details beside the card, the fonts).
2. **Undoing a tick on a reminder that repeats.** Never tried (`docs/calendar.md`, Reading). The person agreed to one test, on a reminder that does not repeat, and it was done; another needs asking.
3. **The README's picture.** `scripts/readme/readme.html` still draws the template's window, and `.github/readme.gif` is the template's. The README shows the icon until then.
4. **The fonts** are fetched from the `fonts-v1` release of `alkaline-software/standards`, which has to be published before Toki is (`../standards/docs/fonts.md`).
5. **The release's pictures** (`scripts/dmg/`, `scripts/splash/`): look at them in Toki's accent.
6. **The release, v1.7.0:** then point the people on MiniCalendar to Toki through `appcast.xml` (`docs/release.md`). They will be asked for calendar access again, since the bundle id is new. After it, change MiniCalendar to Toki on the organization's profile (`../.github/profile/README.md`, with its icon).

Ideas for later, not asked for: making events in Toki (MiniCalendar only reads them), and a day in Toki opening that day's note in Onyx.
