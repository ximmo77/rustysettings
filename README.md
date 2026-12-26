# RustySettings

Windows' Settings in a native Rust window, with real glass.

![Display settings in RustySettings](docs/display.png)

![Colours in RustySettings](docs/colours.png)

It reads and writes through the same Windows components as the Settings app, so what you change here is changed in Windows. The names of the settings come from Windows, in your display language. The app's own words are in English and German.

## What it does

- Nearly 2,000 entries on about 150 pages: System, Bluetooth & devices, Network, Personalisation, Apps, Accounts, Time & language, Gaming, Accessibility, Privacy, Windows Update
- Arrange, rotate and scale monitors, HDR, refresh rate, main display. Changes are on trial and go back after 15 seconds unless you keep them
- Overviews like in Windows: connection and data usage, wallpaper, account, clock, last update check, with switches for WiFi, Bluetooth, hotspot and flight mode
- Small animations like in Windows; they follow Windows' own animation setting
- Volume of each app, start-up apps, uninstalling apps, wallpaper, power plans, app permissions
- Search over all settings
- HyperGlass, Mica or a plain window, dark and light
- Optional: opens with Win+I, entry in the Start menu. Both are off at first, and turning them off removes everything again

Security pages and work accounts are only shown. Passwords are entered in Windows' own windows only. The app's own code makes no network connections.

## Build

Windows 11 and a current Rust with the MSVC tools:

```
cargo build --release -p rustysettings
```

The program is `target\release\rustysettings.exe`. `rustysettings.exe display` or `rustysettings.exe ms-settings:display` opens a page directly.

## How it is built

- `crates/engine` talks to Windows' setting handlers (`SettingsHandlers_*.dll`). They run in a process of their own, so a crash there does not take the window with it
- `crates/app` is the window, the pages and the search
- `crates/glass` is HyperGlass from rustyfiles
- `tools/layout.py` makes `crates/app/layout.json`, the list of pages and settings

The app keeps its settings in `%APPDATA%\RustySettings` and a cache in `%LOCALAPPDATA%\RustySettings`.

## Credits

The look and the glass come from [rustyfiles](https://github.com/gelenmedya/rustyfiles) by Özer Güzel (gelenmedya): the HyperGlass engine in `crates/glass`, and the design of the switches, sliders, lists and the gliding lens. The window toolkit is their GPUI fork [rf-gpui](https://github.com/gelenmedya/rf-gpui). Thank you!

rustyfiles is under the MIT license, see [LICENSE-rustyfiles](LICENSE-rustyfiles).

## License

MIT, see [LICENSE](LICENSE). Not made or endorsed by Microsoft.
