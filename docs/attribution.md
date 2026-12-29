# Attribution

Code and ideas taken from others, with their notices. The crates linked in, the faces and the icons have theirs in `crates/toki-app/assets/licenses.txt`, which `scripts/licenses.R` gathers, with this page at its head, and the app shows (Settings, About, Licenses).

- **GPUI** (https://github.com/zed-industries/gpui), Apache-2.0, Copyright Zed Industries, Inc. What draws every window: a changed copy, with the changes in `vendor/gpui/UPSTREAM.md`.
- **GPUI Kit** (https://github.com/longbridge/gpui-kit, gpui-component before), Apache-2.0, Copyright 2024 - 2026 Longbridge. The controls: a changed copy, with the changes in `vendor/gpui-component/UPSTREAM.md`. Its text view, which draws markdown that is only read, is the one from before 1.1.0 and has gone its own way since.
- **MacCalendar** (https://github.com/bylinxx/MacCalendar), by bylinxx. Toki began as MiniCalendar, a Swift app forked from it, and is written anew in Rust.
- **Kubai Icons** (https://icons.kubai.design), MIT. The window's icons, the studio's set (`crates/icons`), with the license beside them in its `assets/`; the weather's are drawn from them in layers.
- **Catppuccin's VS Code icons** (https://github.com/catppuccin/vscode-icons), MIT. Which file and which folder wears which icon in the file browser.
- **MET Norway** (https://api.met.no), CC BY 4.0. The forecast, fetched as it is shown.
- **Open-Meteo** (https://open-meteo.com), CC BY 4.0, with the names of **GeoNames** (https://www.geonames.org), CC BY 4.0. The search for the weather's city, asked as a name is typed in Settings.
- **NASA POWER** (https://power.larc.nasa.gov). The past year's weather, fetched as it is shown.
