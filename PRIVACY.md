# Privacy policy for Sidebar Dock

Last changed: 21 December 2026 (version 0.9.1)

Sidebar Dock runs on your PC. It has no accounts, no ads, no tracking, no analytics and no telemetry. It never sends anything to the developer.

Out of the box it does not use the internet at all. A few features go online, and only after you turn them on: the public IP button, the Weather, Calendar and Markets widgets, and downloading a font. Each one is described below: what is sent, to whom, when, and how to stop it. Nothing else goes online.

## What it reads on your PC

To draw its meters, Sidebar Dock reads processor, memory, graphics, network, drive, battery, power plan and running-app figures from Windows. These are shown on screen and kept in memory only while the program runs. They are never saved or sent anywhere.

The **Now playing** widget reads what Windows reports about the app that is playing (such as the song title and artist), and its buttons ask that app to play, pause or skip. This happens on your PC only.

## Location

Prayer times, the Qibla direction and the weather depend on where you are. You choose how Sidebar Dock knows that.

Prayer times are off when Sidebar Dock is first installed, and no location is read while they're off.

- **The first time you add the Prayer times widget**, Sidebar Dock asks Windows for your location once. Windows shows its own permission prompt. If you allow it, your position is used and refreshed every few hours. If you refuse, Sidebar Dock uses New York City until you pick your own city, and it doesn't ask again.
- **Choose city**: you pick a country and city from a list built into the program. No location data is read.
- **Detect location**: Sidebar Dock asks Windows for your PC's position when you turn it on and then every few hours. You can withdraw permission at any time in Windows Settings > Privacy & security > Location, or by switching to Choose city.

Your position is saved in the settings file below, so the times stay right after a restart. It is used on your PC to calculate prayer times, the Qibla direction and sunrise and sunset, and to show the nearest city's name. Looking up the nearest city uses the built-in list, with no internet connection.

Your location leaves your PC in one case only: if you add the **Weather** widget. Then a rounded version of it goes to the weather service you chose. See Weather below.

## When it uses the internet

Every request names the program to the server it goes to, as "SidebarDock", usually with its version number. Apart from what is listed below, no request carries anything about you or your PC. Every service you connect to sees your PC's internet (IP) address, as any website you visit does.

### Public IP

- **What and to whom:** a request to [api.ipify.org](https://www.ipify.org), which answers with your public IP address. Sidebar Dock shows the answer and does not save it.
- **When:** only when you click **Show public IP** on the Network widget.
- **To stop it:** don't click it.

### Weather

- **What and to whom:** the dock's place, as latitude and longitude rounded to two decimals (about a kilometre), goes to [Open-Meteo](https://open-meteo.com) (api.open-meteo.com), or to [MET Norway](https://api.met.no) (api.met.no) if you choose it as the source. The place is your chosen city, or your detected position if Detect location is on. MET Norway's terms ask programs to identify themselves, so requests to it also carry the address of Sidebar Dock's public source code.
- **When:** while the Weather widget is on the dock: about every 30 minutes, and at once when you change the place or the source.
- **What is kept:** the last forecast is saved in the settings file, so a restart shows it at once.
- **To stop it:** remove the Weather widget in Settings > Widgets.

### Calendar

- **What and to whom:** a request to the private calendar address you paste (an .ics link from Outlook.com, Google Calendar or iCloud). It goes to the company that gave you the link, which already holds that calendar. Sidebar Dock reads the events and does not change them.
- **When:** while the Calendar widget is on the dock and an address is set: when you set it, and then about every 30 minutes.
- **What is kept:** the address is stored in the settings file on your PC and sent nowhere else. Anyone who has the address can read the calendar, so keep the settings file private. An address that starts with `http://` or `webcal://` is always fetched over `https://`, so it never goes out unencrypted.
- **To stop it:** clear the calendar link in the Calendar settings, or remove the Calendar widget in Settings > Widgets.

### Markets

- **What and to whom:** the symbols on your watchlist, each to the service for its kind:
  - currencies (such as USD/EUR) to [Frankfurter](https://frankfurter.dev) (api.frankfurter.dev), which publishes European Central Bank rates;
  - crypto coins to [CoinGecko](https://www.coingecko.com) (api.coingecko.com);
  - shares to [Finnhub](https://finnhub.io) (finnhub.io) or [Twelve Data](https://twelvedata.com) (api.twelvedata.com), whichever you choose, together with your own key for that service.
- **When:** while the Markets widget is on the dock and its watchlist has something on it: currencies about once an hour, crypto and shares about every 5 minutes.
- **What is kept:** the watchlist and your key are stored in the settings file on your PC. The key is sent only to the service it belongs to.
- **To stop it:** remove the symbols, or remove the Markets widget in Settings > Widgets. Shares are asked for only if you have entered a key.

### Fonts

- **What and to whom:** when you pick a font from the list that is not on your PC, its name goes to Google Fonts (fonts.googleapis.com) and the font file comes from fonts.gstatic.com. Google sees your PC's internet address, as any website does.
- **When:** once, when you pick that font. Downloaded fonts are kept in `%USERPROFILE%\.sidebardock\fonts` and are not downloaded again.
- **To stop it:** choose Geist (built in) or a font under "Already on this PC" in the list. Those are never downloaded.

### Nothing else

Notes, to-do items, timers, world clocks, Qibla and sun, battery, power plan and Now playing never go online. Prayer times, the city list and the Hijri calendar work on your PC with no internet connection.

Some settings have links, such as "Get a free Finnhub key" or a service's name under its data. Clicking one opens the page in your web browser; Sidebar Dock itself sends nothing.

## What it stores

Your settings are saved in a small file on your PC: `%USERPROFILE%\.sidebardock\settings.ini`. They include the dock's position and look, your chosen or detected location, the prayer-time method, the widgets and their layout, your notes and to-do items, world clock cities, the calendar address, your markets watchlist and key, and the last weather forecast. Fonts you download are kept beside it, in the `fonts` folder. Sidebar Dock never sends these files anywhere.

The file and fonts are kept when you uninstall, so reinstalling Sidebar Dock brings your settings back. To delete them, click **Reset settings** in the dock's settings before uninstalling; this removes everything except your notes and to-do list, which it keeps. To remove those as well, delete the `.sidebardock` folder in your user folder.

## Third-party services and data

The services above are run by others, under their own terms and privacy policies. Sidebar Dock sends them only what is listed above.

- The built-in city list comes from [GeoNames](https://www.geonames.org), used under the Creative Commons Attribution 4.0 license. It is part of the program; Sidebar Dock does not contact GeoNames.
- Weather data: [Open-Meteo.com](https://open-meteo.com) (CC BY 4.0) and [MET Norway](https://api.met.no) (CC BY 4.0 and NLOD).
- Crypto prices: Powered by CoinGecko.

## Contact

Questions about this policy: open an issue at https://github.com/SaqibZafar/sidebar-dock/issues
