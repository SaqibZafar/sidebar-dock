# Sidebar Dock

A light, always-on dock for Windows 11. It shows your PC's processor, memory, graphics, running apps, network and drives at the edge of your screen, and, if you add them, prayer times, weather, your calendar, notes, timers and more.

It is a native program written in Rust and drawn with Direct2D. There is no browser, web view or separate runtime inside: one file, about 2.5 MB including a list of 34,000 cities and 16 languages.

![Sidebar Dock on the desktop, pinned, and its settings](docs/screenshot.png)

Sidebar Dock was called Gads up to version 0.3.0. Running the new version moves an old Gads install over, settings included.

## What it does

The dock is a column of widgets. These are on when you first run it:

| Widget | Shows |
|---|---|
| **Processor** | Load, live clock speed, one minute of history, and every thread |
| **Memory** and **Graphics** | Memory in use, graphics load and temperature |
| **Apps** | Every process grouped by app, sortable by processor or memory use, with a button to end one |
| **Network** | Download and upload speed, session totals, local address, and public address on request |
| **Drives** | Free space, plus live read and write speed for each drive |

These are off until you add them in **Settings > Widgets**:

| Widget | Shows |
|---|---|
| **Prayer times** | Countdown to the next azan, all six times, and the sun's path on a sky that changes through the day |
| **Weather** | The temperature and sky now, the next hours and the days ahead, from Open-Meteo or MET Norway |
| **Calendar** | The month, with Hijri dates if you want them, and your next events from an Outlook.com, Google or iCloud calendar link |
| **Notes** | A few lines of your own text |
| **To-do** | A short list of tasks to tick off |
| **Qibla and sun** | The direction and distance of the Kaaba, sunrise and sunset, and on the large card the moon's phase and the length of the day |
| **Timer** | A focus countdown, a stopwatch, and the days left until a date you pick |
| **World clocks** | Up to six cities, with the time there and whether it is day or night |
| **Markets** | A short watchlist of currencies, crypto coins and shares, with the day's change and a trend line |
| **Now playing** | What any app is playing, with previous, play/pause and next |
| **Battery** | How full it is, whether it is charging, and how long it will last |
| **Power plan** | Switch between your Windows power plans, including any you have made, with one click |

Click a widget's name in **Settings > Widgets** to add it to the dock or take it off. Widgets with their own settings, such as Weather or Markets, show them on the settings page while they are on the dock.

### Sizes and arranging

Widgets sit on a grid of one to four columns. Each comes in three sizes: small (one column), medium (two columns) and large (two columns, taller, with more detail). On a one-column bar every widget is small.

- **Move a widget:** drag it by any part that is not a button, and drop it where you want it: on another widget, or in an empty space such as the free column beside a small one.
- **Resize a widget:** drag its edges, as you would a window's. A side edge makes it narrow (one column) or wide; the bottom edge makes it shorter or taller; a bottom corner does both. The edge lights up when you can grab it.
- **Right-click a widget** to choose its size, move it to the top, or hide it.
- **Change the number of columns:** drag the bar's inner edge, or use **Settings > Position > Width**.
- **Arrange widgets** (at the bottom of **Settings > Widgets**) outlines every widget and shows its place in the order.

### Three ways to place it

- **Pinned:** reserves a strip at the left or right edge of a screen, the way the taskbar does. Maximised windows stop at the dock instead of covering it.
- **On desktop:** separate cards that sit on your wallpaper, behind your windows.
- **Window:** a floating panel that stays on top.

Drag the dock by its clock to pull it off an edge. Drop it at an outer edge of your screens to pin it again.

### Appearance

- **Theme:** Dark, Light, Windows (follows Windows' light or dark mode and its contrast themes) or Contrast.
- **Style:** Cards, Flat or Minimal.
- **Size:** 100%, 115% or 130%. Everything on the dock grows together.
- **Background:** Solid, Frosted (blurred glass) or Clear. Frosted and Clear have light, medium and dark tints.
- **Animation:** a switch for the few small things on the cards that move, such as the sun's rays on the prayer card. Turn it off and nothing moves.

### Clock and text

Pick colours for the time and the date, and an accent colour for charts, bars and switches. The clock can be 12- or 24-hour and can show seconds.

### Languages and fonts

Sidebar Dock is in 16 languages: English, Arabic, Urdu, Persian, Turkish, Indonesian, Malay, Bengali, Hindi, French, Spanish, German, Portuguese, Russian, Chinese (Simplified) and Japanese. It starts in your Windows language if it has it. Arabic, Urdu and Persian are laid out right to left. In Arabic and Persian you can choose the language's own digits or 0–9.

**The translations other than English were written by machine and have not been checked by native speakers.** If you see a mistake, please [open an issue](https://github.com/SaqibZafar/sidebar-dock/issues) or send a fix; see [Translating](#translating) below.

Each language has its own font, under **Settings > Language > Font**. Geist is built in. You can also choose any font already on your PC that suits the language, or any Google font that supports it, from a list you can search. Choosing a Google font that is not on your PC downloads it once.

## Install

1. Download `SidebarDock.exe` from the [latest release](https://github.com/SaqibZafar/sidebar-dock/releases/latest).
2. Run it. The dock appears at the right edge of your right-most screen.
3. To keep it, click the gear, then **Install on this PC**.

Installing needs no administrator rights. It copies the program to `%LOCALAPPDATA%\Programs\SidebarDock`, adds a Start menu entry, and starts Sidebar Dock when you sign in. You can turn off starting at sign-in from the same settings page.

The program is not code-signed, so Windows may warn about an unknown publisher the first time you run it.

**To remove it,** use **Uninstall** in the dock's settings, or Windows **Settings > Apps**.

## Using it

| To do this | Do this |
|---|---|
| Open settings | Click the gear |
| Change the mode | Click the icon beside the gear, or right-click the dock |
| Add or remove a widget | **Settings > Widgets**, then click its name |
| Move or resize widgets | Drag a widget to move it; drag its edges to resize it |
| Change the number of columns | Drag the bar's inner edge, or **Settings > Position > Width** |
| Sort apps | Click **CPU** or **Memory** above the list |
| End an app | Click **×** on its row, then **End** |
| Move the dock | Drag it by the clock |

Ending an app closes all of its processes immediately, so unsaved work in it is lost. Core Windows processes have no **×**.

## Prayer times

Times are calculated on your PC, with no internet connection.

- **Off until you want it:** prayer times start off. Add the **Prayer times** widget to turn them on. The first time you do, Windows asks once for your location. Refuse and it uses New York City until you pick your city.
- **Location:** choose a country and city from 34,000 cities worldwide (every city of 15,000 people or more), or turn on **Detect location** to use Windows location services. The country and city lists can be searched by typing. Detection runs when you turn it on and every 3 hours after; your position stays on your PC.
- **Methods:** 18 in all: Karachi, Muslim World League, North America (ISNA), Egypt, Umm al-Qura, Gulf region, Dubai, Kuwait, Qatar, Singapore, Malaysia (JAKIM), Indonesia (Kemenag), Turkey (Diyanet), France (UOIF), Russia, Moonsighting Committee, Tehran and Jafari (Qum).
- **Madhab:** Hanafi, Shafi'i, Maliki, Hanbali or Jafari (Shia). Hanafi sets Asr when a shadow is twice an object's height; the others when it equals the height. Choosing Jafari switches to a Shia method, and choosing a Shia method switches the madhab to Jafari.
- **Adjust each time:** move any time up to 30 minutes earlier or later, so it matches your local mosque.
- **High latitudes:** where the sun never sinks far enough for Fajr or Isha, such as London in summer, those times use a share of the night instead.
- **First run:** the method, madhab and city start from your Windows region: the country's largest city. In Pakistan, for example, that means Karachi method, Hanafi and Lahore. You can change all of them in settings.
- **Hijri date:** adjustable by up to two days either way.
- **The card:** the sun's path is drawn across the card. Its dot is a small sun by day and a crescent by night, the part of the day already gone is lit, and stars come out at night.

### Reminders

Sidebar Dock can remind you 5 minutes before each azan and again when it starts. Choose which prayers get reminders, including sunrise if you want one. A reminder plays a short chime once, slides up, stays for 5 seconds, then slides away. Point at it to keep it open, or click it to close it.

- **Pinned or Window mode:** the reminder slides up over the bottom of the dock, at the dock's full width.
- **On desktop mode:** the reminder slides up in the bottom-right corner of the screen.

Use **Show a test notification** in settings to see one. Low-disk warnings appear the same way.

The Karachi method adds a few safety minutes, as many Pakistani timetables do: 1 to Fajr and sunrise, 4 to Dhuhr and 3 to Maghrib. Times are shown in your PC's time zone, so pick a city in that zone. Compare them with your local mosque before relying on them.

## Performance

Measured on a Ryzen 7 5800X (16 threads), as a share of the whole processor:

| | |
|---|---|
| Memory | about 35 MB |
| Processor, animation off | about 0.15% |
| Processor, animation on | about 0.2% |
| Processor, 17 widgets on a three-column bar, animation on | about 0.4% |

Most readings update every second or two. Sampling and drawing stop while a full-screen app covers the dock.

## Privacy

Sidebar Dock has no accounts, no ads, no tracking and no analytics. Out of the box it does not go online. These things do, and only once you turn them on:

| Feature | What is sent, and to whom | When |
|---|---|---|
| **Show public IP** | A request to [api.ipify.org](https://www.ipify.org) for your address | When you click it |
| **Weather** | The dock's place, rounded to two decimals, to api.open-meteo.com, or api.met.no if you choose MET Norway | About every 30 minutes while the widget is on the dock |
| **Calendar** | A request to the private .ics address you paste | About every 30 minutes while the widget is on the dock |
| **Markets** | Your watchlist's symbols to api.frankfurter.dev (currencies), api.coingecko.com (crypto), and finnhub.io or api.twelvedata.com (shares, with your own key) | Every few minutes while the widget is on the dock |
| **Fonts** | A font's name to fonts.googleapis.com, and the file from fonts.gstatic.com | Once, when you pick a font that is not on your PC |

Nothing else goes online. Notes, to-do items, timers, world clocks, Qibla, battery, power plan and Now playing stay on your PC. If you turn on **Detect location**, your position comes from Windows and stays on your PC, unless you add Weather, which sends it rounded as above.

Settings, including your notes, to-do items, the calendar address, a markets key and the widget layout, are stored in `%USERPROFILE%\.sidebardock\settings.ini`. Downloaded fonts are kept in `%USERPROFILE%\.sidebardock\fonts`. Both are kept after uninstalling, so a reinstall restores them. **Reset settings** deletes them, except your notes and to-do list, which it keeps. See the full [privacy policy](PRIVACY.md).

## Build from source

You need 64-bit Windows, [Rust](https://rustup.rs), and the Visual Studio C++ build tools with the Windows SDK.

```powershell
git clone https://github.com/SaqibZafar/sidebar-dock.git
cd sidebar-dock
cargo build --release
```

The program is created at `target\release\SidebarDock.exe`. Run the tests with `cargo test`. One of them starts a copy of `ping.exe` and ends it, to check the **End** button's logic.

A few tests that reach the online services are left out of the normal run. To check that the services still answer: `cargo test live -- --ignored --nocapture`.

### Screenshots

`tools/shot.py` renders the dock to a PNG with built-in sample data, without showing a window and without going online. It needs Python and Pillow, and uses the newest of your debug and release builds, so run `cargo build` first.

```powershell
python -I tools/shot.py out.png "layout=prayer:m,weather:m,cpu:s,mem:s" cols=2 theme=1 lang=ur --h 600
```

Each `key=value` is a settings line: `layout=id:size,...` (sizes `s`, `m`, `l`), `cols=1` to `4`, `theme=0|1|3` (dark, light, contrast), `style=0|1|2` (cards, flat, minimal), `lang=ur`, or a widget setting such as `kv.weather.source=met`. `--min 816` sets the time of day in minutes after midnight, `--h` the height, `--mode pin|desk|window` the mode, and `--settings` shows the settings page.

### Translating

Every text the dock shows is written in English in the source, and each language is one table in `src/lang/`. `tools/strings.py` lists the texts and checks the tables against them:

```powershell
python -I tools/strings.py              # every English text, one per line
python -I tools/strings.py --check      # for each language: how many are missing, and which keys are unknown
python -I tools/strings.py --missing ur # the English texts with no Urdu translation yet
```

A missing translation falls back to English. To correct one, edit the line in that language's file and open a pull request.

### Writing a widget

[docs/WIDGETS.md](docs/WIDGETS.md) explains how a widget is put together: sizes, drawing, theme colours, text, right to left, settings and going online.

### Source layout

| File | Contents |
|---|---|
| `src/main.rs` | Window, modes, edge pinning, input, tray icon and notifications |
| `src/ui.rs` | Theme, header, the widget grid, arrange mode and the settings page |
| `src/widgets/` | One file per widget, and `mod.rs`, which lists them |
| `src/gfx.rs` | Direct2D and text drawing |
| `src/picker.rs` | The searchable list and the text box that pop up from settings |
| `src/data.rs` | System readings and ending processes |
| `src/prayer.rs` | Prayer times and the Hijri calendar |
| `src/places.rs` | The built-in world city list and nearest-city lookup |
| `src/i18n.rs`, `src/lang/` | Languages: looking up a text, and one table per language |
| `src/fonts.rs` | The font list for each language and downloading Google fonts |
| `src/net.rs`, `src/json.rs` | Web requests and a small JSON reader, for the online widgets |
| `src/sys.rs` | Settings, install and uninstall, start at sign-in, app icons, public IP lookup |
| `tools/make_cities.py` | Rebuilds `assets/cities.bin` from GeoNames downloads |
| `tools/make_fonts.py` | Rebuilds `assets/fonts.txt`, the catalogue of Google fonts the font list offers |
| `tools/shot.py` | Renders the dock to a PNG for checking how a change looks |
| `tools/strings.py` | Lists the texts for translators and checks the language files |
| `packaging/` | Microsoft Store package: manifest, logos, `build-msix.ps1`, listing text and screenshots |
| `.github/workflows/release.yml` | Builds, releases and sends updates to the Store when a version tag is pushed |

### Releasing

Raise `version` in `Cargo.toml`, commit, then tag and push:

```powershell
git tag v0.9.1
git push origin v0.9.1
```

The workflow refreshes `assets/contributors.txt` from GitHub's public contributors list (shown at the bottom of the settings screen), tests and builds the program, makes a GitHub release with `SidebarDock.exe` and `SidebarDock.msix`, and submits the package to the Microsoft Store once the Store settings are filled in. Its header lists them.

To build the Store package by hand: `.\packaging\build-msix.ps1 -IdentityName <name> -Publisher <CN=...> -PublisherName <name>`, with the values from Partner Center's **Product identity** page.

## Known limits

- Built and tested on Windows 11. Windows 10 is untested.
- Prayer times assume the chosen city is in your PC's own time zone.
- The Power plan widget switches plans; making, changing and deleting them is done in Windows, which its links open. Many newer laptops have only the Balanced plan and use Windows' power mode instead; there the widget links to that setting.
- Share prices in Markets need your own free key from Finnhub or Twelve Data. The share services have not yet been tested with a real key.
- Chinese and Japanese Google fonts are too large to download, so Windows fonts are offered instead.
- The calendar reads events but cannot add them. Events with unusual repeat rules show only their first occurrence.
- Translations other than English were written by machine and have not been checked by native speakers.
- Drag a window over the pinned dock by hand and it slides behind it. Only maximised and snapped windows are kept clear.
- Frosted uses an undocumented Windows feature, so a future Windows update could change how it looks.
- Some apps that run as administrator can't be ended, because Sidebar Dock runs without those rights.

## License

Sidebar Dock is released under the [MIT License](LICENSE).

The bundled typeface is [Geist](https://github.com/vercel/geist-font), used under the [SIL Open Font License](assets/Geist-OFL.txt).

The city list is derived from [GeoNames](https://www.geonames.org) data, used under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). See [assets/GeoNames-NOTICE.txt](assets/GeoNames-NOTICE.txt).

Weather data comes from [Open-Meteo.com](https://open-meteo.com), under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/); Open-Meteo's free service is for non-commercial use. It can also come from [MET Norway](https://api.met.no), under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) and the [Norwegian Licence for Open Government Data (NLOD)](https://data.norge.no/nlod/en).

Currency rates are the European Central Bank's reference rates, through [Frankfurter](https://frankfurter.dev). Crypto prices: Powered by [CoinGecko](https://www.coingecko.com).

Google fonts you download are each under the [SIL Open Font License](https://openfontlicense.org) or the [Apache License](https://www.apache.org/licenses/LICENSE-2.0), as Google Fonts lists for that family. They are fetched from Google Fonts when you pick them and are not part of the program.
