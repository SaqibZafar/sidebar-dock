//! World clocks: up to six cities, each with its time, whether it is day or night there, and how far it is from
//! local time. Times come from Windows' own time zone database, so daylight saving is always right. Nothing goes online.
use super::*;
use crate::ui::{IW, IX};
#[cfg(windows)]
use {std::collections::HashMap, std::sync::OnceLock, windows::Win32::Foundation::SYSTEMTIME, windows::Win32::System::Time::*};

#[derive(Default)]
pub struct State {}

pub static SPEC: Spec = Spec { id: "world", name: "World clocks", height, paint, click, tick: no_tick, data: no_data, settings, animated: still };
const KIND: usize = WORLD;
const KEY: &str = "world.cities";
pub const MAX: usize = 6;

/// The cities on offer, in English (shown through `t`). `ZONES` holds the same cities in the same order: the Windows
/// time zone key name, and the position used to tell day from night.
pub const NAMES: [&str; 92] = [
    "Makkah", "Madinah", "Jeddah", "Riyadh", "Kuwait City", "Doha", "Manama", "Sanaa", "Dubai", "Abu Dhabi", "Muscat",
    "Baghdad", "Tehran", "Jerusalem", "Gaza", "Amman", "Damascus", "Beirut", "Istanbul", "Ankara", "Baku", "Cairo",
    "Karachi", "Lahore", "Islamabad", "Kabul", "Delhi", "Mumbai", "Dhaka", "Kathmandu", "Colombo", "Male", "Tashkent",
    "Jakarta", "Kuala Lumpur", "Singapore", "Bangkok", "Yangon", "Manila", "Beijing", "Hong Kong", "Taipei", "Seoul", "Tokyo",
    "London", "Dublin", "Lisbon", "Paris", "Brussels", "Madrid", "Amsterdam", "Berlin", "Rome", "Vienna", "Stockholm", "Oslo",
    "Warsaw", "Sarajevo", "Budapest", "Athens", "Bucharest", "Helsinki", "Kyiv", "Moscow", "Kazan", "Reykjavik",
    "Casablanca", "Algiers", "Tunis", "Tripoli", "Lagos", "Dakar", "Accra", "Khartoum", "Addis Ababa", "Mogadishu", "Nairobi",
    "Dar es Salaam", "Johannesburg", "Cape Town",
    "New York", "Toronto", "Montreal", "Chicago", "Houston", "Denver", "Los Angeles", "Mexico City", "Bogota", "Buenos Aires",
    "Sydney", "Auckland",
];
pub const ZONES: [(&str, f64, f64); 92] = [
    ("Arab Standard Time", 21.42, 39.83), ("Arab Standard Time", 24.47, 39.61), ("Arab Standard Time", 21.49, 39.19), ("Arab Standard Time", 24.71, 46.68),
    ("Arab Standard Time", 29.38, 47.99), ("Arab Standard Time", 25.29, 51.53), ("Arab Standard Time", 26.23, 50.59), ("Arab Standard Time", 15.37, 44.19),
    ("Arabian Standard Time", 25.20, 55.27), ("Arabian Standard Time", 24.45, 54.38), ("Arabian Standard Time", 23.59, 58.41),
    ("Arabic Standard Time", 33.31, 44.36), ("Iran Standard Time", 35.69, 51.39), ("Israel Standard Time", 31.78, 35.22), ("West Bank Standard Time", 31.50, 34.47),
    ("Jordan Standard Time", 31.95, 35.93), ("Syria Standard Time", 33.51, 36.29), ("Middle East Standard Time", 33.89, 35.50),
    ("Turkey Standard Time", 41.01, 28.98), ("Turkey Standard Time", 39.93, 32.86), ("Azerbaijan Standard Time", 40.41, 49.87), ("Egypt Standard Time", 30.04, 31.24),
    ("Pakistan Standard Time", 24.86, 67.00), ("Pakistan Standard Time", 31.52, 74.36), ("Pakistan Standard Time", 33.68, 73.05), ("Afghanistan Standard Time", 34.56, 69.21),
    ("India Standard Time", 28.61, 77.21), ("India Standard Time", 19.08, 72.88), ("Bangladesh Standard Time", 23.81, 90.41), ("Nepal Standard Time", 27.72, 85.32),
    ("Sri Lanka Standard Time", 6.93, 79.86), ("West Asia Standard Time", 4.18, 73.51), ("West Asia Standard Time", 41.30, 69.24),
    ("SE Asia Standard Time", -6.21, 106.85), ("Singapore Standard Time", 3.14, 101.69), ("Singapore Standard Time", 1.35, 103.82), ("SE Asia Standard Time", 13.76, 100.50),
    ("Myanmar Standard Time", 16.87, 96.20), ("Singapore Standard Time", 14.60, 120.98), ("China Standard Time", 39.90, 116.41), ("China Standard Time", 22.32, 114.17),
    ("Taipei Standard Time", 25.03, 121.57), ("Korea Standard Time", 37.57, 126.98), ("Tokyo Standard Time", 35.68, 139.69),
    ("GMT Standard Time", 51.51, -0.13), ("GMT Standard Time", 53.35, -6.26), ("GMT Standard Time", 38.72, -9.14), ("Romance Standard Time", 48.86, 2.35),
    ("Romance Standard Time", 50.85, 4.35), ("Romance Standard Time", 40.42, -3.70), ("W. Europe Standard Time", 52.37, 4.90), ("W. Europe Standard Time", 52.52, 13.40),
    ("W. Europe Standard Time", 41.90, 12.50), ("W. Europe Standard Time", 48.21, 16.37), ("W. Europe Standard Time", 59.33, 18.07), ("W. Europe Standard Time", 59.91, 10.75),
    ("Central European Standard Time", 52.23, 21.01), ("Central European Standard Time", 43.86, 18.41), ("Central Europe Standard Time", 47.50, 19.04),
    ("GTB Standard Time", 37.98, 23.73), ("GTB Standard Time", 44.43, 26.10), ("FLE Standard Time", 60.17, 24.94), ("FLE Standard Time", 50.45, 30.52),
    ("Russian Standard Time", 55.76, 37.62), ("Russian Standard Time", 55.79, 49.12), ("Greenwich Standard Time", 64.15, -21.94),
    ("Morocco Standard Time", 33.57, -7.59), ("W. Central Africa Standard Time", 36.75, 3.06), ("W. Central Africa Standard Time", 36.81, 10.18),
    ("Libya Standard Time", 32.89, 13.19), ("W. Central Africa Standard Time", 6.52, 3.38), ("Greenwich Standard Time", 14.72, -17.47), ("Greenwich Standard Time", 5.60, -0.19),
    ("Sudan Standard Time", 15.50, 32.56), ("E. Africa Standard Time", 9.03, 38.74), ("E. Africa Standard Time", 2.05, 45.32), ("E. Africa Standard Time", -1.29, 36.82),
    ("E. Africa Standard Time", -6.79, 39.21), ("South Africa Standard Time", -26.20, 28.05), ("South Africa Standard Time", -33.92, 18.42),
    ("Eastern Standard Time", 40.71, -74.01), ("Eastern Standard Time", 43.65, -79.38), ("Eastern Standard Time", 45.50, -73.57), ("Central Standard Time", 41.88, -87.63),
    ("Central Standard Time", 29.76, -95.37), ("Mountain Standard Time", 39.74, -104.99), ("Pacific Standard Time", 34.05, -118.24),
    ("Central Standard Time (Mexico)", 19.43, -99.13), ("SA Pacific Standard Time", 4.71, -74.07), ("Argentina Standard Time", -34.60, -58.38),
    ("AUS Eastern Standard Time", -33.87, 151.21), ("New Zealand Standard Time", -36.85, 174.76),
];
const DEFAULT: [&str; 3] = ["Makkah", "London", "New York"];
const D: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// macOS names its time zones after cities. This gives the one that matches a Windows key name.
#[cfg(target_os = "macos")]
fn iana(key: &str) -> Option<&'static str> {
    const Z: [(&str, &str); 50] = [
        ("Arab Standard Time", "Asia/Riyadh"), ("Arabian Standard Time", "Asia/Dubai"), ("Arabic Standard Time", "Asia/Baghdad"), ("Iran Standard Time", "Asia/Tehran"),
        ("Israel Standard Time", "Asia/Jerusalem"), ("West Bank Standard Time", "Asia/Gaza"), ("Jordan Standard Time", "Asia/Amman"), ("Syria Standard Time", "Asia/Damascus"),
        ("Middle East Standard Time", "Asia/Beirut"), ("Turkey Standard Time", "Europe/Istanbul"), ("Azerbaijan Standard Time", "Asia/Baku"), ("Egypt Standard Time", "Africa/Cairo"),
        ("Pakistan Standard Time", "Asia/Karachi"), ("Afghanistan Standard Time", "Asia/Kabul"), ("India Standard Time", "Asia/Kolkata"), ("Bangladesh Standard Time", "Asia/Dhaka"),
        ("Nepal Standard Time", "Asia/Kathmandu"), ("Sri Lanka Standard Time", "Asia/Colombo"), ("West Asia Standard Time", "Asia/Tashkent"), ("SE Asia Standard Time", "Asia/Bangkok"),
        ("Singapore Standard Time", "Asia/Singapore"), ("Myanmar Standard Time", "Asia/Yangon"), ("China Standard Time", "Asia/Shanghai"), ("Taipei Standard Time", "Asia/Taipei"),
        ("Korea Standard Time", "Asia/Seoul"), ("Tokyo Standard Time", "Asia/Tokyo"), ("GMT Standard Time", "Europe/London"), ("Romance Standard Time", "Europe/Paris"),
        ("W. Europe Standard Time", "Europe/Berlin"), ("Central European Standard Time", "Europe/Warsaw"), ("Central Europe Standard Time", "Europe/Budapest"), ("GTB Standard Time", "Europe/Bucharest"),
        ("FLE Standard Time", "Europe/Kiev"), ("Russian Standard Time", "Europe/Moscow"), ("Greenwich Standard Time", "Atlantic/Reykjavik"), ("Morocco Standard Time", "Africa/Casablanca"),
        ("W. Central Africa Standard Time", "Africa/Lagos"), ("Libya Standard Time", "Africa/Tripoli"), ("Sudan Standard Time", "Africa/Khartoum"), ("E. Africa Standard Time", "Africa/Nairobi"),
        ("South Africa Standard Time", "Africa/Johannesburg"), ("Eastern Standard Time", "America/New_York"), ("Central Standard Time", "America/Chicago"), ("Mountain Standard Time", "America/Denver"),
        ("Pacific Standard Time", "America/Los_Angeles"), ("Central Standard Time (Mexico)", "America/Mexico_City"), ("SA Pacific Standard Time", "America/Bogota"), ("Argentina Standard Time", "America/Argentina/Buenos_Aires"),
        ("AUS Eastern Standard Time", "Australia/Sydney"), ("New Zealand Standard Time", "Pacific/Auckland"),
    ];
    Z.iter().find(|z| z.0 == key && !key.is_empty()).map(|z| z.1)
}
#[cfg(target_os = "macos")]
fn has_zone(i: usize) -> bool { ZONES.get(i).is_some_and(|z| offset(z.0, 0).is_some()) }
#[cfg(target_os = "macos")]
fn to_utc(date: (i32, i32, i32), min: i64) -> Option<i64> {
    let local = days(date.0, date.1, date.2) * 1440 + min;
    // The offset depends on the moment itself, so it is looked up twice: once near it, then at it.
    let near = local - crate::os::utc_offset(local * 60) / 60;
    Some(local - crate::os::utc_offset(near * 60) / 60)
}
#[cfg(target_os = "macos")]
pub fn offset(key: &str, utc: i64) -> Option<i64> { crate::os::zone_offset(iana(key)?, utc * 60).map(|s| s / 60) }

/// Every time zone Windows knows, by key name. Read once; a key missing here drops its cities.
#[cfg(windows)]
fn zones() -> &'static HashMap<String, DYNAMIC_TIME_ZONE_INFORMATION> {
    static Z: OnceLock<HashMap<String, DYNAMIC_TIME_ZONE_INFORMATION>> = OnceLock::new();
    Z.get_or_init(|| {
        let mut m = HashMap::new();
        for i in 0..1000 {
            let mut z = DYNAMIC_TIME_ZONE_INFORMATION::default();
            if unsafe { EnumDynamicTimeZoneInformation(i, &mut z) } != 0 { break; }
            let end = z.TimeZoneKeyName.iter().position(|&c| c == 0).unwrap_or(z.TimeZoneKeyName.len());
            m.insert(String::from_utf16_lossy(&z.TimeZoneKeyName[..end]), z);
        }
        m
    })
}
#[cfg(windows)]
fn has_zone(i: usize) -> bool { ZONES.get(i).is_some_and(|z| zones().contains_key(z.0)) }

/// The chosen cities from the setting: names separated by commas. Unknown names and repeats are dropped, and at
/// most six are kept. With no setting at all, the default three.
pub fn parse(s: Option<&str>) -> Vec<usize> {
    let mut out = vec![];
    let names: Vec<&str> = match s { Some(s) => s.split(',').map(str::trim).collect(), None => DEFAULT.to_vec() };
    for name in names {
        if let Some(i) = NAMES.iter().position(|c| *c == name) { if !out.contains(&i) && out.len() < MAX { out.push(i); } }
    }
    out
}
pub fn join(list: &[usize]) -> String { list.iter().filter_map(|&i| NAMES.get(i).copied()).collect::<Vec<_>>().join(",") }
/// The cities to show: the chosen ones whose time zone this PC has.
fn chosen(a: &App) -> Vec<usize> { parse(a.kv(KEY)).into_iter().filter(|&i| has_zone(i)).collect() }

/// Days since 1 January 1970 for a calendar date (any year, proleptic Gregorian).
pub fn days(y: i32, m: i32, d: i32) -> i64 {
    let (y, m) = (y as i64 - if m <= 2 { 1 } else { 0 }, m as i64);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d as i64 - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}
/// The calendar date for a count of days since 1 January 1970.
pub fn civil(z: i64) -> (i32, i32, i32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    ((yoe + era * 400 + if m <= 2 { 1 } else { 0 }) as i32, m as i32, d as i32)
}
/// 0 for Sunday.
pub fn weekday(z: i64) -> usize { (z + 4).rem_euclid(7) as usize }
#[cfg(windows)]
fn minutes(s: &SYSTEMTIME) -> i64 { days(s.wYear as i32, s.wMonth as i32, s.wDay as i32) * 1440 + s.wHour as i64 * 60 + s.wMinute as i64 }

/// The instant a local date and time stands for, in UTC, as minutes since 1970. None when Windows cannot convert it.
#[cfg(windows)]
fn to_utc(date: (i32, i32, i32), min: i64) -> Option<i64> {
    let (y, m, d) = civil(days(date.0, date.1, date.2) + min.div_euclid(1440));
    if !(1601..=30827).contains(&y) { return None; }
    let min = min.rem_euclid(1440);
    let local = SYSTEMTIME { wYear: y as u16, wMonth: m as u16, wDay: d as u16, wHour: (min / 60) as u16, wMinute: (min % 60) as u16, ..Default::default() };
    let mut utc = SYSTEMTIME::default();
    unsafe { TzSpecificLocalTimeToSystemTimeEx(None, &local, &mut utc).ok()? };
    Some(minutes(&utc))
}
/// How far ahead of UTC the zone is, in minutes, at an instant (UTC minutes since 1970), daylight saving included.
#[cfg(windows)]
pub fn offset(key: &str, utc: i64) -> Option<i64> {
    let z = zones().get(key)?;
    let (y, m, d) = civil(utc.div_euclid(1440));
    if !(1601..=30827).contains(&y) { return None; }
    let min = utc.rem_euclid(1440);
    let u = SYSTEMTIME { wYear: y as u16, wMonth: m as u16, wDay: d as u16, wHour: (min / 60) as u16, wMinute: (min % 60) as u16, ..Default::default() };
    let mut out = SYSTEMTIME::default();
    unsafe { SystemTimeToTzSpecificLocalTimeEx(Some(z), &u, &mut out).ok()? };
    Some(minutes(&out) - utc)
}

/// "2 h behind", "5 h 30 min ahead", "45 min behind" or "Same time", for a difference in minutes from local time.
pub fn diff_text(d: i64) -> String {
    let (h, m) = (n(&(d.abs() / 60).to_string()), n(&(d.abs() % 60).to_string()));
    match (d.signum(), d.abs() / 60, d.abs() % 60) {
        (0, _, _) => t("Same time").to_string(),
        (-1, 0, _) => tf("{0} min behind", &[&m]),
        (-1, _, 0) => tf("{0} h behind", &[&h]),
        (-1, _, _) => tf("{0} h {1} min behind", &[&h, &m]),
        (_, 0, _) => tf("{0} min ahead", &[&m]),
        (_, _, 0) => tf("{0} h ahead", &[&h]),
        _ => tf("{0} h {1} min ahead", &[&h, &m]),
    }
}

/// One city as it is now: its time of day in minutes, how many days its date is from the local date, its
/// difference from local time in minutes, and whether the sun is up there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clock { pub city: usize, pub min: f64, pub day_shift: i64, pub diff: i64, pub day: bool }
/// Where a city's clock stands when the local clock shows `now` (minutes after midnight) and the city is `diff`
/// minutes ahead: its time of day and how many days it is ahead of the local date.
pub fn shift(now: f64, diff: i64) -> (f64, i64) {
    let m = now + diff as f64;
    (m.rem_euclid(1440.0), m.div_euclid(1440.0) as i64)
}
/// The clocks for the given cities at local date `date` and time `now`. Cities that cannot be converted are left out.
fn clocks(date: (i32, i32, i32), now: f64, list: &[usize]) -> Vec<Clock> {
    let now = if now.is_finite() { now.clamp(0.0, 1440.0 * 2.0) } else { 0.0 };
    let whole = now.floor() as i64;
    let Some(utc) = to_utc(date, whole) else { return vec![] };
    let today = days(date.0, date.1, date.2);
    clocks_at(today, now, utc, today * 1440 + whole - utc, list)
}
/// The same for a local day (days since 1970), time of day, the instant in UTC minutes, and the local offset from UTC.
fn clocks_at(today: i64, now: f64, utc: i64, local: i64, list: &[usize]) -> Vec<Clock> {
    list.iter().filter_map(|&i| {
        let (key, lat, lon) = *ZONES.get(i)?;
        let off = offset(key, utc)?;
        let diff = off - local;
        let (min, day_shift) = shift(now, diff);
        // Sunrise and sunset there, from the same sun calculation as the prayer times.
        let p = crate::prayer::times(civil(today + day_shift), lat, lon, off as f64, 1, false);
        Some(Clock { city: i, min, day_shift, diff, day: min >= p[1] && min < p[4] })
    }).collect()
}

const ROW: f32 = 21.0;
const ROW_L: f32 = 36.0;
fn height(a: &App, size: Size, _w: f32) -> f32 {
    let k = chosen(a).len().max(1) as f32;
    match size { Size::S => 62.0, Size::M => 36.0 + k * ROW + 6.0, Size::L => 34.0 + k * ROW_L + 4.0 }
}
/// The dot: warm by day, slate blue by night. A small picture of the sky there, so its colours are its own.
fn dot(a: &mut App, cx: f32, cy: f32, day: bool) {
    let th = a.th;
    if th.hc { if day { a.g.dot(cx, cy, 3.5, th.ink); } else { a.g.stroke(cx - 3.5, cy - 3.5, 7.0, 7.0, 3.5, th.ink, 1.2); } return; }
    let c = match (day, th.light) { (true, false) => 0xFFFFD56A, (true, true) => 0xFFE3A21A, (false, false) => 0xFF7F93C9, (false, true) => 0xFF5B6FA8 };
    a.g.dot(cx, cy, 3.5, c);
}
fn date_text(date: (i32, i32, i32), shift: i64) -> String {
    let z = days(date.0, date.1, date.2) + shift;
    let (_, m, d) = civil(z);
    tf("{0} {1} {2}", &[t(D[weekday(z) % 7]), &n(&d.to_string()), t(M[(m as usize).clamp(1, 12) - 1])])
}

fn paint(a: &mut App, r: R, size: Size) {
    a.card(r);
    let (ink, ink2) = (a.th.ink, a.th.ink2);
    let list = chosen(a);
    let rows = clocks(a.date, a.now, &list);
    if size == Size::S {
        let (x, w) = (r.x + 10.0, r.w - 20.0);
        let Some(c) = rows.first().copied() else {
            a.g.text(t("World clocks"), x, r.y + 7.0, w, 16.0, META, 400, ink2, Al::L);
            a.g.para(t("Add a city in settings"), x, r.y + 25.0, w, 32.0, META, 400, ink);
            return;
        };
        dot(a, x + 3.5, r.y + 15.0, c.day);
        a.g.text(t(NAMES[c.city]), x + 12.0, r.y + 7.0, w - 12.0, 16.0, META, 400, ink2, Al::L);
        a.g.text(&a.hm_full(c.min), x, r.y + 22.0, w, 22.0, 17.0, 600, ink, Al::L);
        a.g.text(&diff_text(c.diff), x, r.y + 42.0, w, 16.0, META, 400, ink2, Al::L);
        return;
    }
    let (ix, iw, y) = (r.x + 12.0, r.w - 24.0, r.y);
    a.g.text(t("World clocks"), ix, y + 8.0, iw, 18.0, BODY, 600, ink, Al::L);
    if rows.is_empty() {
        a.g.text(t("Add a city in settings"), ix, y + 32.0, iw, ROW, META, 400, ink2, Al::L);
        return;
    }
    // The difference column starts after the longest name, at least where the mockup puts it.
    let nw = rows.iter().map(|c| a.g.width(t(NAMES[c.city]), BODY, 400)).fold(76.0f32, f32::max).min(120.0);
    for (k, c) in rows.into_iter().enumerate() {
        let tm = a.hm_full(c.min);
        if size == Size::M {
            let ry = y + 32.0 + k as f32 * ROW;
            dot(a, ix + 3.5, ry + ROW / 2.0, c.day);
            a.g.text(t(NAMES[c.city]), ix + 12.0, ry, nw + 1.0, ROW, BODY, 400, ink, Al::L);
            let dx = 12.0 + nw + 10.0;
            a.g.text(&diff_text(c.diff), ix + dx, ry, iw - dx - 66.0, ROW, META, 400, ink2, Al::L);
            a.g.text(&tm, ix + iw - 86.0, ry, 86.0, ROW, BODY, 600, ink, Al::R);
        } else {
            let ry = y + 31.0 + k as f32 * ROW_L;
            dot(a, ix + 3.5, ry + 10.0, c.day);
            a.g.text(t(NAMES[c.city]), ix + 12.0, ry, iw - 110.0, 20.0, BODY, 600, ink, Al::L);
            a.g.text(&diff_text(c.diff), ix + 12.0, ry + 17.0, iw - 112.0, 16.0, META, 400, ink2, Al::L);
            a.g.text(&tm, ix + iw - 100.0, ry, 100.0, 20.0, VALUE, 600, ink, Al::R);
            if c.day_shift != 0 { a.g.text(&date_text(a.date, c.day_shift), ix + iw - 100.0, ry + 17.0, 100.0, 16.0, META, 400, ink2, Al::R); }
        }
    }
}

/// Codes: 200 adds a city, 100 + i removes the i-th, 300 + i moves it to the top.
fn click(a: &mut App, code: u32) {
    let mut list = chosen(a);
    match code {
        200 => {
            let rows = clocks(a.date, a.now, &(0..NAMES.len()).collect::<Vec<_>>());
            let mut offer: Vec<(String, String, usize)> = rows.iter().filter(|c| !list.contains(&c.city))
                .map(|c| (t(NAMES[c.city]).to_string(), tf("{0}, {1}", &[&a.hm_full(c.min), &diff_text(c.diff)]), c.city)).collect();
            offer.sort_by(|x, y| x.0.to_lowercase().cmp(&y.0.to_lowercase()));
            let items: Vec<crate::picker::Choice> = offer.iter().map(|o| crate::picker::Choice { label: o.0.clone(), hint: o.1.clone(), on: false }).collect();
            if let Some(k) = a.pick(t("Add a city"), &items) { if let Some(o) = offer.get(k) { if list.len() < MAX { list.push(o.2); } } }
        }
        100..=199 => { let i = (code - 100) as usize; if i < list.len() { list.remove(i); } }
        300..=399 => { let i = (code - 300) as usize; if i < list.len() { let c = list.remove(i); list.insert(0, c); } }
        _ => return,
    }
    a.set_kv(KEY, &join(&list));
}

/// The chosen cities, each with buttons to move it to the top and to remove it, and a button to add another.
fn settings(a: &mut App, y: f32) -> f32 {
    let (ink, ink2, hover, field) = (a.th.ink, a.th.ink2, a.th.hover, a.th.field);
    let list = chosen(a);
    let rows = clocks(a.date, a.now, &list);
    let k = list.len() as f32;
    let h = 30.0 + (k * 31.0).max(22.0) + 38.0;
    a.s_card(y, h);
    a.s_title(t("World clocks"), y);
    if list.is_empty() { a.g.text(t("No cities yet"), IX, y + 29.0, IW, 20.0, META, 400, ink2, Al::L); }
    for (i, &c) in list.iter().enumerate() {
        let ry = y + 29.0 + i as f32 * 31.0;
        a.g.text(t(NAMES[c]), IX, ry, 120.0, 28.0, BODY, 400, ink, Al::L);
        if let Some(cl) = rows.iter().find(|r| r.city == c) { a.g.text(&a.hm_full(cl.min), IX + 120.0, ry, IW - 182.0, 28.0, META, 400, ink2, Al::L); }
        let mut buttons = vec![('\u{E711}', 100 + i as u32, IX + IW - 26.0)];
        if i > 0 { buttons.push(('\u{E74A}', 300 + i as u32, IX + IW - 56.0)); }
        for (icon, code, x) in buttons {
            let hot = a.wz(KIND, code, x, ry + 2.0, 26.0, 24.0);
            a.g.fill(x, ry + 2.0, 26.0, 24.0, 6.0, if hot { hover } else { field });
            a.g.icon(icon, x, ry + 2.0, 26.0, 24.0, 10.0, ink);
        }
    }
    let by = y + h - 36.0;
    if list.len() < MAX { a.s_button(t("Add a city"), IX, by, IW, Act::W(KIND, 200), false); }
    else { a.g.text(t("Up to six cities"), IX, by, IW, 28.0, META, 400, ink2, Al::C); }
    h + GAP
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_zone_exists_on_this_pc() {
        let missing: Vec<&str> = (0..ZONES.len()).filter(|&i| !has_zone(i)).map(|i| ZONES[i].0).collect();
        assert!(missing.is_empty(), "missing time zones: {missing:?}");
        assert!(NAMES.len() >= 60);
        for c in ["Makkah", "Madinah", "Jerusalem", "Istanbul", "Cairo", "Karachi", "Lahore", "Dhaka", "Jakarta", "Kuala Lumpur", "Tehran", "Dubai", "Riyadh", "London", "New York", "Toronto"] {
            assert!(NAMES.contains(&c), "{c}");
        }
        let mut seen = NAMES.to_vec(); seen.sort(); seen.dedup();
        assert_eq!(seen.len(), NAMES.len(), "a city is listed twice");
        // A missing key drops the city instead of failing.
        assert_eq!(offset("No Such Standard Time", 0), None);
    }
    #[test]
    fn daylight_saving_follows_windows() {
        let at = |y, m, d, h: i64| days(y, m, d) * 1440 + h * 60;
        // Summer: London is UTC+1, New York UTC-4. Winter: UTC and UTC-5. Makkah is always UTC+3, Tehran +3:30.
        assert_eq!(offset("GMT Standard Time", at(2026, 7, 1, 12)), Some(60));
        assert_eq!(offset("GMT Standard Time", at(2026, 12, 19, 12)), Some(0));
        assert_eq!(offset("Eastern Standard Time", at(2026, 7, 1, 12)), Some(-240));
        assert_eq!(offset("Eastern Standard Time", at(2026, 12, 19, 12)), Some(-300));
        assert_eq!(offset("Arab Standard Time", at(2026, 7, 1, 12)), Some(180));
        assert_eq!(offset("Iran Standard Time", at(2026, 12, 19, 12)), Some(210));
        assert_eq!(offset("Pakistan Standard Time", at(2026, 12, 19, 12)), Some(300));
        // Europe changes at 01:00 UTC on the last Sunday of March (29 March 2026).
        assert_eq!(offset("GMT Standard Time", at(2026, 3, 29, 0) + 59), Some(0));
        assert_eq!(offset("GMT Standard Time", at(2026, 3, 29, 1)), Some(60));
    }
    #[test]
    fn differences_read_well() {
        assert_eq!(diff_text(0), "Same time");
        assert_eq!(diff_text(-120), "2 h behind");
        assert_eq!(diff_text(330), "5 h 30 min ahead");
        assert_eq!(diff_text(-45), "45 min behind");
        assert_eq!(diff_text(60), "1 h ahead");
        assert_eq!(diff_text(-570), "9 h 30 min behind");
    }
    #[test]
    fn clocks_cross_midnight() {
        assert_eq!(shift(816.0, -120), (696.0, 0));
        assert_eq!(shift(60.0, -600), (900.0, -1));
        assert_eq!(shift(1380.0, 180), (120.0, 1));
        assert_eq!(shift(0.0, 0), (0.0, 0));
    }
    #[test]
    fn dates() {
        assert_eq!(days(1970, 1, 1), 0);
        assert_eq!(days(2000, 3, 1), 11017);
        for z in [-800000, -1, 0, 59, 11016, 20806, 2932896] { let (y, m, d) = civil(z); assert_eq!(days(y, m, d), z); }
        assert_eq!(civil(days(2026, 12, 31) + 1), (2027, 1, 1));
        assert_eq!(civil(days(2024, 2, 28) + 1), (2024, 2, 29));
        assert_eq!(weekday(days(2026, 12, 19)), 6); // a Saturday
        assert_eq!(weekday(days(1970, 1, 1)), 4);
    }
    #[test]
    fn the_setting() {
        assert_eq!(join(&parse(None)), "Makkah,London,New York");
        assert_eq!(parse(Some("")), Vec::<usize>::new());
        assert_eq!(join(&parse(Some(" Tokyo ,Nowhere,Tokyo,Cairo"))), "Tokyo,Cairo");
        let all = NAMES.join(",");
        assert_eq!(parse(Some(&all)).len(), MAX);
        assert_eq!(join(&[usize::MAX, 0]), "Makkah");
    }
    #[test]
    fn day_and_night() {
        // 19 Dec 2026 at 13:36 in Lahore (UTC+5): Makkah 11:36 by day, New York 03:36 at night.
        let utc = days(2026, 12, 19) * 1440 + 816 - 300;
        let mk = offset("Arab Standard Time", utc).unwrap_or(0) - 300;
        let ny = offset("Eastern Standard Time", utc).unwrap_or(0) - 300;
        assert_eq!((mk, ny), (-120, -600));
        let p = crate::prayer::times((2026, 12, 19), 21.42, 39.83, 180.0, 1, false);
        assert!(696.0 >= p[1] && 696.0 < p[4]);
        let p = crate::prayer::times((2026, 12, 19), 40.71, -74.01, -300.0, 1, false);
        assert!(216.0 < p[1]);
        // The whole card for a Lahore PC: Makkah 2 h behind by day, London 5 h behind by day, New York 10 h behind at night.
        let today = days(2026, 12, 19);
        let c = clocks_at(today, 816.0, utc, 300, &parse(None));
        let got: Vec<(f64, i64, i64, bool)> = c.iter().map(|c| (c.min, c.day_shift, c.diff, c.day)).collect();
        assert_eq!(got, vec![(696.0, 0, -120, true), (516.0, 0, -300, true), (216.0, 0, -600, false)]);
        // Just after midnight in Lahore it is still yesterday evening in New York.
        let c = clocks_at(today, 30.0, today * 1440 + 30 - 300, 300, &parse(Some("New York,Auckland")));
        assert_eq!((c[0].min, c[0].day_shift, c[0].day), (870.0, -1, true));
        assert_eq!((c[1].min, c[1].day_shift, c[1].diff), (510.0, 0, 480));
        // Polar night and midnight sun give an answer, never NaN.
        let p = crate::prayer::times((2026, 12, 19), 78.2, 15.6, 60.0, 1, false);
        assert!(p.iter().all(|x| x.is_finite()));
    }
}
