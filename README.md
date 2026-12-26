# RustySettings: the Windows 11 Settings app, rewritten in Rust

RustySettings is a free, open-source alternative to the Windows Settings app. It is a native Rust app with a real glass look, with nearly 2,000 settings on about 150 pages and a search over all of them.

![RustySettings display page: arrange monitors, scale, resolution, refresh rate and HDR on Windows 11](docs/display.png)

![RustySettings colours page: accent colour, dark mode and transparency effects](docs/colours.png)

It reads and writes through the same Windows components as the Settings app, so what you change here is changed in Windows. The names of the settings come from Windows, in your display language. The app's own words are in English and German.

## Download

Get `rustysettings-windows-x64.zip` from the [latest release](https://github.com/ximmo77/rustysettings/releases/latest), unpack it and start `rustysettings.exe`. There is nothing to install. The program is not signed, so Windows may warn at the first start.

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

## Questions

**Can it replace the Windows Settings app?** For most things. If you want, Win+I opens RustySettings instead. Windows' own Settings stay installed, and turning the switch off brings them back. Security pages and work accounts are only shown.

**Is there a download?** Yes, under [Releases](https://github.com/ximmo77/rustysettings/releases/latest). You can also build it yourself, see above.

**Are the changes real?** Yes. It uses the same Windows components as the Settings app, so a change here is a change in Windows.

**Does it send any data?** The app's own code makes no network connections.

**Which Windows and languages?** Windows 11. The names of the settings are in your display language, the app's own words in English and German.

## Auf Deutsch

RustySettings ist eine kostenlose Open-Source-Alternative zur Einstellungen-App von Windows 11, geschrieben in Rust: fast 2.000 Einstellungen auf rund 150 Seiten, mit Suche und echtem Glas-Look.

## See also

[RustyTasks](https://github.com/ximmo77/rustytasks): the Windows 11 Task Manager, rewritten in Rust in the same style.

## Credits

The look and the glass come from [rustyfiles](https://github.com/gelenmedya/rustyfiles) by Özer Güzel (gelenmedya): the HyperGlass engine in `crates/glass`, and the design of the switches, sliders, lists and the gliding lens. The window toolkit is their GPUI fork [rf-gpui](https://github.com/gelenmedya/rf-gpui). Thank you!

rustyfiles is under the MIT license, see [LICENSE-rustyfiles](LICENSE-rustyfiles).

## License

MIT, see [LICENSE](LICENSE). Not made or endorsed by Microsoft.
