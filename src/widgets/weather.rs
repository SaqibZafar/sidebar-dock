//! Weather: the temperature and sky now, then the next hours and days, from Open-Meteo or MET Norway.
//! One still drawing per condition, on the prayer card's sky for clear weather and a fixed grey for the rest.
use super::*;
use crate::json::J;
use crate::gfx::Vector2;

/// The sky a drawing shows. Clear and partly cloudy also have a night form (a moon in place of the sun).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cond { Clear, Partly, Cloudy, Rain, Thunder, Snow, Fog, Mist }
const CONDS: [Cond; 8] = [Cond::Clear, Cond::Partly, Cond::Cloudy, Cond::Rain, Cond::Thunder, Cond::Snow, Cond::Fog, Cond::Mist];
/// One moment: temperature in Celsius, the sky, and whether the sun is down.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Wx { pub t: f32, pub c: Cond, pub night: bool }
/// One day: its local midnight (Unix seconds), the sky by day, and the high and low in Celsius.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Day { pub at: i64, pub c: Cond, pub hi: f32, pub lo: f32 }
/// A whole reply, reduced to what the card shows. Times are Unix seconds; `off` is the place's offset from UTC.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Forecast { pub off: i64, pub now: Option<Wx>, pub hi: f32, pub lo: f32, pub hours: Vec<(i64, Wx)>, pub days: Vec<Day> }

#[derive(Default)]
pub struct State {
    /// The last good forecast and when it arrived (Unix seconds).
    fc: Option<Forecast>, at: i64,
    /// Source and rounded place the forecast is for; when it changes, the forecast is fetched again.
    key: String,
    /// Each request gets a number, so a late reply for an old place or source is ignored.
    gen: u32, met: bool, busy: bool, tried: i64,
}

pub static SPEC: Spec = Spec { id: "weather", name: "Weather", height, paint, click, tick, data, settings, animated };
const KIND: usize = WEATHER;
const WHITE: Argb = 0xFFF3F6F9;
const SUB: Argb = 0xDDFFFFFF;
/// MET Norway's terms ask every program to name itself and give a way to reach its makers.
const MET_AGENT: &str = concat!("SidebarDock/", env!("CARGO_PKG_VERSION"), " github.com/SaqibZafar/sidebar-dock");
/// A forecast is fetched every half hour; after a failure, the next try waits at least ten minutes.
const EVERY: i64 = 1800;
const RETRY: i64 = 600;

fn unix() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) }
/// Days since 1 January 1970 for a calendar date.
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}
/// "2026-12-19T10:00:00Z" as Unix seconds.
pub fn iso(s: &str) -> Option<i64> {
    let num = |a: usize, b: usize| -> Option<i64> { s.get(a..b)?.parse().ok() };
    if s.as_bytes().get(4) != Some(&b'-') || s.as_bytes().get(10) != Some(&b'T') { return None; }
    let (y, mo, d, h, mi) = (num(0, 4)?, num(5, 7)?, num(8, 10)?, num(11, 13)?, num(14, 16)?);
    let sec = num(17, 19).unwrap_or(0);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || !(0..=23).contains(&h) || !(0..=59).contains(&mi) || !(0..=60).contains(&sec) || !(1..=9999).contains(&y) { return None; }
    Some(days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + sec)
}
/// The PC's own offset from UTC, for MET Norway, whose times are all UTC.
#[cfg(target_os = "macos")]
fn pc_offset() -> i64 { crate::os::utc_offset(crate::os::unix_now()) }
#[cfg(windows)]
fn pc_offset() -> i64 {
    use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
    let (l, u) = unsafe { (GetLocalTime(), GetSystemTime()) };
    let s = |t: &windows::Win32::Foundation::SYSTEMTIME| days_from_civil(t.wYear as i64, t.wMonth as i64, t.wDay as i64) * 86400 + t.wHour as i64 * 3600 + t.wMinute as i64 * 60;
    ((s(&l) - s(&u)) as f64 / 900.0).round() as i64 * 900
}
/// The local day a moment falls on, counted from 1 January 1970.
fn day_of(at: i64, off: i64) -> i64 { (at + off).div_euclid(86400) }

/// WMO weather code, as Open-Meteo gives it, to a condition.
pub fn wmo(code: i64) -> Option<Cond> {
    Some(match code {
        0 | 1 => Cond::Clear,
        2 => Cond::Partly,
        3 => Cond::Cloudy,
        4 | 5 | 10 | 11 | 12 => Cond::Mist,
        40..=49 => Cond::Fog,
        50..=67 | 80..=82 | 89 | 90 => Cond::Rain,
        68..=79 | 83..=88 => Cond::Snow,
        13 | 17 | 29 | 91..=99 => Cond::Thunder,
        6..=39 => Cond::Cloudy,
        _ => return None,
    })
}
/// MET Norway's symbol, such as "lightrainshowers_day", to a condition and whether it is night.
pub fn symbol(s: &str) -> Option<(Cond, bool)> {
    let (base, night) = match s.rsplit_once('_') { Some((b, "night")) => (b, true), Some((b, _)) => (b, false), None => (s, false) };
    let c = if base.contains("thunder") { Cond::Thunder } else if base.contains("snow") || base.contains("sleet") { Cond::Snow }
        else if base.contains("rain") { Cond::Rain } else if base == "fog" { Cond::Fog } else if base == "clearsky" || base == "fair" { Cond::Clear }
        else if base == "partlycloudy" { Cond::Partly } else if base == "cloudy" { Cond::Cloudy } else { return None };
    Some((c, night))
}
/// A moment from a reply, as Unix seconds, when it is a sane one (1970 to about 5000), so sums on it cannot overflow.
fn when(x: f64) -> Option<i64> { (x.is_finite() && (0.0..=1e11).contains(&x)).then_some(x as i64) }
fn temp_ok(t: f64) -> Option<f32> { (t.is_finite() && (-100.0..=70.0).contains(&t)).then_some(t as f32) }

/// Open-Meteo's reply, asked for with `timeformat=unixtime` and `timezone=auto`.
pub fn parse_open_meteo(s: &str) -> Option<Forecast> {
    let j = J::parse(s)?;
    let off = (j.get("utc_offset_seconds").num().unwrap_or(0.0) as i64).clamp(-14 * 3600, 14 * 3600);
    let c = j.get("current");
    let now = Wx { t: temp_ok(c.get("temperature_2m").num()?)?, c: wmo(c.get("weather_code").num()? as i64)?, night: c.get("is_day").num() == Some(0.0) };
    let at = c.get("time").num().and_then(when).unwrap_or(0);
    let h = j.get("hourly");
    let hours = (0..h.get("time").arr().len()).filter_map(|i| {
        let w = Wx { t: temp_ok(h.get("temperature_2m").at(i).num()?)?, c: wmo(h.get("weather_code").at(i).num()? as i64)?, night: h.get("is_day").at(i).num() == Some(0.0) };
        Some((when(h.get("time").at(i).num()?)?, w))
    }).collect();
    let d = j.get("daily");
    let days: Vec<Day> = (0..d.get("time").arr().len()).filter_map(|i| {
        let (hi, lo) = (temp_ok(d.get("temperature_2m_max").at(i).num()?)?, temp_ok(d.get("temperature_2m_min").at(i).num()?)?);
        Some(Day { at: when(d.get("time").at(i).num()?)?, c: wmo(d.get("weather_code").at(i).num()? as i64)?, hi, lo })
    }).collect();
    let today = days.iter().find(|x| day_of(x.at, off) == day_of(at, off));
    let (hi, lo) = today.map_or((now.t, now.t), |x| (x.hi.max(now.t), x.lo.min(now.t)));
    Some(Forecast { off, now: Some(now), hi, lo, hours, days })
}

/// MET Norway's compact reply. Its times are UTC; `off` is the offset used to split them into days, `now` picks the current hour.
pub fn parse_met(s: &str, off: i64, now: i64) -> Option<Forecast> {
    let j = J::parse(s)?;
    // Each step: time, temperature, the sky for the next hour (near term only) and for the next six hours.
    let steps: Vec<(i64, f32, Option<(Cond, bool)>, Option<(Cond, bool)>)> = j.get("properties").get("timeseries").arr().iter().filter_map(|e| {
        let d = e.get("data");
        let sym = |k: &str| d.get(k).get("summary").get("symbol_code").str().and_then(symbol);
        Some((iso(e.get("time").str()?)?, temp_ok(d.get("instant").get("details").get("air_temperature").num()?)?, sym("next_1_hours"), sym("next_6_hours").or_else(|| sym("next_12_hours"))))
    }).collect();
    let wx = |s: &(i64, f32, Option<(Cond, bool)>, Option<(Cond, bool)>)| s.2.or(s.3).map(|(c, night)| Wx { t: s.1, c, night });
    let hours: Vec<(i64, Wx)> = steps.iter().filter(|s| s.2.is_some()).filter_map(|s| Some((s.0, wx(s)?))).collect();
    let cur = steps.iter().filter(|s| s.0 <= now).next_back().or(steps.first())?;
    let now_wx = wx(cur)?;
    let mut days: Vec<Day> = vec![];
    for s in &steps {
        let k = day_of(s.0, off);
        match days.iter_mut().find(|d| day_of(d.at, off) == k) {
            Some(d) => { d.hi = d.hi.max(s.1); d.lo = d.lo.min(s.1); }
            None => days.push(Day { at: k * 86400 - off, c: Cond::Cloudy, hi: s.1, lo: s.1 }),
        }
    }
    // A day's sky is the six-hour symbol nearest to midday.
    for d in &mut days {
        let k = day_of(d.at, off);
        if let Some(c) = steps.iter().filter(|s| day_of(s.0, off) == k && s.3.is_some()).min_by_key(|s| ((s.0 + off).rem_euclid(86400) - 43200).abs()).and_then(|s| s.3) { d.c = c.0; }
    }
    let today = days.iter().find(|d| day_of(d.at, off) == day_of(now, off));
    let (hi, lo) = today.map_or((now_wx.t, now_wx.t), |d| (d.hi.max(now_wx.t), d.lo.min(now_wx.t)));
    Some(Forecast { off, now: Some(now_wx), hi, lo, hours, days })
}

// ---- keeping the last forecast between runs ----
fn code(c: Cond) -> usize { CONDS.iter().position(|&x| x == c).unwrap_or(0) }
/// The forecast as one line of text, for the settings file, so a restart shows it at once and does not fetch it again.
pub fn save(key: &str, at: i64, f: &Forecast) -> String {
    let w = |w: &Wx| format!("{:.1}:{}:{}", w.t, code(w.c), w.night as u8);
    let now = f.now.as_ref().map(w).unwrap_or_default();
    let hours: Vec<String> = f.hours.iter().take(30).map(|(t, x)| format!("{t}:{}", w(x))).collect();
    let days: Vec<String> = f.days.iter().take(10).map(|d| format!("{}:{}:{:.1}:{:.1}", d.at, code(d.c), d.hi, d.lo)).collect();
    format!("{key}|{at}|{}|{now}|{:.1}:{:.1}|{}|{}", f.off, f.hi, f.lo, hours.join(";"), days.join(";"))
}
/// Reads `save`'s line back; None when it is for another place or source, or damaged.
pub fn load(s: &str, key: &str) -> Option<(i64, Forecast)> {
    let p: Vec<&str> = s.split('|').collect();
    if p.len() != 7 || p[0] != key { return None; }
    let cond = |s: &str| -> Option<Cond> { CONDS.get(s.parse::<usize>().ok()?).copied() };
    let wx = |q: &[&str]| -> Option<Wx> { Some(Wx { t: temp_ok(q.first()?.parse().ok()?)?, c: cond(q.get(1)?)?, night: *q.get(2)? == "1" }) };
    let now = wx(&p[3].split(':').collect::<Vec<_>>())?;
    let (hi, lo) = p[4].split_once(':')?;
    let hours = p[5].split(';').filter_map(|h| { let q: Vec<&str> = h.split(':').collect(); Some((when(q.first()?.parse().ok()?)?, wx(q.get(1..)?)?)) }).take(30).collect();
    let days = p[6].split(';').filter_map(|d| {
        let q: Vec<&str> = d.split(':').collect();
        Some(Day { at: when(q.first()?.parse().ok()?)?, c: cond(q.get(1)?)?, hi: temp_ok(q.get(2)?.parse().ok()?)?, lo: temp_ok(q.get(3)?.parse().ok()?)? })
    }).take(10).collect();
    Some((when(p[1].parse().ok()?)?, Forecast { off: p[2].parse::<i64>().ok()?.clamp(-14 * 3600, 14 * 3600), now: Some(now), hi: temp_ok(hi.parse().ok()?)?, lo: temp_ok(lo.parse().ok()?)?, hours, days }))
}

// ---- settings ----
fn is_met(a: &App) -> bool { a.kv("weather.source") == Some("met") }
/// Fahrenheit where the PC is set to the United States, unless the user chose.
fn fahrenheit(a: &App) -> bool {
    match a.kv("weather.units") { Some("f") => true, Some("c") => false, _ => !a.demo && crate::sys::country().eq_ignore_ascii_case("US") }
}
/// What the forecast depends on: the source and the place, rounded as it is sent.
fn key(a: &App) -> String { format!("{},{:.2},{:.2}", if is_met(a) { "met" } else { "om" }, a.cfg.lat, a.cfg.lon) }
fn url(met: bool, lat: f64, lon: f64) -> String {
    let (lat, lon) = (lat.clamp(-90.0, 90.0), lon.clamp(-180.0, 180.0));
    if met { format!("https://api.met.no/weatherapi/locationforecast/2.0/compact?lat={lat:.2}&lon={lon:.2}") }
    else { format!("https://api.open-meteo.com/v1/forecast?latitude={lat:.2}&longitude={lon:.2}&current=temperature_2m,weather_code,is_day&hourly=temperature_2m,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&timeformat=unixtime&forecast_days=7&forecast_hours=24") }
}

/// "19°", "−2°" or "66°", without the language's digits (the caller adds them).
pub fn fmt_temp(c: f32, f: bool) -> String {
    let r = (if f { c * 9.0 / 5.0 + 32.0 } else { c }).round() as i64;
    if r < 0 { format!("\u{2212}{}\u{B0}", -r) } else { format!("{r}\u{B0}") }
}
/// The temperature as shown. In a right-to-left line it is isolated so the degree sign stays after the number.
fn deg(c: f32, f: bool, rtl: bool) -> String { let s = n(&fmt_temp(c, f)); if rtl { format!("\u{2066}{s}\u{2069}") } else { s } }
fn cond_name(c: Cond, night: bool) -> &'static str {
    match c {
        Cond::Clear => if night { t("Clear") } else { t("Sunny") },
        Cond::Partly => t("Partly cloudy"), Cond::Cloudy => t("Cloudy"), Cond::Rain => t("Rain"), Cond::Thunder => t("Thunderstorm"),
        Cond::Snow => t("Snow"), Cond::Fog => t("Fog"), Cond::Mist => t("Mist"),
    }
}
/// The card's colours, top and bottom. Clear skies follow the prayer card's sky; the rest are fixed greys.
fn background(a: &App, c: Cond) -> (Argb, Argb) {
    match c {
        Cond::Clear | Cond::Partly => {
            let (t, b) = crate::widgets::praytimes::sky(a);
            let f = |x: Argb| if c == Cond::Partly { mix(x, 0xFF4C596E, 0.38) } else { mix(x, 0xFF0A0F1C, 0.10) };
            (f(t), f(b))
        }
        Cond::Cloudy => (0xFF3D4A5D, 0xFF5A6A7F), Cond::Rain => (0xFF25334A, 0xFF3B4F69), Cond::Thunder => (0xFF1E2638, 0xFF3A4259),
        Cond::Snow => (0xFF44566D, 0xFF647890), Cond::Fog => (0xFF454E59, 0xFF5F6A77), Cond::Mist => (0xFF3F566E, 0xFF5D7892),
    }
}

/// The sample shown in screenshots: Lahore, sunny, and a forecast that uses every drawing.
fn sample(a: &App) -> (i64, Forecast) {
    let (y, m, d) = a.date;
    let base = days_from_civil(y as i64, m as i64, d as i64) * 86400;
    let now = base + (a.now * 60.0) as i64;
    let (rise, set) = (a.prayers[1], a.prayers[4]);
    let night = |min: f64| { let m = min.rem_euclid(1440.0); m <= rise || m >= set };
    let h0 = (a.now / 60.0).floor() as i64;
    const SKY: [Cond; 10] = [Cond::Clear, Cond::Clear, Cond::Partly, Cond::Partly, Cond::Cloudy, Cond::Cloudy, Cond::Clear, Cond::Clear, Cond::Mist, Cond::Mist];
    const TEMP: [f32; 10] = [19.0, 20.0, 20.0, 19.0, 18.0, 17.0, 15.0, 14.0, 12.0, 11.0];
    let hours = (0..10).map(|k| { let hr = h0 + k as i64; (base + hr * 3600, Wx { t: TEMP[k], c: SKY[k], night: night(hr as f64 * 60.0) }) }).collect();
    let days = [(Cond::Clear, 21.0, 8.0), (Cond::Rain, 16.0, 9.0), (Cond::Thunder, 18.0, 10.0), (Cond::Fog, 14.0, 7.0), (Cond::Snow, 2.0, -3.0), (Cond::Clear, 20.0, 8.0)]
        .iter().enumerate().map(|(i, &(c, hi, lo))| Day { at: base + i as i64 * 86400, c, hi, lo }).collect();
    // Screenshots of the other drawings: `kv.weather.sample=4` shows the fifth condition (thunderstorm);
    // "old" shows a forecast three hours old and "none" no forecast at all.
    let c = a.kv("weather.sample").and_then(|s| s.parse::<usize>().ok()).and_then(|i| CONDS.get(i).copied()).unwrap_or(Cond::Clear);
    (now, Forecast { off: 0, now: Some(Wx { t: 19.0, c, night: night(a.now) }), hi: 21.0, lo: 8.0, hours, days })
}
/// What the card shows now: the forecast and the present moment, or None when there is nothing to show.
fn current(a: &App) -> Option<(i64, Forecast)> {
    if a.demo { return (a.kv("weather.sample") != Some("none")).then(|| sample(a)); }
    let now = unix();
    a.ws.weather.fc.clone().map(|f| (now, as_of(f, a.ws.weather.at, now)))
}
/// The forecast as it stands at `now`. When it arrived over an hour ago (the refresh failed, or the PC slept), the
/// hour and the day that have since come take over, so an old forecast never shows a past hour's sky as now or
/// yesterday's high and low as today's.
pub fn as_of(mut f: Forecast, at: i64, now: i64) -> Forecast {
    if now - at < 3600 { return f; }
    let hour = f.hours.iter().rev().find(|h| h.0 <= now && now - h.0 < 3600).map(|h| h.1);
    if hour.is_some() { f.now = hour; }
    let today = day_of(now, f.off);
    if today != day_of(at, f.off) {
        if let Some(d) = f.days.iter().find(|d| day_of(d.at, f.off) == today) {
            // The present hour counts toward today's range only when it is today's, not the last moment of an older day.
            (f.hi, f.lo) = match hour { Some(w) => (d.hi.max(w.t), d.lo.min(w.t)), None => (d.hi, d.lo) };
        }
    }
    f
}
/// Minutes since the forecast arrived, when that is over an hour, so the card can say how old it is.
fn stale(a: &App) -> Option<i64> {
    let s = &a.ws.weather;
    if a.demo { return (a.kv("weather.sample") == Some("old")).then_some(185); }
    if s.fc.is_none() { return None; }
    let m = (unix() - s.at) / 60;
    (m > 60).then_some(m)
}
fn ago(m: i64) -> String {
    let span = if m < 60 { tf("{0} min", &[&n(&m.to_string())]) } else if m < 48 * 60 { tf("{0} h", &[&n(&(m / 60).to_string())]) } else { tf("{0} d", &[&n(&(m / 1440).to_string())]) };
    tf("Updated {0} ago", &[&span])
}
/// The five hours shown on the large card: now, then every second hour.
pub fn pick_hours(hours: &[(i64, Wx)], now: i64) -> Vec<(bool, i64, Wx)> {
    let i0 = hours.iter().rposition(|h| h.0 <= now).unwrap_or(0);
    (0..5).filter_map(|k| hours.get(i0 + 2 * k).map(|h| (k == 0 && h.0 <= now, h.0, h.1))).collect()
}
/// The five days after today.
pub fn pick_days(days: &[Day], now: i64, off: i64) -> Vec<Day> {
    let today = day_of(now, off);
    days.iter().filter(|d| day_of(d.at, off) > today).take(5).copied().collect()
}

fn height(a: &App, size: Size, _w: f32) -> f32 {
    // With nothing to show, the card is one short line at every size.
    let empty = if a.demo { a.kv("weather.sample") == Some("none") } else { a.ws.weather.fc.is_none() };
    if empty { return 62.0; }
    let extra = if stale(a).is_some() { 15.0 } else { 0.0 };
    match size { Size::S => 62.0, Size::M => 70.0 + extra, Size::L => 250.0 + extra }
}

fn paint(a: &mut App, r: R, size: Size) {
    let Some((now, fc)) = current(a) else {
        let (top, bottom) = background(a, Cond::Cloudy);
        a.sky_card(r, top, bottom);
        let msg = if a.ws.weather.busy { t("Looking up\u{2026}") } else { t("No connection") };
        let inset = if size == Size::S { 10.0 } else { 12.0 };
        a.g.text(msg, r.x + inset, r.y, r.w - 2.0 * inset, r.h.min(62.0), if size == Size::S { META } else { BODY }, 600, WHITE, Al::L);
        return;
    };
    let Some(w) = fc.now else { return };
    let (top, bottom) = background(a, w.c);
    a.sky_card(r, top, bottom);
    let f = fahrenheit(a);
    let rtl = a.g.is_rtl();
    let anim = if a.cfg.anim { Some(a.anim) } else { None };
    let place = a.cfg.place.clone();
    let old = stale(a);
    // Arabic script is small at 11.5, so right-to-left languages set the secondary lines a size up, as in the design.
    let sub_size = if rtl { BODY } else { META };
    if size == Size::S {
        let (x, tw) = (r.x + 10.0, r.w - 20.0 - 38.0);
        draw(&a.g, w.c, w.night, r.x + r.w - 40.0, r.y + 16.0, 30.0, anim);
        let first = old.map_or(place, ago);
        a.g.text(&first, x, r.y + 7.0, tw, 16.0, if old.is_some() { META } else { sub_size }, 400, SUB, Al::L);
        a.g.text(&n(&fmt_temp(w.t, f)), x, r.y + 22.0, tw, 24.0, 19.0, 600, WHITE, Al::L);
        a.g.text(cond_name(w.c, w.night), x, r.y + 43.0, tw, 15.0, sub_size, 400, SUB, Al::L);
        return;
    }
    let (ix, iw) = (r.x + 12.0, r.w - 24.0);
    let hh = if old.is_some() { 65.0 } else { 50.0 };
    let y = r.y + 10.0;
    draw(&a.g, w.c, w.night, ix + iw - 52.0, y + hh / 2.0 - 25.0, 50.0, anim);
    let tw = iw - 66.0;
    let ty = y + hh / 2.0 - 25.0;
    let temp = n(&fmt_temp(w.t, f));
    let fw = a.g.width(&temp, 28.0, 600);
    a.g.text(&temp, ix, ty - 1.0, fw + 2.0, 34.0, 28.0, 600, WHITE, Al::L);
    // The condition shares the temperature's baseline.
    a.g.text(cond_name(w.c, w.night), ix + fw + 7.0, ty + 6.0, (tw - fw - 7.0).max(0.0), 30.0, 15.0, 600, WHITE, Al::L);
    let line = tf("{0} \u{B7} High {1} \u{B7} Low {2}", &[&place, &deg(fc.hi, f, rtl), &deg(fc.lo, f, rtl)]);
    a.g.text(&line, ix, ty + 33.0, tw, 17.0, sub_size, 400, SUB, Al::L);
    if let Some(m) = old { a.g.text(&ago(m), ix, ty + 49.0, tw, 16.0, META, 400, 0xB8FFFFFF, Al::L); }
    if size != Size::L { return; }
    // The next hours and days, on a darker panel.
    let py = y + hh + 10.0;
    let ph = r.y + r.h - 10.0 - py;
    if a.th.hc { a.g.stroke(ix, py, iw, ph, 0.0, a.th.line, 1.0); } else { a.g.fill(ix, py, iw, ph, if a.th.flat { 0.0 } else { 8.0 }, 0x4D060A16); }
    let cw = (iw - 8.0) / 5.0;
    let col = |i: usize| ix + 4.0 + i as f32 * cw;
    for (i, (is_now, at, h)) in pick_hours(&fc.hours, now).into_iter().enumerate() {
        let label = if is_now { t("Now").to_string() } else { hour_label(a, (at + fc.off).rem_euclid(86400) / 3600) };
        let x = col(i);
        a.g.text(&label, x, py + 8.0, cw, 16.0, META, 400, SUB, Al::C);
        draw(&a.g, h.c, h.night, x + cw / 2.0 - 10.0, py + 28.0, 20.0, None);
        a.g.text(&n(&fmt_temp(h.t, f)), x, py + 50.0, cw, 18.0, BODY, 600, WHITE, Al::C);
    }
    a.g.fill(ix + 10.0, py + 76.0, iw - 20.0, 1.0, 0.0, 0x29FFFFFF);
    const D: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    for (i, d) in pick_days(&fc.days, now, fc.off).into_iter().enumerate() {
        let x = col(i);
        let wd = (day_of(d.at, fc.off) + 4).rem_euclid(7) as usize;
        a.g.text(t(D[wd]), x, py + 84.0, cw, 16.0, META, 400, SUB, Al::C);
        draw(&a.g, d.c, false, x + cw / 2.0 - 10.0, py + 104.0, 20.0, None);
        a.g.text(&n(&fmt_temp(d.hi, f)), x, py + 126.0, cw, 18.0, BODY, 600, WHITE, Al::C);
        a.g.text(&n(&fmt_temp(d.lo, f)), x, py + 143.0, cw, 15.0, 11.0, 400, 0xC7FFFFFF, Al::C);
    }
}
/// "3 PM", or "15:00" on a 24-hour clock.
fn hour_label(a: &App, h: i64) -> String {
    if a.cfg.h24 { n(&format!("{h:02}:00")) } else { tf("{0} {1}", &[&n(&((h + 11) % 12 + 1).to_string()), t(if h < 12 { "AM" } else { "PM" })]) }
}

fn click(a: &mut App, code: u32) {
    match code {
        1 => {
            let met = is_met(a);
            let pick = a.popup(&[(t("Open-Meteo").to_string(), !met), (t("MET Norway").to_string(), met)]);
            if pick == 1 && met { a.del_kv("weather.source"); } else if pick == 2 && !met { a.set_kv("weather.source", "met"); }
            tick(a);
        }
        2 => a.set_kv("weather.units", "c"),
        3 => a.set_kv("weather.units", "f"),
        4 => crate::open_url(if is_met(a) { "https://api.met.no/" } else { "https://open-meteo.com/" }),
        _ => {}
    }
}

/// Once a second: fetch when the place or source changed, every half hour, and again after a failure.
fn tick(a: &mut App) {
    if a.demo { return; }
    let (key, now) = (key(a), unix());
    if a.ws.weather.key != key {
        let cached = a.kv("weather.cache").and_then(|s| load(s, &key));
        let s = &mut a.ws.weather;
        s.key = key;
        s.gen = s.gen.wrapping_add(1);
        (s.busy, s.tried) = (false, 0);
        (s.at, s.fc) = match cached { Some((at, f)) => (at, Some(f)), None => (0, None) };
    }
    let met = is_met(a);
    // A damaged settings file can hold "NaN" for the place; there is nothing to ask for then.
    if !a.cfg.lat.is_finite() || !a.cfg.lon.is_finite() { return; }
    let s = &mut a.ws.weather;
    if s.busy && now - s.tried > 120 { s.busy = false; } // a reply that never came
    let due = s.fc.is_none() || now < s.at || now - s.at >= EVERY;
    if s.busy || !due || (s.tried != 0 && now >= s.tried && now - s.tried < RETRY) { return; }
    s.gen = s.gen.wrapping_add(1);
    (s.busy, s.tried, s.met) = (true, now, met);
    let gen = s.gen;
    let u = url(met, a.cfg.lat, a.cfg.lon);
    if met { a.fetch_with(KIND, gen, &u, &[], MET_AGENT) } else { a.fetch(KIND, gen, &u) }
}

fn data(a: &mut App, tag: u32, r: Result<Vec<u8>, String>) {
    let s = &mut a.ws.weather;
    if tag != s.gen { return; }
    s.busy = false;
    let Ok(body) = r else { return };
    let text = String::from_utf8_lossy(&body);
    let now = unix();
    let parsed = if s.met { parse_met(&text, pc_offset(), now) } else { parse_open_meteo(&text) };
    if let Some(f) = parsed {
        let line = save(&s.key, now, &f);
        (s.fc, s.at) = (Some(f), now);
        a.set_kv("weather.cache", &line);
    }
}

fn settings(a: &mut App, y: f32) -> f32 {
    use crate::ui::{IW, IX};
    let (met, f, locate) = (is_met(a), fahrenheit(a), a.cfg.locate);
    let (ink, ink2, dim, link) = (a.th.ink, a.th.ink2, a.th.dim, a.th.link);
    let h = 180.0;
    a.s_card(y, h);
    a.s_title(t("Weather"), y);
    a.s_pick(t("Source"), if met { t("MET Norway") } else { t("Open-Meteo") }, y + 29.0, Act::W(KIND, 1));
    a.s_seg(y + 62.0, &[(t("Celsius"), Act::W(KIND, 2), !f), (t("Fahrenheit"), Act::W(KIND, 3), f)]);
    let place = a.cfg.place.clone();
    if !locate {
        let country = crate::places::country_name(&a.cfg.cc);
        a.s_pick(t("Country"), country, y + 93.0, Act::Country);
        a.s_pick(t("City"), &place, y + 124.0, Act::City);
    } else {
        // The place comes from Windows location; the same switch as in prayer times turns that off.
        a.g.text(t("City"), IX, y + 93.0, 90.0, 28.0, BODY, 400, ink, Al::L);
        a.g.text(&place, IX + 90.0, y + 93.0, IW - 90.0, 28.0, BODY, 600, ink, Al::R);
        let label = t("Choose a city");
        let lw = a.g.width(label, META, 600) + 6.0;
        let hot = a.zone(IX + IW - lw, y + 127.0, lw, 22.0, Act::Locate(false));
        a.g.text(t("Detected location"), IX, y + 124.0, IW - lw - 6.0, 28.0, META, 400, ink2, Al::L);
        a.g.text(label, IX + IW - lw, y + 124.0, lw, 28.0, META, 600, if hot { ink } else { link }, Al::R);
    }
    let credit = if met { t("Weather data from MET Norway, CC BY 4.0") } else { t("Weather data by Open-Meteo.com, CC BY 4.0") };
    let cw = (a.g.width(credit, META, 400) + 4.0).min(IW);
    let hot = a.wz(KIND, 4, IX, y + 154.0, cw, 20.0);
    a.g.text(credit, IX, y + 154.0, IW, 20.0, META, 400, if hot { ink } else { dim }, Al::L);
    h + GAP
}

/// True while the drawing moves. The storm's bolt only moves near its flash, so the dock is not redrawn for nothing.
fn animated(a: &App) -> bool {
    if !a.cfg.anim { return false; }
    let w = current(a).and_then(|(_, f)| f.now);
    w.is_some_and(|w| moves(w.c, a.anim))
}
/// True when the weather shown has quick motion (falling rain or snow, lightning), which needs more frames a second
/// than the slow drifts and fades of everything else.
pub fn quick(a: &App) -> bool { a.cfg.anim && current(a).and_then(|(_, f)| f.now).is_some_and(|w| matches!(w.c, Cond::Rain | Cond::Thunder | Cond::Snow)) }
pub fn moves(c: Cond, t: f32) -> bool { c != Cond::Thunder || t.rem_euclid(12.0) >= 10.5 }

// ---- the drawings: each is drawn in a 64 x 64 box and keeps its left-to-right shape in every language ----
/// 0 to 1 and back, easing at both ends, once every `period` seconds each way.
pub fn sway(t: f32, period: f32) -> f32 {
    let p = (t / period).rem_euclid(2.0);
    let tri = if p < 1.0 { p } else { 2.0 - p };
    0.5 - 0.5 * (std::f32::consts::PI * tri).cos()
}
/// A falling drop: its offset (x, y) and opacity at `p`, 0 to 1 through its fall.
pub fn drop_at(p: f32) -> (f32, f32, f32) {
    let o = if p < 0.2 { p / 0.2 } else if p < 0.75 { 1.0 } else { (1.0 - p) / 0.25 };
    (1.2 - 3.8 * p, -4.0 + 12.0 * p, o.clamp(0.0, 1.0))
}
/// A drifting snowflake: offset and opacity at `p`.
pub fn flake_at(p: f32) -> (f32, f32, f32) {
    let o = if p < 0.2 { p / 0.2 } else if p < 0.8 { 1.0 } else { (1.0 - p) / 0.2 };
    let (x, y) = if p < 0.5 { let k = p / 0.5; (1.6 * k, -4.0 + 6.0 * k) } else { let k = (p - 0.5) / 0.5; (1.6 - 2.6 * k, 2.0 + 6.0 * k) };
    (x, y, o.clamp(0.0, 1.0))
}
/// The bolt's opacity: it dims to 40% for about 150 ms every 12 seconds.
pub fn flash_at(t: f32) -> f32 {
    let p = t.rem_euclid(12.0) / 12.0;
    if p < 0.97 { 1.0 } else if p < 0.982 { 1.0 - 0.6 * (p - 0.97) / 0.012 } else if p < 0.994 { 0.4 + 0.6 * (p - 0.982) / 0.012 } else { 1.0 }
}
/// Points along an SVG circular arc from `a` to `b` (radius `r`, small arc), turning clockwise on screen when `sweep`.
pub fn arc(out: &mut Vec<(f32, f32)>, a: (f32, f32), b: (f32, f32), r: f32, sweep: bool, steps: usize) {
    let (mx, my) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let (hx, hy) = ((a.0 - b.0) / 2.0, (a.1 - b.1) / 2.0);
    let half = (hx * hx + hy * hy).sqrt();
    if half < 1e-4 { return; }
    let r = r.max(half);
    let k = ((r * r - half * half).max(0.0)).sqrt() / half * if sweep { 1.0 } else { -1.0 };
    let (cx, cy) = (mx + k * hy, my - k * hx);
    let t0 = (a.1 - cy).atan2(a.0 - cx);
    let mut d = (b.1 - cy).atan2(b.0 - cx) - t0;
    let tau = std::f32::consts::TAU;
    if sweep && d < 0.0 { d += tau; }
    if !sweep && d > 0.0 { d -= tau; }
    for i in 1..=steps { let u = t0 + d * i as f32 / steps as f32; out.push((cx + r * u.cos(), cy + r * u.sin())); }
}
/// The cloud's outline in the 64 box, moved and scaled.
pub fn cloud(dx: f32, dy: f32, k: f32) -> Vec<(f32, f32)> {
    let mut p = vec![(18.0, 46.0)];
    arc(&mut p, (18.0, 46.0), (16.8, 28.1), 9.0, true, 10);
    arc(&mut p, (16.8, 28.1), (41.4, 23.5), 13.0, true, 14);
    arc(&mut p, (41.4, 23.5), (47.0, 46.0), 11.6, true, 12);
    p.into_iter().map(|(x, y)| (x * k + dx, y * k + dy)).collect()
}
/// Circle `a` with circle `b` cut out of it: a crescent.
pub fn crescent(a: (f32, f32, f32), b: (f32, f32, f32), steps: usize) -> Vec<(f32, f32)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let d = (dx * dx + dy * dy).sqrt();
    let tau = std::f32::consts::TAU;
    let circle = |c: (f32, f32, f32)| (0..steps * 2).map(|i| { let u = i as f32 / (steps * 2) as f32 * tau; (c.0 + c.2 * u.cos(), c.1 + c.2 * u.sin()) }).collect::<Vec<_>>();
    if d >= a.2 + b.2 || d < 1e-4 { return circle(a); }
    let along = (a.2 * a.2 - b.2 * b.2 + d * d) / (2.0 * d);
    let h = (a.2 * a.2 - along * along).max(0.0).sqrt();
    let (bx, by) = (a.0 + along * dx / d, a.1 + along * dy / d);
    let (p1, p2) = ((bx - h * dy / d, by + h * dx / d), (bx + h * dy / d, by - h * dx / d));
    // Walk round a circle from one point to another, the way that passes the angle `via`.
    let walk = |c: (f32, f32, f32), from: (f32, f32), to: (f32, f32), via: f32, out: &mut Vec<(f32, f32)>| {
        let t0 = (from.1 - c.1).atan2(from.0 - c.0);
        let mut span = ((to.1 - c.1).atan2(to.0 - c.0) - t0).rem_euclid(tau);
        if (via - t0).rem_euclid(tau) > span { span -= tau; }
        for i in 0..=steps { let u = t0 + span * i as f32 / steps as f32; out.push((c.0 + c.2 * u.cos(), c.1 + c.2 * u.sin())); }
    };
    let mut out = vec![];
    walk(a, p1, p2, (-dy).atan2(-dx), &mut out);
    walk(b, p2, p1, (-dy).atan2(-dx), &mut out);
    out
}
/// A four-pointed star with curved sides.
fn star(x: f32, y: f32, s: f32) -> Vec<(f32, f32)> {
    let tips = [(x, y - s), (x + s, y), (x, y + s), (x - s, y)];
    let mut out = vec![];
    for i in 0..4 {
        let (p0, p3) = (tips[i], tips[(i + 1) % 4]);
        let c = (x + (p0.0 + p3.0 - 2.0 * x) * 0.22, y + (p0.1 + p3.1 - 2.0 * y) * 0.22);
        for k in 0..5 {
            let u = k as f32 / 5.0;
            let (a, b, d) = ((1.0 - u).powi(3), 3.0 * (1.0 - u) * u, u.powi(3));
            out.push((a * p0.0 + b * c.0 + d * p3.0, a * p0.1 + b * c.1 + d * p3.1));
        }
    }
    out
}

/// Draws in a 64 x 64 box placed at (x, y) and scaled to `size`.
struct Pen<'a> { g: &'a crate::gfx::Gfx, x: f32, y: f32, s: f32 }
impl Pen<'_> {
    fn p(&self, x: f32, y: f32) -> Vector2 { v(self.x + x * self.s, self.y + y * self.s) }
    fn pts(&self, q: &[(f32, f32)]) -> Vec<Vector2> { q.iter().map(|&(x, y)| self.p(x, y)).collect() }
    fn dot(&self, x: f32, y: f32, r: f32, c: Argb) { let q = self.p(x, y); self.g.dot(q.X, q.Y, r * self.s, c); }
    fn line(&self, q: &[(f32, f32)], c: Argb, w: f32) { self.g.line(&self.pts(q), c, (w * self.s).max(0.9), None); }
    fn poly(&self, q: &[(f32, f32)], c: Argb) { self.g.poly(&self.pts(q), c); }
    /// A filled shape shaded from `top` to `bottom`, in thin bands.
    fn shaded(&self, q: &[(f32, f32)], top: Argb, bottom: Argb) {
        let pts = self.pts(q);
        let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for p in &pts { x0 = x0.min(p.X); x1 = x1.max(p.X); y0 = y0.min(p.Y); y1 = y1.max(p.Y); }
        if x0 > x1 { return; }
        // A soft shadow under the shape.
        let shadow: Vec<Vector2> = pts.iter().map(|p| v(p.X, p.Y + 1.5)).collect();
        self.g.poly(&shadow, 0x1C040918);
        let bands = ((y1 - y0) * self.g.scale / 2.5).clamp(3.0, 16.0) as usize;
        for i in 0..bands {
            let a = y0 + (y1 - y0) * i as f32 / bands as f32;
            let b = y0 + (y1 - y0) * (i + 1) as f32 / bands as f32;
            let (a, b) = (if i == 0 { a - 2.0 } else { a }, if i == bands - 1 { b + 2.0 } else { b });
            self.g.clip(x0 - 2.0, a, x1 - x0 + 4.0, b - a);
            self.g.poly(&pts, mix(top, bottom, (i as f32 + 0.5) / bands as f32));
            self.g.unclip();
        }
    }
    fn sun(&self, cx: f32, cy: f32, r: f32, w: f32, op: f32) {
        let rw = r * w;
        for i in 0..8 {
            let u = i as f32 * std::f32::consts::FRAC_PI_4;
            let (a, b) = (r * 1.52 + rw / 2.0, r * 2.12 - rw / 2.0);
            self.line(&[(cx + u.sin() * a, cy - u.cos() * a), (cx + u.sin() * b, cy - u.cos() * b)], alpha(0xFFFFD257, op), rw);
        }
        self.dot(cx, cy + 1.5 / self.s, r, 0x1C040918);
        // The disc, lighter towards its upper left.
        let steps = 7;
        for k in 0..steps {
            let f = k as f32 / steps as f32;
            let d = 0.32 * r * f;
            self.dot(cx - d * 0.55, cy - d * 0.83, r * (1.0 - 0.8 * f), mix(0xFFFFC43A, 0xFFFFF6CF, f));
        }
    }
    fn moon(&self, cx: f32, cy: f32, r: f32) {
        let q = crescent((cx, cy, r), (cx + r * 0.5625, cy - r * 0.5, r * 0.875), 14);
        self.shaded(&q, 0xFFFFFFFF, 0xFFC6D2F4);
    }
}

/// One condition's drawing, `size` units square at (x, y). `anim` is the clock when the parts may move.
fn draw(g: &crate::gfx::Gfx, c: Cond, night: bool, x: f32, y: f32, size: f32, anim: Option<f32>) {
    let k = g.ltr(x, size);
    let p = Pen { g, x, y, s: size / 64.0 };
    let small = size < 40.0;
    let t = anim.unwrap_or(0.0);
    let live = anim.is_some();
    // Clouds drift a few units one way or the other; nothing moves without animation.
    let da = if live { -2.5 + 5.0 * sway(t, 11.0) } else { 0.0 };
    let db = if live { 2.0 - 4.0 * sway(t, 14.0) } else { 0.0 };
    let rays = if live { 0.74 + 0.26 * sway(t, 8.0) } else { 1.0 };
    let w = if small { 0.34 } else { 0.28 };
    let front = |dx: f32, dy: f32, k: f32| cloud(dx, dy, k);
    match c {
        Cond::Clear if night => {
            p.moon(30.0, 34.0, 16.0);
            let stars: &[(f32, f32, f32, f32, f32)] = if small { &[(47.0, 15.0, 6.0, 7.0, 0.0), (55.0, 35.0, 4.4, 9.0, 3.0)] } else { &[(47.0, 15.0, 5.0, 7.0, 0.0), (55.0, 35.0, 3.4, 9.0, 3.0), (45.0, 51.0, 2.6, 8.0, 5.0)] };
            for &(sx, sy, s, d, dl) in stars { p.poly(&star(sx, sy, s), alpha(0xFFFFFFFF, if live { 0.5 + 0.5 * sway(t + dl, d) } else { 1.0 })); }
        }
        Cond::Clear => p.sun(32.0, 32.0, 12.5, w, rays),
        Cond::Partly => {
            if night { p.moon(44.0, 21.0, 11.0); } else { p.sun(43.0, 22.0, 11.0, w, rays); }
            p.shaded(&front(-5.0 + da, 9.0, 0.9), 0xFFFFFFFF, 0xFFD3DDE9);
        }
        Cond::Cloudy => {
            p.shaded(&front(16.0 + db, -4.0, 0.74), 0xFFC3CEDB, 0xFF93A2B6);
            p.shaded(&front(-4.0 + da, 6.0, 1.0), 0xFFFFFFFF, 0xFFD3DDE9);
        }
        Cond::Rain => {
            p.shaded(&front(0.0, -12.0, 1.0), 0xFFC9D2DE, 0xFF8E9CB0);
            let (sin, cos) = 20f32.to_radians().sin_cos();
            for (x0, dl) in [(21.0, 0.0), (32.0, 0.8), (43.0, 1.6)] {
                let (ox, oy, op) = if live { drop_at(((t + dl) / 2.4).rem_euclid(1.0)) } else { (0.0, 0.0, 1.0) };
                // A rounded bar turned 20 degrees about (x0, 48), as in the design.
                let rot = |px: f32, py: f32| (x0 + (px - x0) * cos - (py - 48.0) * sin + ox, 48.0 + (px - x0) * sin + (py - 48.0) * cos + oy);
                p.line(&[rot(x0 + 1.9, 43.9), rot(x0 + 1.9, 51.6)], alpha(0xFF8EC5FF, op), 3.8);
            }
        }
        Cond::Thunder => {
            p.shaded(&front(0.0, -12.0, 1.0), 0xFFA9B4C3, 0xFF69768B);
            let op = if live { flash_at(t) } else { 1.0 };
            p.poly(&[(36.0, 33.0), (24.0, 49.0), (31.5, 49.0), (27.0, 62.0), (41.5, 44.5), (33.5, 44.5), (39.0, 33.0)], alpha(0xFFFFD54A, op));
        }
        Cond::Snow => {
            p.shaded(&front(0.0, -12.0, 1.0), 0xFFFFFFFF, 0xFFD3DDE9);
            for (fx, dl) in [(21.0, 0.0), (32.0, 1.7), (43.0, 3.4)] {
                let (ox, oy, op) = if live { flake_at(((t + dl) / 5.0).rem_euclid(1.0)) } else { (0.0, 0.0, 1.0) };
                let (cx, cy) = (fx + ox, 50.0 + oy);
                for deg in [0.0f32, 60.0, 120.0] {
                    let (s, c) = deg.to_radians().sin_cos();
                    p.line(&[(cx - 4.4 * c, cy - 4.4 * s), (cx + 4.4 * c, cy + 4.4 * s)], alpha(0xFFFFFFFF, op), 1.7);
                }
            }
        }
        Cond::Fog => {
            p.shaded(&front(0.0, -14.0, 1.0), 0xFFFFFFFF, 0xFFD3DDE9);
            for (bx, by, bw, op, d) in [(12.0, 40.0, 40.0, 0.92, da), (16.0, 47.5, 32.0, 0.75, db), (20.0, 55.0, 24.0, 0.55, da)] {
                let q = p.p(bx + d, by);
                g.fill(q.X, q.Y, bw * p.s, 4.2 * p.s, 2.1 * p.s, alpha(0xFFEEF2F7, op));
            }
        }
        Cond::Mist => {
            for (wx, wy, count, op, d) in [(10.0, 22.0, 4, 0.92, da), (15.0, 34.0, 3, 0.68, db), (20.0, 46.0, 2, 0.45, da)] {
                let mut q = vec![(wx + d, wy)];
                for s in 0..count {
                    let x0 = wx + d + 11.0 * s as f32;
                    let cy = wy + if s % 2 == 0 { -3.4 } else { 3.4 };
                    for i in 1..=6 { let u = i as f32 / 6.0; q.push((x0 + 11.0 * u, (1.0 - u) * (1.0 - u) * wy + 2.0 * (1.0 - u) * u * cy + u * u * wy)); }
                }
                p.line(&q, alpha(0xFFEEF2F7, op), 4.2);
            }
        }
    }
    g.unltr(k);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates_and_times() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11017);
        assert_eq!(iso("2026-12-19T10:00:00Z"), Some(1797674400));
        assert_eq!(iso("2026-12-19T10:00"), Some(1797674400));
        for bad in ["", "2026-13-01T00:00:00Z", "2026-12-19T-1:00:00Z", "nonsense-and-more", "2026-12-19 10:00:00", "2026-12-19T25:00:00Z"] { assert_eq!(iso(bad), None, "{bad}"); }
        // 1970-01-01 was a Thursday; the card counts Sunday as 0.
        assert_eq!((days_from_civil(2026, 12, 19) + 4).rem_euclid(7), 6);
        // 22:00 UTC is the same day in London and the next day five hours east.
        let late = iso("2026-12-19T22:00:00Z").unwrap();
        assert_eq!(day_of(late, 0), days_from_civil(2026, 12, 19));
        assert_eq!(day_of(late, 5 * 3600), days_from_civil(2026, 12, 20));
    }
    #[test]
    fn codes_map_to_conditions() {
        assert_eq!(wmo(0), Some(Cond::Clear));
        assert_eq!(wmo(1), Some(Cond::Clear));
        assert_eq!(wmo(2), Some(Cond::Partly));
        assert_eq!(wmo(3), Some(Cond::Cloudy));
        assert_eq!(wmo(45), Some(Cond::Fog));
        assert_eq!(wmo(10), Some(Cond::Mist));
        assert_eq!(wmo(53), Some(Cond::Rain));
        assert_eq!(wmo(81), Some(Cond::Rain));
        assert_eq!(wmo(73), Some(Cond::Snow));
        assert_eq!(wmo(86), Some(Cond::Snow));
        assert_eq!(wmo(95), Some(Cond::Thunder));
        assert_eq!(wmo(-1), None);
        assert_eq!(wmo(100), None);
        assert_eq!(symbol("clearsky_night"), Some((Cond::Clear, true)));
        assert_eq!(symbol("fair_day"), Some((Cond::Clear, false)));
        assert_eq!(symbol("partlycloudy_polartwilight"), Some((Cond::Partly, false)));
        assert_eq!(symbol("cloudy"), Some((Cond::Cloudy, false)));
        assert_eq!(symbol("lightrainshowers_day"), Some((Cond::Rain, false)));
        assert_eq!(symbol("heavyrainandthunder"), Some((Cond::Thunder, false)));
        assert_eq!(symbol("lightsleet"), Some((Cond::Snow, false)));
        assert_eq!(symbol("snowshowers_night"), Some((Cond::Snow, true)));
        assert_eq!(symbol("fog"), Some((Cond::Fog, false)));
        assert_eq!(symbol("tornado"), None);
    }
    const OM: &str = r#"{"latitude":51.51147,"longitude":-0.13078308,"utc_offset_seconds":0,"timezone":"Europe/London","current":{"time":1797675300,"interval":900,"temperature_2m":9.0,"weather_code":3,"is_day":1},"hourly":{"time":[1797674400,1797678000,1797681600,1797685200,1797688800,1797692400,1797696000,1797699600,1797703200,1797706800],"temperature_2m":[8.9,9.1,8.6,9.1,8.9,8.8,8.8,9.0,8.9,null],"weather_code":[3,2,53,3,51,51,51,3,3,3],"is_day":[1,1,1,1,1,1,0,0,0,0]},"daily":{"time":[1797638400,1797724800,1797811200,1797897600,1797984000,1798070400,1798156800],"weather_code":[53,53,55,3,3,45,3],"temperature_2m_max":[9.4,8.6,7.7,7.4,5.1,7.6,9.4],"temperature_2m_min":[8.3,7.2,3.7,3.3,2.4,1.5,7.0]}}"#;
    #[test]
    fn reads_open_meteo() {
        let f = parse_open_meteo(OM).unwrap();
        assert_eq!(f.now, Some(Wx { t: 9.0, c: Cond::Cloudy, night: false }));
        assert_eq!((f.hi, f.lo), (9.4, 8.3));
        assert_eq!(f.hours.len(), 9); // the hour with no temperature is left out
        assert_eq!(f.hours[2].1.c, Cond::Rain);
        assert!(f.hours[6].1.night);
        assert_eq!(f.days.len(), 7);
        assert_eq!(f.days[5].c, Cond::Fog);
        let hs = pick_hours(&f.hours, 1797675300);
        assert_eq!(hs.len(), 5);
        assert!(hs[0].0 && !hs[1].0);
        assert_eq!(hs[1].1, 1797674400 + 7200);
        let ds = pick_days(&f.days, 1797675300, f.off);
        assert_eq!(ds.len(), 5);
        assert_eq!(ds[0].at, 1797724800);
        for bad in ["", "{}", "[1,2]", r#"{"current":{"temperature_2m":"hot","weather_code":3}}"#, r#"{"current":{"temperature_2m":9,"weather_code":999}}"#] { assert!(parse_open_meteo(bad).is_none(), "{bad}"); }
        // A reply with nothing but the present still shows it.
        let f = parse_open_meteo(r#"{"current":{"temperature_2m":-3.4,"weather_code":71,"is_day":0}}"#).unwrap();
        // Absurd times are dropped rather than overflowing later sums.
        let g = parse_open_meteo(r#"{"utc_offset_seconds":1e300,"current":{"time":1e300,"temperature_2m":1,"weather_code":0},"hourly":{"time":[1e300,-5],"temperature_2m":[1,2],"weather_code":[0,0]}}"#).unwrap();
        assert!(g.hours.is_empty());
        assert_eq!(pick_hours(&g.hours, unix()).len(), 0);
        assert_eq!((f.hi, f.lo, f.hours.len(), f.days.len()), (-3.4, -3.4, 0, 0));
    }
    const MET: &str = r#"{"type":"Feature","properties":{"timeseries":[
        {"time":"2026-12-19T10:00:00Z","data":{"instant":{"details":{"air_temperature":8.6}},"next_1_hours":{"summary":{"symbol_code":"partlycloudy_day"}},"next_6_hours":{"summary":{"symbol_code":"rain"}}}},
        {"time":"2026-12-19T11:00:00Z","data":{"instant":{"details":{"air_temperature":8.8}},"next_1_hours":{"summary":{"symbol_code":"clearsky_day"}},"next_6_hours":{"summary":{"symbol_code":"partlycloudy_day"}}}},
        {"time":"2026-12-19T12:00:00Z","data":{"instant":{"details":{"air_temperature":9.6}},"next_1_hours":{"summary":{"symbol_code":"cloudy"}},"next_6_hours":{"summary":{"symbol_code":"lightrain"}}}},
        {"time":"2026-12-19T22:00:00Z","data":{"instant":{"details":{"air_temperature":5.0}},"next_1_hours":{"summary":{"symbol_code":"clearsky_night"}}}},
        {"time":"2026-12-20T06:00:00Z","data":{"instant":{"details":{"air_temperature":2.0}},"next_6_hours":{"summary":{"symbol_code":"fog"}}}},
        {"time":"2026-12-20T12:00:00Z","data":{"instant":{"details":{"air_temperature":7.0}},"next_6_hours":{"summary":{"symbol_code":"snow"}}}},
        {"time":"2026-12-20T18:00:00Z","data":{"instant":{"details":{}},"next_6_hours":{"summary":{"symbol_code":"snow"}}}},
        {"time":"garbage","data":{}}
    ]}}"#;
    #[test]
    fn reads_met_norway() {
        let now = iso("2026-12-19T11:20:00Z").unwrap();
        let f = parse_met(MET, 0, now).unwrap();
        assert_eq!(f.now, Some(Wx { t: 8.8, c: Cond::Clear, night: false }));
        assert_eq!((f.hi, f.lo), (9.6, 5.0));
        assert_eq!(f.hours.len(), 4);
        assert!(f.hours[3].1.night);
        assert_eq!(f.days.len(), 2);
        assert_eq!(f.days[0].c, Cond::Rain); // the six-hour symbol nearest midday: "lightrain" at 12:00
        assert_eq!((f.days[1].c, f.days[1].hi, f.days[1].lo), (Cond::Snow, 7.0, 2.0));
        // In a place five hours ahead, 22:00 UTC is already the next day.
        let f = parse_met(MET, 5 * 3600, now).unwrap();
        assert_eq!(f.days.len(), 2);
        assert_eq!(f.days[1].lo, 2.0);
        assert!(parse_met("", 0, now).is_none());
        assert!(parse_met(r#"{"properties":{"timeseries":[]}}"#, 0, now).is_none());
    }
    #[test]
    fn an_old_forecast_moves_on() {
        let f = parse_open_meteo(OM).unwrap();
        let at = 1797675300;
        // Within the hour nothing changes.
        assert_eq!(as_of(f.clone(), at, at + 1800), f);
        // Three hours on, the hour that has come is shown as now: 13:00 UTC, cloudy at 9.1.
        let g = as_of(f.clone(), at, 1797674400 + 3 * 3600 + 600);
        assert_eq!(g.now, Some(f.hours[3].1));
        assert_eq!((g.hi, g.lo), (f.hi, f.lo));
        // The next morning the high and low are the new day's, not yesterday's.
        let h = as_of(f.clone(), at, 1797724800 + 3600);
        assert_eq!((h.hi, h.lo), (8.6, 7.2));
        assert_eq!(h.now, f.now); // no hour that far ahead: the last known moment stays
        // Older than every day it knows: kept as it was.
        let old = as_of(f.clone(), at, at + 30 * 86400);
        assert_eq!((old.hi, old.lo), (f.hi, f.lo));
    }
    #[test]
    fn temperatures() {
        assert_eq!(fmt_temp(19.4, false), "19\u{B0}");
        assert_eq!(fmt_temp(-2.0, false), "\u{2212}2\u{B0}");
        assert_eq!(fmt_temp(-0.3, false), "0\u{B0}");
        assert_eq!(fmt_temp(20.0, true), "68\u{B0}");
        assert_eq!(fmt_temp(-40.0, true), "\u{2212}40\u{B0}");
    }
    #[test]
    fn cache_round_trip() {
        let f = parse_open_meteo(OM).unwrap();
        let line = save("om,51.51,-0.13", 1797675400, &f);
        assert!(!line.contains('\n'));
        let (at, g) = load(&line, "om,51.51,-0.13").unwrap();
        assert_eq!(at, 1797675400);
        assert_eq!(g.now, f.now);
        assert_eq!(g.hours.len(), f.hours.len());
        assert_eq!(g.days, f.days);
        assert!(load(&line, "met,51.51,-0.13").is_none());
        for bad in ["", "|||||", "om,51.51,-0.13|x|0|9:2:0|1:1||", "om,51.51,-0.13|1|0|9:99:0|1:1||"] { assert!(load(bad, "om,51.51,-0.13").is_none(), "{bad}"); }
    }
    #[test]
    fn addresses_round_the_place() {
        let u = url(false, 31.520412, 74.358749);
        assert!(u.contains("latitude=31.52&longitude=74.36"));
        let u = url(true, 51.5072, -0.1276);
        assert!(u.starts_with("https://api.met.no/") && u.ends_with("lat=51.51&lon=-0.13"));
    }
    #[test]
    fn motion() {
        for i in 0..100 {
            let t = i as f32 * 0.37;
            let s = sway(t, 11.0);
            assert!((0.0..=1.0).contains(&s));
            let p = i as f32 / 100.0;
            let (_, y, o) = drop_at(p);
            assert!((-4.0..=8.0).contains(&y) && (0.0..=1.0).contains(&o));
            let (x, y, o) = flake_at(p);
            assert!((-1.0..=1.6).contains(&x) && (-4.0..=8.0).contains(&y) && (0.0..=1.0).contains(&o));
        }
        assert_eq!(sway(0.0, 8.0), 0.0);
        assert!((sway(8.0, 8.0) - 1.0).abs() < 1e-5);
        assert_eq!(flash_at(1.0), 1.0);
        assert!((flash_at(12.0 * 0.982) - 0.4).abs() < 0.01);
        let dim = (0..1200).filter(|i| flash_at(*i as f32 / 100.0) < 0.99).count();
        assert!((10..=30).contains(&dim), "{dim}"); // dimmed for roughly 150-300 ms of every 12 s
        assert!(moves(Cond::Rain, 3.0) && !moves(Cond::Thunder, 3.0) && moves(Cond::Thunder, 11.7));
    }
    #[test]
    fn shapes_stay_in_their_box() {
        let all: Vec<(f32, f32)> = [cloud(0.0, 0.0, 1.0), cloud(-5.0, 9.0, 0.9), cloud(16.0, -4.0, 0.74), cloud(0.0, -14.0, 1.0), star(55.0, 35.0, 4.4), crescent((30.0, 34.0, 16.0), (39.0, 26.0, 14.0), 14)].concat();
        for (x, y) in all { assert!((-3.0..=67.0).contains(&x) && (-3.0..=67.0).contains(&y), "{x},{y}"); }
        let c = cloud(0.0, 0.0, 1.0);
        let (top, left) = c.iter().fold((f32::MAX, f32::MAX), |m, p| (m.0.min(p.1), m.1.min(p.0)));
        assert!((top - 15.0).abs() < 1.5 && (left - 9.0).abs() < 1.5, "{top} {left}");
        // Every point of the crescent is inside the moon and not inside the circle cut from it.
        for (x, y) in crescent((30.0, 34.0, 16.0), (39.0, 26.0, 14.0), 14) {
            assert!(((x - 30.0).hypot(y - 34.0)) <= 16.01);
            assert!(((x - 39.0).hypot(y - 26.0)) >= 13.99);
        }
    }
}
