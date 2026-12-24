//! Calendar: the month with Hijri days under each date, and the next events from the user's own calendar link
//! (the private .ics address that Outlook.com, Google Calendar and iCloud give). The iCalendar text is read here,
//! with caps everywhere, so a huge or hostile file can neither hang the dock nor fill its memory.
use super::*;
use std::collections::HashMap;

/// What the widget remembers: the events read from the link, the occurrences worked out for the days on show,
/// and when the link is next fetched.
#[derive(Default)]
pub struct State {
    srcs: Vec<Src>,
    /// Occurrences from today on (a month ahead, or a year when that month is quiet), sorted by start, for the
    /// day and `gen` in `key`.
    occ: Vec<Occ>,
    key: (i64, u32),
    /// The days of the month on show that have something on them, for the month and `gen` in `gkey`. Worked out
    /// on their own, so a month years away cannot crowd today's events out of the caps.
    busy_days: [bool; 31],
    gkey: (i32, i32, u32),
    /// Bumped whenever `srcs` changes, so the occurrences are worked out again.
    gen: u32,
    /// The link last fetched, the tag of the request in flight, seconds until the next fetch.
    sent: Option<String>, tag: u32, wait: u32, busy: bool,
    /// When the link last answered with a calendar (local minute), and what went wrong since, if anything.
    loaded: Option<i64>, err: Option<Fail>,
    /// The large card can show other months: how many months from today's.
    offset: i32,
    /// The first day of the week the region uses (0 Sunday, 1 Monday, 6 Saturday), read once.
    region: Option<usize>,
}
/// What went wrong with the calendar link.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Fail { BadLink, NotCalendar, Offline }
fn err_text(f: Fail) -> &'static str {
    match f { Fail::BadLink => t("That is not a calendar link"), Fail::NotCalendar => t("This link did not return a calendar"), Fail::Offline => t("Could not update the calendar") }
}
/// The same in a few words, for the small card.
fn err_short(f: Fail) -> &'static str { match f { Fail::Offline => t("No connection"), _ => t("Not a calendar link") } }

pub static SPEC: Spec = Spec { id: "calendar", name: "Calendar", height, paint, click, tick, data, settings, animated: still };
const KIND: usize = CALENDAR;

// Caps: a calendar link is the user's own, but a broken or hostile server must not hang or exhaust the dock.
const MAX_BYTES: usize = 8 << 20;
const MAX_EVENTS: usize = 20000;
const MAX_TEXT: usize = 200;
const MAX_LINE: usize = 16 << 10;
const MAX_EX: usize = 400;
const MAX_OCC: usize = 20000;
const MAX_PER_EVENT: usize = 800;
const MAX_STEPS: usize = 400_000;
/// How often the link is fetched, and how soon to try again after a failure, in seconds.
const EVERY: u32 = 1800;
const RETRY: u32 = 300;

// ---- dates ----

/// Days since 1 January 1970 for a Gregorian date.
pub fn days(y: i32, m: i32, d: i32) -> i64 {
    let (y, m, d) = (y as i64 - if m <= 2 { 1 } else { 0 }, m as i64, d as i64);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
/// The Gregorian date of a day number from `days`.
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
/// Day of the week, 0 for Sunday.
pub fn wday(z: i64) -> usize { (z + 4).rem_euclid(7) as usize }
pub fn mdays(y: i32, m: i32) -> i32 {
    match m { 1 | 3 | 5 | 7 | 8 | 10 | 12 => 31, 4 | 6 | 9 | 11 => 30, 2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29, 2 => 28, _ => 0 }
}
/// The month `k` months after (y, m).
fn add_months(y: i32, m: i32, k: i32) -> (i32, i32) { let i = y * 12 + (m - 1) + k; (i.div_euclid(12), i.rem_euclid(12) + 1) }

/// The Solar Hijri (Persian) date for a Gregorian date, by the 33-year arithmetic rule, which matches the
/// official calendar for every year from 1178 to 1633 (1799 to 2256).
pub fn jalali(y: i32, m: i32, d: i32) -> (i32, i32, i32) {
    const G: [i64; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let (y, m, d) = (y.clamp(1, 9999) as i64, m.clamp(1, 12), d.clamp(1, 31) as i64);
    let y2 = if m > 2 { y + 1 } else { y };
    let mut n = 355666 + 365 * y + (y2 + 3) / 4 - (y2 + 99) / 100 + (y2 + 399) / 400 + d + G[(m - 1) as usize];
    let mut jy = -1595 + 33 * (n / 12053);
    n %= 12053;
    jy += 4 * (n / 1461);
    n %= 1461;
    if n > 365 { jy += (n - 1) / 365; n = (n - 1) % 365; }
    let (jm, jd) = if n < 186 { (1 + n / 31, 1 + n % 31) } else { (7 + (n - 186) / 30, 1 + (n - 186) % 30) };
    (jy as i32, jm as i32, jd as i32)
}

/// The Hijri day of the month and the month's name and year, from `prayer::hijri` ("9 Rajab 1448").
fn hijri_parts(date: (i32, i32, i32), adjust: i32) -> (String, String, String) {
    let s = crate::prayer::hijri(date, adjust);
    let mut p: Vec<&str> = s.split(' ').collect();
    if p.len() < 3 { return (String::new(), s.clone(), String::new()); }
    let y = p.pop().unwrap_or_default().to_string();
    let d = p.remove(0).to_string();
    (d, p.join(" "), y)
}

/// The first day of the week most people in a country use (0 Sunday, 1 Monday, 6 Saturday), from CLDR.
pub fn week_start_for(country: &str) -> usize {
    const SUN: [&str; 55] = ["AG", "AS", "BD", "BR", "BS", "BT", "BW", "BZ", "CA", "CO", "DM", "DO", "ET", "GT", "GU", "HK", "HN", "ID", "IL", "IN", "JM", "JP", "KE", "KH",
        "KR", "LA", "MH", "MM", "MO", "MT", "MX", "MZ", "NI", "NP", "PA", "PE", "PH", "PK", "PR", "PT", "PY", "SA", "SG", "SV", "TH", "TT", "TW", "UM", "US", "VE", "VI",
        "WS", "YE", "ZA", "ZW"];
    const SAT: [&str; 15] = ["AE", "AF", "BH", "DJ", "DZ", "EG", "IQ", "IR", "JO", "KW", "LY", "OM", "QA", "SD", "SY"];
    if SUN.contains(&country) { 0 } else if SAT.contains(&country) { 6 } else { 1 }
}
/// Rows the month grid needs when weeks start on `first`.
pub fn rows(y: i32, m: i32, first: usize) -> i32 {
    let lead = (wday(days(y, m, 1)) + 7 - first) % 7;
    (lead as i32 + mdays(y, m) + 6) / 7
}

// ---- the calendar link ----

/// The address to fetch for what the user pasted: webcal:// becomes https://; anything that is not a web address is refused.
pub fn normalise(s: &str) -> Option<String> {
    let s = s.trim().trim_matches(|c| c == '"' || c == '<' || c == '>' || c == '\'').trim();
    if s.is_empty() || s.len() > 2000 || s.chars().any(|c| c.is_whitespace() || c.is_control()) { return None; }
    let low = s.to_ascii_lowercase();
    let rest = ["webcals://", "webcal://", "https://"].iter().find(|p| low.starts_with(*p)).map(|p| &s[p.len()..]);
    let url = match rest { Some(r) => format!("https://{r}"), None if low.starts_with("http://") => format!("https://{}", &s[7..]), None => return None };
    host(&url).map(|_| url)
}
/// Only the host name of an address, such as "calendar.google.com": the rest of a calendar link is a secret.
pub fn host(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let auth = rest.split(['/', '?', '#']).next()?;
    let h = auth.rsplit('@').next()?;
    let h = h.split(':').next()?.to_ascii_lowercase();
    (!h.is_empty() && h.len() <= 253 && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')).then_some(h)
}

// ---- iCalendar ----

/// A moment as written in the file: a whole day, a local (or TZID) time, or a UTC time. Times are minutes since 1970.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum When { Day(i64), Local(i64), Utc(i64) }
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Freq { #[default] Daily, Weekly, Monthly, Yearly }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rule {
    pub freq: Freq, pub interval: i64, pub count: Option<u32>, pub until: Option<When>,
    /// (which one in the month, 0 for every; weekday, 0 Sunday).
    pub byday: Vec<(i32, usize)>, pub bymonthday: Option<i32>, pub bymonth: Option<i32>, pub wkst: usize,
}
/// One event from the file. `dur` is days for an all-day event, minutes otherwise.
#[derive(Clone, Debug, PartialEq)]
pub struct Src { pub start: When, pub dur: i64, pub title: String, pub rule: Option<Rule>, pub ex: Vec<When> }
/// One occurrence, in local minutes since 1970; `src` points into the events.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Occ { pub start: i64, pub end: i64, pub all_day: bool, pub src: u32 }

fn digits(b: &[u8]) -> Option<i64> { if b.is_empty() || !b.iter().all(u8::is_ascii_digit) { return None; } std::str::from_utf8(b).ok()?.parse().ok() }
/// "20261221", "20261221T100000" or "20261221T100000Z". `date` is true for VALUE=DATE.
pub fn when(v: &str, date: bool) -> Option<When> {
    let b = v.trim().as_bytes();
    let (y, m, d) = (digits(b.get(0..4)?)? as i32, digits(b.get(4..6)?)? as i32, digits(b.get(6..8)?)? as i32);
    if !(1900..=2200).contains(&y) || !(1..=12).contains(&m) || d < 1 || d > mdays(y, m) { return None; }
    let day = days(y, m, d);
    if b.len() == 8 || date { return Some(When::Day(day)); }
    if b.get(8) != Some(&b'T') { return None; }
    let (hh, mm) = (digits(b.get(9..11)?)?, digits(b.get(11..13)?)?);
    if hh > 23 || mm > 59 { return None; }
    let at = day * 1440 + hh * 60 + mm;
    Some(if b.get(15) == Some(&b'Z') || b.get(13) == Some(&b'Z') { When::Utc(at) } else { When::Local(at) })
}
/// Local minutes for a moment; `local` turns UTC minutes into local ones.
fn to_local(w: When, local: &dyn Fn(i64) -> i64) -> i64 { match w { When::Day(d) => d * 1440, When::Local(m) => m, When::Utc(m) => local(m) } }

/// Text with iCalendar escapes decoded (\n, \, \; \\), on one line, capped in length.
pub fn unescape(s: &str) -> String {
    let mut out = String::new();
    let (mut it, mut k) = (s.chars(), 0);
    while let Some(c) = it.next() {
        if k >= MAX_TEXT { break; }
        let c = if c == '\\' { match it.next() { Some('n' | 'N') => ' ', Some(x) => x, None => break } } else { c };
        let c = if c.is_control() { ' ' } else { c };
        if c == ' ' && out.ends_with(' ') { continue; }
        out.push(c);
        k += 1;
    }
    out.trim().to_string()
}
/// "P1D", "PT1H30M", "P2W": minutes.
pub fn duration(s: &str) -> Option<i64> {
    let s = s.trim();
    let (neg, s) = match s.as_bytes().first() { Some(b'-') => (true, &s[1..]), Some(b'+') => (false, &s[1..]), _ => (false, s) };
    let s = s.strip_prefix(['P', 'p'])?;
    let (mut total, mut num, mut any) = (0i64, String::new(), false);
    for c in s.chars() {
        match c.to_ascii_uppercase() {
            '0'..='9' => { if num.len() > 6 { return None; } num.push(c) }
            'T' => {}
            u @ ('W' | 'D' | 'H' | 'M' | 'S') => {
                let k: i64 = num.parse().ok()?;
                num.clear();
                any = true;
                total += k * match u { 'W' => 10080, 'D' => 1440, 'H' => 60, 'M' => 1, _ => 0 };
            }
            _ => return None,
        }
    }
    (any && num.is_empty()).then_some(if neg { -total } else { total })
}
fn weekday(s: &str) -> Option<usize> { ["SU", "MO", "TU", "WE", "TH", "FR", "SA"].iter().position(|d| s.eq_ignore_ascii_case(d)) }
/// An RRULE. None for a rule this reader does not follow (hourly, BYSETPOS and the like): the event then shows once.
pub fn rule(s: &str) -> Option<Rule> {
    let mut r = Rule { interval: 1, wkst: 1, ..Default::default() };
    let mut freq = None;
    for part in s.split(';') {
        let Some((k, v)) = part.split_once('=') else { continue };
        let v = v.trim();
        match k.trim().to_ascii_uppercase().as_str() {
            "FREQ" => freq = Some(match v.to_ascii_uppercase().as_str() { "DAILY" => Freq::Daily, "WEEKLY" => Freq::Weekly, "MONTHLY" => Freq::Monthly, "YEARLY" => Freq::Yearly, _ => return None }),
            "INTERVAL" => r.interval = v.parse::<i64>().ok()?.clamp(1, 1000),
            "COUNT" => r.count = Some(v.parse::<u32>().ok()?.clamp(1, 10000)),
            "UNTIL" => r.until = Some(when(v, false)?),
            "WKST" => r.wkst = weekday(v)?,
            "BYDAY" => for d in v.split(',').take(40) {
                let d = d.trim();
                if d.is_empty() { continue; } // "MO,TU," with a stray comma
                let cut = d.len().checked_sub(2)?;
                let (ord, wd) = (d.get(..cut)?, weekday(d.get(cut..)?)?);
                let ord: i32 = if ord.is_empty() || ord == "+" { 0 } else { ord.parse().ok()? };
                if !(-5..=5).contains(&ord) { return None; }
                r.byday.push((ord, wd));
            },
            "BYMONTHDAY" => { let d: i32 = v.parse().ok()?; if d == 0 || !(-31..=31).contains(&d) { return None; } r.bymonthday = Some(d) }
            "BYMONTH" => { let m: i32 = v.parse().ok()?; if !(1..=12).contains(&m) { return None; } r.bymonth = Some(m) }
            "BYSETPOS" | "BYWEEKNO" | "BYYEARDAY" | "BYHOUR" | "BYMINUTE" | "BYSECOND" => return None,
            _ => {}
        }
    }
    r.freq = freq?;
    Some(r)
}

/// Splits a content line into name, parameters and value. The value starts at the first colon outside quotes.
fn split_line(line: &str) -> Option<(&str, &str, &str)> {
    let mut q = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => q = !q,
            ':' if !q => {
                let (head, value) = (&line[..i], &line[i + 1..]);
                let (name, params) = head.split_once(';').unwrap_or((head, ""));
                return Some((name.trim(), params, value));
            }
            _ => {}
        }
    }
    None
}
fn has_param(params: &str, key: &str, val: &str) -> bool {
    params.split(';').any(|p| p.split_once('=').is_some_and(|(k, v)| k.trim().eq_ignore_ascii_case(key) && v.trim().trim_matches('"').eq_ignore_ascii_case(val)))
}

#[derive(Default)]
struct Draft { start: Option<When>, end: Option<When>, dur: Option<i64>, title: String, rule: Option<Rule>, odd_rule: bool, ex: Vec<When>, uid: String, rid: Option<When>, cancelled: bool }

/// Reads the events of an iCalendar file. `local` turns UTC minutes into local minutes.
/// Times with a TZID, or with no zone, are taken as local time.
pub fn parse(text: &str, local: &dyn Fn(i64) -> i64) -> Vec<Src> {
    let mut out: Vec<Src> = vec![];
    // Moved single occurrences of a repeating event (RECURRENCE-ID): the series skips that date.
    let mut moved: Vec<(String, When)> = vec![];
    let mut uids: Vec<String> = vec![];
    let (mut cur, mut nest): (Option<Draft>, u32) = (None, 0);
    let mut handle = |line: &str, cur: &mut Option<Draft>, nest: &mut u32, out: &mut Vec<Src>| {
        let Some((name, params, value)) = split_line(line) else { return };
        let name = name.to_ascii_uppercase();
        match name.as_str() {
            "BEGIN" => {
                if cur.is_some() { *nest = nest.saturating_add(1); }
                else if value.trim().eq_ignore_ascii_case("VEVENT") { *cur = Some(Draft::default()); *nest = 0; }
                return;
            }
            "END" => {
                if cur.is_some() && *nest > 0 { *nest -= 1; return; }
                if !value.trim().eq_ignore_ascii_case("VEVENT") { return; }
                let Some(d) = cur.take() else { return };
                if out.len() >= MAX_EVENTS { return; }
                // A cancelled occurrence of a series (Google and Outlook write these as RECURRENCE-ID with
                // STATUS:CANCELLED) still has to take that date out of the series, so note it before dropping it.
                if let Some(r) = d.rid { if !d.uid.is_empty() && moved.len() < MAX_EVENTS { moved.push((d.uid.clone(), r)); } }
                if d.cancelled { return; }
                let Some(start) = d.start else { return };
                let dur = match start {
                    When::Day(s) => match (d.end, d.dur) {
                        (Some(When::Day(e)), _) => e - s,
                        (Some(e), _) => to_local(e, local).div_euclid(1440) - s,
                        (None, Some(m)) => (m + 1439).div_euclid(1440),
                        _ => 1,
                    }.clamp(1, 366),
                    _ => match (d.end, d.dur) {
                        (Some(e), _) => to_local(e, local) - to_local(start, local),
                        (None, Some(m)) => m,
                        _ => 0,
                    }.clamp(0, 366 * 1440),
                };
                let rule = if d.odd_rule { None } else { d.rule };
                uids.push(if d.rid.is_none() { d.uid } else { String::new() });
                out.push(Src { start, dur, title: d.title, rule, ex: d.ex });
                return;
            }
            _ => {}
        }
        let Some(d) = cur.as_mut() else { return };
        if *nest > 0 { return; }
        let date = has_param(params, "VALUE", "DATE");
        match name.as_str() {
            "DTSTART" => d.start = when(value, date),
            "DTEND" => d.end = when(value, date),
            "DURATION" => d.dur = duration(value),
            "SUMMARY" => d.title = unescape(value),
            "UID" => d.uid = value.trim().chars().take(MAX_TEXT).collect(),
            "RECURRENCE-ID" => d.rid = when(value, date),
            "STATUS" => d.cancelled = value.trim().eq_ignore_ascii_case("CANCELLED"),
            "RRULE" => match rule(value) { Some(r) => d.rule = Some(r), None => d.odd_rule = true },
            "EXDATE" => for v in value.split(',') {
                if d.ex.len() >= MAX_EX { break; }
                if let Some(w) = when(v, date) { d.ex.push(w); }
            },
            _ => {}
        }
    };
    // Unfold: a line that starts with a space or tab continues the one before it.
    let text = match text.char_indices().nth(MAX_BYTES) { Some((i, _)) => &text[..i], None => text };
    let mut line = String::new();
    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(more) = raw.strip_prefix([' ', '\t']) {
            if line.len() + more.len() <= MAX_LINE { line.push_str(more); }
            continue;
        }
        if !line.is_empty() { handle(&line, &mut cur, &mut nest, &mut out); }
        line.clear();
        let mut k = raw.len().min(MAX_LINE);
        while !raw.is_char_boundary(k) { k -= 1; }
        line.push_str(&raw[..k]);
    }
    if !line.is_empty() { handle(&line, &mut cur, &mut nest, &mut out); }
    if !moved.is_empty() {
        let mut by: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, u) in uids.iter().enumerate() { if !u.is_empty() && out.get(i).is_some_and(|s| s.rule.is_some()) { by.entry(u.as_str()).or_default().push(i); } }
        // Thousands of series sharing one UID must not turn this into millions of steps.
        let mut steps = 0usize;
        'moved: for (u, w) in &moved {
            for &i in by.get(u.as_str()).map(Vec::as_slice).unwrap_or(&[]) {
                steps += 1;
                if steps > MAX_STEPS { break 'moved; }
                if let Some(s) = out.get_mut(i) { if s.ex.len() < MAX_EX * 2 { s.ex.push(*w); } }
            }
        }
    }
    out
}

/// Every occurrence that touches the local days `from..=to`, sorted by start.
pub fn expand(srcs: &[Src], from: i64, to: i64, local: &dyn Fn(i64) -> i64) -> Vec<Occ> {
    let mut out: Vec<Occ> = vec![];
    let mut budget = MAX_STEPS;
    let (lo, hi) = (from * 1440, (to + 1) * 1440);
    let mut cands: Vec<i64> = Vec::with_capacity(32);
    for (i, s) in srcs.iter().enumerate() {
        if out.len() >= MAX_OCC { break; }
        // A spent budget stops repeating events only: single events cost nothing and are still shown.
        if budget == 0 && s.rule.is_some() { continue; }
        let all = matches!(s.start, When::Day(_));
        let (first, tod, utc) = match s.start { When::Day(d) => (d, 0, false), When::Local(m) => (m.div_euclid(1440), m.rem_euclid(1440), false), When::Utc(m) => (m.div_euclid(1440), m.rem_euclid(1440), true) };
        let start_of = |day: i64| { let m = day * 1440 + tod; if utc { local(m) } else { m } };
        let len = if all { s.dur * 1440 } else { s.dur };
        let ex: Vec<i64> = s.ex.iter().map(|&w| to_local(w, local)).collect();
        let skip = |st: i64| ex.iter().any(|&e| if all { e.div_euclid(1440) == st.div_euclid(1440) } else { e == st });
        let mut kept = 0;
        // Keeps an occurrence when it touches the window.
        let emit = |st: i64, out: &mut Vec<Occ>, kept: &mut usize| {
            if st < hi && st + len.max(1) > lo && out.len() < MAX_OCC { out.push(Occ { start: st, end: st + len, all_day: all, src: i as u32 }); *kept += 1; }
        };
        let Some(r) = &s.rule else { let st = start_of(first); if !skip(st) { emit(st, &mut out, &mut kept); } continue };
        let limit = r.until.map(|u| match u { When::Day(d) => (d + 1) * 1440 - 1, w => to_local(w, local) });
        let iv = r.interval.max(1);
        let (fy, fm, fd) = civil(first);
        let wk0 = first - ((wday(first) + 7 - r.wkst) % 7) as i64;
        // Without COUNT, whole periods before the window can be skipped instead of walked through.
        let early = from - len.div_euclid(1440) - 2;
        let (ey, em, _) = civil(early);
        // With COUNT they can be skipped too when every period holds exactly one occurrence (daily or weekly
        // with no BYDAY and no filters), because then the number skipped is the number of periods.
        let one_each = matches!(r.freq, Freq::Daily | Freq::Weekly) && r.byday.is_empty() && r.bymonth.is_none() && r.bymonthday.is_none();
        let k0 = if r.count.is_some() && !one_each { 0 } else {
            match r.freq {
                Freq::Daily => (early - first) / iv,
                Freq::Weekly => (early - wk0) / 7 / iv,
                Freq::Monthly => ((ey * 12 + em) as i64 - (fy * 12 + fm) as i64) / iv,
                Freq::Yearly => (ey - fy) as i64 / iv,
            }.saturating_sub(1).max(0)
        };
        let mut n = if r.count.is_some() { u32::try_from(k0).unwrap_or(u32::MAX) } else { 0 };
        // BYMONTH and BYMONTHDAY narrow what the frequency gives (a daily rule only in March, Friday the 13th).
        let fits = |z: i64| {
            let (y, m, d) = civil(z);
            r.bymonth.is_none_or(|bm| bm == m) && r.bymonthday.is_none_or(|bd| bd == d || (bd < 0 && mdays(y, m) + bd + 1 == d))
        };
        'periods: for k in k0..k0 + 20000 {
            if budget == 0 || kept >= MAX_PER_EVENT || out.len() >= MAX_OCC { break; }
            budget -= 1;
            cands.clear();
            let p = k.saturating_mul(iv);
            let month = |y: i64, m: i32, cands: &mut Vec<i64>| {
                if !(1900..=2300).contains(&y) { return; }
                let (y, md) = (y as i32, mdays(y as i32, m));
                let one = days(y, m, 1);
                if !r.byday.is_empty() && r.freq != Freq::Weekly {
                    for &(ord, wd) in &r.byday {
                        let firstwd = one + ((wd + 7 - wday(one)) % 7) as i64;
                        if ord == 0 { let mut z = firstwd; while z < one + md as i64 { cands.push(z); z += 7; } }
                        else if ord > 0 { let z = firstwd + 7 * (ord as i64 - 1); if z < one + md as i64 { cands.push(z); } }
                        else { let last = one + md as i64 - 1; let z = last - ((wday(last) + 7 - wd) % 7) as i64 + 7 * (ord as i64 + 1); if z >= one { cands.push(z); } }
                    }
                } else {
                    let dom = match r.bymonthday { Some(x) if x > 0 => x, Some(x) => md + x + 1, None => fd };
                    if dom >= 1 && dom <= md { cands.push(one + dom as i64 - 1); }
                }
            };
            let pstart = match r.freq {
                Freq::Daily => {
                    let z = first + p;
                    if r.byday.is_empty() || r.byday.iter().any(|b| b.1 == wday(z)) { cands.push(z); }
                    z
                }
                Freq::Weekly => {
                    let w = wk0 + 7 * p;
                    if r.byday.is_empty() { cands.push(w + ((wday(first) + 7 - r.wkst) % 7) as i64); }
                    for &(_, wd) in &r.byday { cands.push(w + ((wd + 7 - r.wkst) % 7) as i64); }
                    w
                }
                Freq::Monthly => {
                    let idx = (fy as i64) * 12 + (fm as i64 - 1) + p;
                    let (y, m) = (idx.div_euclid(12), (idx.rem_euclid(12) + 1) as i32);
                    if y > 2300 { break; }
                    month(y, m, &mut cands);
                    days(y as i32, m, 1)
                }
                Freq::Yearly => {
                    let y = fy as i64 + p;
                    if y > 2300 { break; }
                    month(y, r.bymonth.unwrap_or(fm), &mut cands);
                    days(y as i32, 1, 1)
                }
            };
            if pstart > to + 1 { break; }
            cands.sort_unstable();
            cands.dedup();
            for &z in cands.iter() {
                if z < first || !fits(z) { continue; }
                // The local time is within a day of the written one, so the exact conversion (a system call for
                // UTC times) is only needed near the window or the end of the rule.
                let rough = z * 1440 + tod;
                if limit.is_some_and(|l| rough - 1440 > l) { break 'periods; }
                n = n.saturating_add(1);
                if r.count.is_some_and(|c| n > c) { break 'periods; }
                if rough - 1440 >= hi { break 'periods; }
                if rough + len.max(1) + 1440 <= lo { continue; }
                let st = start_of(z);
                if limit.is_some_and(|l| st > l) { break 'periods; }
                if st >= hi { break 'periods; }
                if !skip(st) { emit(st, &mut out, &mut kept); }
            }
        }
    }
    out.sort_by_key(|o| (o.start, o.end));
    out
}

/// Local minutes for UTC minutes, with the summer-time rule of that date.
#[cfg(target_os = "macos")]
fn local_of(utc: i64) -> i64 { utc + crate::os::utc_offset(utc * 60) / 60 }
#[cfg(windows)]
fn local_of(utc: i64) -> i64 {
    use windows::Win32::Foundation::SYSTEMTIME;
    use windows::Win32::System::Time::SystemTimeToTzSpecificLocalTime;
    let (y, m, d) = civil(utc.div_euclid(1440));
    if !(1601..=30000).contains(&y) { return utc; }
    let mm = utc.rem_euclid(1440);
    let u = SYSTEMTIME { wYear: y as u16, wMonth: m as u16, wDay: d as u16, wHour: (mm / 60) as u16, wMinute: (mm % 60) as u16, ..Default::default() };
    let mut l = SYSTEMTIME::default();
    if unsafe { SystemTimeToTzSpecificLocalTime(None, &u, &mut l) }.is_err() { return utc; }
    days(l.wYear as i32, l.wMonth as i32, l.wDay as i32) * 1440 + l.wHour as i64 * 60 + l.wMinute as i64
}

// ---- the widget ----

fn today(a: &App) -> i64 { days(a.date.0, a.date.1, a.date.2) }
fn now_min(a: &App) -> i64 { today(a) * 1440 + a.now as i64 }
fn hijri_on(a: &App) -> bool { a.kv("calendar.hijri") != Some("0") }
fn linked(a: &App) -> bool { a.demo || a.kv("calendar.url").is_some() }
/// The first day of the week: the user's choice, otherwise the region's. Screenshots use Monday, as in the designs.
fn first_day(a: &App) -> usize {
    match a.kv("calendar.week") { Some("sun") => 0, Some("sat") => 6, Some("mon") => 1, _ if a.demo => 1, _ => a.ws.calendar.region.unwrap_or(1) }
}
/// The month on show: today's, or another on the large card.
fn shown(a: &App, size: Size) -> (i32, i32) { add_months(a.date.0, a.date.1, if size == Size::L { a.ws.calendar.offset } else { 0 }) }
/// The occurrences still to come (or under way), soonest first.
fn upcoming(st: &State, now: i64) -> impl Iterator<Item = &Occ> { st.occ.iter().filter(move |o| o.end > now || o.start >= now) }

/// Works out the occurrences again when the events, the day or the month on show have changed.
fn refresh(a: &mut App) {
    if a.demo && a.ws.calendar.srcs.is_empty() {
        // Sample events for screenshots: nothing is read or fetched.
        let t0 = today(a);
        a.ws.calendar.srcs = vec![
            Src { start: When::Local((t0 + 2) * 1440 + 600), dur: 60, title: t("Dentist").to_string(), rule: None, ex: vec![] },
            Src { start: When::Local((t0 + 5) * 1440 + 900), dur: 60, title: t("Team review").to_string(), rule: None, ex: vec![] },
        ];
        a.ws.calendar.gen = a.ws.calendar.gen.wrapping_add(1);
    }
    if a.ws.calendar.region.is_none() && !a.demo { a.ws.calendar.region = Some(week_start_for(&crate::sys::country())); }
    let t0 = today(a);
    let st = &mut a.ws.calendar;
    let key = (t0, st.gen);
    if st.key == key { return; }
    st.key = key;
    // A month ahead is enough to fill the list on a busy calendar and keeps the caps for those events; a quiet
    // one looks a year ahead.
    st.occ = expand(&st.srcs, t0, t0 + 31, &local_of);
    if st.occ.iter().filter(|o| o.start >= (t0 + 1) * 1440).count() < 6 { st.occ = expand(&st.srcs, t0, t0 + 366, &local_of); }
}

/// The days of month (y, m) with an occurrence on them.
fn busy_days(a: &mut App, y: i32, m: i32) -> [bool; 31] {
    let st = &mut a.ws.calendar;
    let key = (y, m, st.gen);
    if st.gkey != key {
        st.gkey = key;
        let (one, md) = (days(y, m, 1), mdays(y, m) as i64);
        let mut busy = [false; 31];
        for o in expand(&st.srcs, one, one + md - 1, &local_of) {
            let (s, e) = (o.start.div_euclid(1440), (o.end - 1).max(o.start).div_euclid(1440));
            if e < one || s >= one + md { continue; }
            for z in s.max(one)..=e.min(one + md - 1) { if let Some(b) = busy.get_mut((z - one) as usize) { *b = true; } }
        }
        st.busy_days = busy;
    }
    st.busy_days
}

/// Heights: the grid has 4 to 6 rows, taller when Hijri days are shown, then one line per event.
fn height(a: &App, size: Size, _w: f32) -> f32 {
    if size == Size::S { return 62.0; }
    let (y, m) = shown(a, size);
    let rh = if hijri_on(a) { 31.0 } else { 22.0 };
    let k = if linked(a) { upcoming(&a.ws.calendar, now_min(a)).take(6).count() } else { 0 };
    let lines = if size == Size::L { k.clamp(1, 6) } else { k.clamp(1, 2) };
    46.0 + rows(y, m, first_day(a)) as f32 * rh + 13.0 + lines as f32 * 18.0 + 9.0
}

// Names are listed as `const D` and `const M` so tools/strings.py collects them for the translators.
/// Two-letter weekday for the grid's heading, 0 for Sunday.
fn wd2(i: usize) -> &'static str { const D: [&str; 7] = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"]; t(D[i % 7]) }
fn wd3(i: usize) -> &'static str { const D: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]; t(D[i % 7]) }
fn month_name(m: i32) -> &'static str { const M: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]; t(M[(m.clamp(1, 12) - 1) as usize]) }
fn month_short(m: i32) -> &'static str { const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]; t(M[(m.clamp(1, 12) - 1) as usize]) }
/// "Today", "Tomorrow" or "Mon 21 Dec".
fn day_label(z: i64, t0: i64) -> String {
    if z == t0 { return t("Today").to_string(); }
    if z == t0 + 1 { return t("Tomorrow").to_string(); }
    let (_, m, d) = civil(z);
    tf("{0} {1} {2}", &[wd3(wday(z)), &n(&d.to_string()), month_short(m)])
}
fn time_label(a: &App, o: &Occ) -> String { if o.all_day { t("All day").to_string() } else { a.hm_full(o.start.rem_euclid(1440) as f64) } }
fn title_of(st: &State, o: &Occ) -> String {
    match st.srcs.get(o.src as usize).map(|s| s.title.as_str()) { Some("") | None => t("No title").to_string(), Some(s) => s.to_string() }
}

fn paint(a: &mut App, r: R, size: Size) {
    refresh(a);
    a.card(r);
    let th = a.th;
    let (t0, now) = (today(a), now_min(a));
    let hj = hijri_on(a);
    let link = linked(a);
    // An all-day event that began earlier (a trip) and is still on is shown as today's, not by its first day.
    let day_of = |o: &Occ| { let z = o.start.div_euclid(1440); if o.all_day { z.max(t0) } else { z } };
    let next: Vec<(i64, String, String)> = upcoming(&a.ws.calendar, now).take(6).map(|o| (day_of(o), time_label(a, o), title_of(&a.ws.calendar, o))).collect();
    let (busy, err, has_data) = (a.ws.calendar.busy, a.ws.calendar.err, a.ws.calendar.loaded.is_some() || a.demo);
    if size == Size::S {
        let x = r.x + 10.0;
        let ev = next.first().filter(|_| link);
        let z = ev.map_or(t0, |e| e.0);
        let (_, _, d) = civil(z);
        a.g.fill(x, r.y + 12.0, 36.0, 38.0, if th.flat { 0.0 } else { 6.0 }, th.field);
        a.g.text(&wd3(wday(z)).to_uppercase(), x, r.y + 13.0, 36.0, 14.0, 9.5, 600, th.ink2, Al::C);
        a.g.text(&n(&d.to_string()), x, r.y + 25.0, 36.0, 22.0, 16.0, 600, th.ink, Al::C);
        let (tx, tw) = (x + 46.0, r.w - 56.0 - 2.0);
        let (y, m, _) = civil(t0);
        let (l1, l2, warn) = match ev {
            Some(e) => (e.2.clone(), if e.0 == t0 || e.0 == t0 + 1 { format!("{} \u{B7} {}", day_label(e.0, t0), e.1) } else { e.1.clone() }, false),
            None if !link => (month_name(m).to_string(), if hj { a.hijri_text() } else { n(&y.to_string()) }, false),
            None if !has_data && busy => (t("Loading\u{2026}").to_string(), String::new(), false),
            None if !has_data && err.is_some() => (err.map_or("", err_short).to_string(), t("Calendar").to_string(), true),
            None => (t("No events").to_string(), if hj { a.hijri_text() } else { tf("{0} {1}", &[month_name(m), &n(&y.to_string())]) }, false),
        };
        a.g.text(&l1, tx, r.y + 12.0, tw, 19.0, BODY, 600, if warn { th.amber } else { th.ink }, Al::L);
        a.g.text(&l2, tx, r.y + 31.0, tw, 17.0, META, 400, th.ink2, Al::L);
        return;
    }
    let (ix, iw) = (r.x + 12.0, r.w - 24.0);
    let (vy, vm) = shown(a, size);
    let first = first_day(a);
    // Title, then the month and its Hijri month on the trailing side; the large card adds arrows for other months.
    let title = t("Calendar");
    let tw = a.g.width(title, BODY, 600);
    let arrows = if size == Size::L { 50.0 } else { 0.0 };
    let greg = tf("{0} {1}", &[month_name(vm), &n(&vy.to_string())]);
    let head = if hj {
        let mid = if (vy, vm) == (a.date.0, a.date.1) { a.date } else { (vy, vm, 15) };
        let (_, hm, hy) = hijri_parts(mid, a.cfg.hijri);
        tf("{0} \u{B7} {1}", &[&greg, &tf("{0} {1}", &[t(&hm), &n(&hy)])])
    } else { greg };
    let away = size == Size::L && a.ws.calendar.offset != 0;
    let hot = size == Size::L && a.wz(KIND, 3, ix, r.y + 4.0, iw - arrows, 22.0);
    a.g.text(title, ix, r.y + 8.0, tw + 4.0, 16.0, BODY, 600, th.ink, Al::L);
    a.g.text(&head, ix + tw + 10.0, r.y + 8.0, iw - tw - 10.0 - arrows, 16.0, META, if away { 600 } else { 400 }, if hot && away { th.ink } else if away { th.link } else { th.ink2 }, Al::R);
    if size == Size::L {
        // In a right-to-left dock the earlier month is on the right, so the arrows point the other way.
        let rtl = a.g.is_rtl();
        for (i, (code, glyph)) in [(1u32, if rtl { '\u{E76C}' } else { '\u{E76B}' }), (2, if rtl { '\u{E76B}' } else { '\u{E76C}' })].into_iter().enumerate() {
            let bx = ix + iw - 46.0 + i as f32 * 24.0;
            let on = a.wz(KIND, code, bx, r.y + 5.0, 22.0, 20.0);
            if on { a.g.fill(bx, r.y + 5.0, 22.0, 20.0, 5.0, th.hover); }
            a.g.icon(glyph, bx, r.y + 5.0, 22.0, 20.0, 9.0, if on { th.ink } else { th.ink2 });
        }
    }
    let cw = iw / 7.0;
    for c in 0..7 { a.g.text(wd2(first + c), ix + c as f32 * cw, r.y + 28.0, cw, 16.0, 11.0, 400, th.dim, Al::C); }
    // Days with something on them, for the amber underline.
    let one = days(vy, vm, 1);
    let md = mdays(vy, vm) as i64;
    let busy_day = busy_days(a, vy, vm);
    let rh = if hj { 31.0 } else { 22.0 };
    let (y0, lead) = (r.y + 46.0, (wday(one) + 7 - first) % 7);
    for d in 1..=md as usize {
        let cell = lead + d - 1;
        let (x, y) = (ix + (cell % 7) as f32 * cw, y0 + (cell / 7) as f32 * rh);
        let is_today = one + d as i64 - 1 == t0;
        if is_today { a.g.fill(x + 1.0, y, cw - 2.0, rh - 2.0, if th.flat { 0.0 } else { 6.0 }, th.accent); }
        let (ink, sub) = if is_today { (th.on_accent, th.on_accent) } else { (th.ink, th.dim) };
        if hj {
            a.g.text(&n(&d.to_string()), x, y + 1.0, cw, 16.0, BODY, if is_today { 600 } else { 400 }, ink, Al::C);
            let (hd, _, _) = hijri_parts((vy, vm, d as i32), a.cfg.hijri);
            a.g.text(&n(&hd), x, y + 16.0, cw, 11.0, 9.5, 400, sub, Al::C);
        } else {
            a.g.text(&n(&d.to_string()), x, y + 1.0, cw, rh - 4.0, BODY, if is_today { 600 } else { 400 }, ink, Al::C);
        }
        if busy_day[d - 1] && link { a.g.fill(x + 5.0, y + rh - 4.0, cw - 10.0, 2.0, 1.0, th.amber); }
    }
    // The events to come.
    let gy = y0 + rows(vy, vm, first) as f32 * rh + 6.0;
    a.g.fill(ix, gy, iw, 1.0, 0.0, th.track);
    let ey = gy + 7.0;
    let lines = if size == Size::L { 6 } else { 2 };
    let msg = if !link { Some((t("Add your calendar link in settings"), false)) }
        else if next.is_empty() && !has_data && busy { Some((t("Loading\u{2026}"), false)) }
        else if next.is_empty() && !has_data && err.is_some() { Some((err.map_or("", err_text), true)) }
        else if next.is_empty() { Some((t("No upcoming events"), false)) } else { None };
    if let Some((s, warn)) = msg {
        a.g.text(s, ix, ey, iw, 18.0, BODY, 400, if warn { th.amber } else { th.ink2 }, Al::L);
        return;
    }
    let shown_ev: Vec<(String, String, String)> = next.iter().take(lines).map(|e| (day_label(e.0, t0), e.1.clone(), e.2.clone())).collect();
    let dw = shown_ev.iter().map(|e| a.g.width(&e.0, BODY, 600)).fold(0.0, f32::max).clamp(56.0, 116.0) + 12.0;
    let tmw = shown_ev.iter().map(|e| a.g.width(&e.1, BODY, 400)).fold(0.0, f32::max).clamp(36.0, 96.0) + 12.0;
    for (i, (d, tm, ti)) in shown_ev.iter().enumerate() {
        let y = ey + i as f32 * 18.0;
        a.g.text(d, ix, y, dw, 18.0, BODY, 600, th.ink, Al::L);
        a.g.text(tm, ix + dw, y, tmw, 18.0, BODY, 400, th.ink2, Al::L);
        a.g.text(ti, ix + dw + tmw, y, iw - dw - tmw, 18.0, BODY, 400, th.ink, Al::R);
    }
}

fn click(a: &mut App, code: u32) {
    match code {
        1 => { a.ws.calendar.offset = (a.ws.calendar.offset - 1).max(-120); }
        2 => { a.ws.calendar.offset = (a.ws.calendar.offset + 1).min(120); }
        3 => { a.ws.calendar.offset = 0; }
        100 => {
            let Some(s) = a.prompt(t("Calendar link"), "", false) else { return };
            if s.trim().is_empty() { a.del_kv("calendar.url"); a.ws.calendar.err = None; return; }
            match normalise(&s) {
                Some(u) => { a.set_kv("calendar.url", &u); a.ws.calendar.err = None; a.ws.calendar.wait = 0; }
                None => a.ws.calendar.err = Some(Fail::BadLink),
            }
            tick(a);
        }
        101 => {
            let cur = first_day(a);
            let pick = a.popup(&[(t("Monday").to_string(), cur == 1), (t("Sunday").to_string(), cur == 0), (t("Saturday").to_string(), cur == 6)]);
            if let Some(v) = [None, Some("mon"), Some("sun"), Some("sat")].get(pick).copied().flatten() { a.set_kv("calendar.week", v); }
        }
        102 => { let on = hijri_on(a); a.set_kv("calendar.hijri", if on { "0" } else { "1" }); }
        _ => {}
    }
    refresh(a);
}

/// Fetches the link when it is new or changed, then every half hour.
fn tick(a: &mut App) {
    if a.demo { refresh(a); return; }
    let url = a.kv("calendar.url").map(str::to_string);
    let st = &mut a.ws.calendar;
    let Some(url) = url else {
        // A new tag too, so a reply still on its way for the removed link is ignored.
        if st.sent.is_some() || !st.srcs.is_empty() { st.sent = None; st.srcs.clear(); st.gen = st.gen.wrapping_add(1); st.loaded = None; st.busy = false; st.tag = st.tag.wrapping_add(1); }
        refresh(a);
        return;
    };
    if st.sent.as_deref() != Some(url.as_str()) {
        // A different link: forget the old calendar at once and fetch the new one now.
        st.sent = Some(url.clone()); st.srcs.clear(); st.gen = st.gen.wrapping_add(1); st.loaded = None; st.err = None; st.wait = 0;
    }
    if st.wait == 0 {
        st.tag = st.tag.wrapping_add(1);
        st.busy = true;
        st.wait = EVERY;
        let tag = st.tag;
        a.fetch(KIND, tag, &url);
    } else { st.wait -= 1; }
    refresh(a);
}

/// True when the text starts like an iCalendar file (allowing a byte-order mark and blank lines).
pub fn is_calendar(text: &str) -> bool {
    let head: String = text.trim_start_matches(['\u{FEFF}', ' ', '\r', '\n', '\t']).chars().take(15).collect();
    head.eq_ignore_ascii_case("BEGIN:VCALENDAR")
}
fn data(a: &mut App, tag: u32, r: Result<Vec<u8>, String>) {
    if tag != a.ws.calendar.tag { return; }
    let now = now_min(a);
    let st = &mut a.ws.calendar;
    st.busy = false;
    match r {
        Ok(b) => {
            let text = String::from_utf8_lossy(b.get(..MAX_BYTES).unwrap_or(&b));
            // A login page or an error page is not a calendar: keep what was there.
            if !is_calendar(&text) {
                st.err = Some(Fail::NotCalendar);
                st.wait = st.wait.min(RETRY);
            } else {
                st.srcs = parse(&text, &local_of);
                st.gen = st.gen.wrapping_add(1);
                st.loaded = Some(now);
                st.err = None;
            }
        }
        Err(_) => { st.err = Some(Fail::Offline); st.wait = st.wait.min(RETRY); }
    }
    refresh(a);
}

fn settings(a: &mut App, y: f32) -> f32 {
    use crate::ui::{IW, IX};
    let url = a.kv("calendar.url").map(str::to_string);
    let st = &a.ws.calendar;
    // When the link last answered: a time today, otherwise the day and time.
    let when = |at: i64| { let (z, tm) = (at.div_euclid(1440), a.hm_full(at.rem_euclid(1440) as f64)); if z == today(a) { tm } else { tf("{0} {1}", &[&day_label(z, today(a)), &tm]) } };
    let (line, warn) = match (st.err, st.loaded, st.busy) {
        (Some(e), Some(at), _) => (tf("{0}. Last updated {1}.", &[err_text(e), &when(at)]), true),
        (Some(e), None, _) => (err_text(e).to_string(), true),
        (None, _, true) => (t("Updating\u{2026}").to_string(), false),
        (None, Some(at), _) => (tf("Updated {0}", &[&when(at)]), false),
        _ => (String::new(), false),
    };
    let status = !line.is_empty();
    let h = 30.0 + 31.0 * 3.0 + if status { 20.0 } else { 0.0 } + 40.0;
    a.s_card(y, h);
    a.s_title(t("Calendar"), y);
    let shown = url.as_deref().and_then(host).unwrap_or_else(|| t("Not set").to_string());
    a.s_pick(t("Calendar link"), &shown, y + 29.0, Act::W(KIND, 100));
    let day = match first_day(a) { 0 => t("Sunday"), 6 => t("Saturday"), _ => t("Monday") };
    a.s_pick(t("Week starts on"), day, y + 60.0, Act::W(KIND, 101));
    let hj = hijri_on(a);
    a.s_toggle(t("Show Hijri dates"), hj, y + 91.0, Act::W(KIND, 102));
    let (amber, ink2, dim) = (a.th.amber, a.th.ink2, a.th.dim);
    if status { a.g.text(&line, IX, y + 122.0, IW, 18.0, META, 400, if warn { amber } else { ink2 }, Al::L); }
    a.g.para(t("Paste the private .ics address from Outlook.com, Google Calendar or iCloud."), IX, y + h - 39.0, IW, 34.0, META, 400, dim);
    h + GAP
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A fixed five-hour offset stands in for the PC's time zone.
    fn pk(m: i64) -> i64 { m + 300 }
    fn at(y: i32, m: i32, d: i32, hh: i64, mm: i64) -> i64 { days(y, m, d) * 1440 + hh * 60 + mm }
    fn cal(body: &str) -> String { format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{body}END:VCALENDAR\r\n") }
    fn starts(srcs: &[Src], from: (i32, i32, i32), to: (i32, i32, i32)) -> Vec<i64> {
        expand(srcs, days(from.0, from.1, from.2), days(to.0, to.1, to.2), &pk).iter().map(|o| o.start).collect()
    }

    #[test]
    fn day_numbers_round_trip() {
        assert_eq!(days(1970, 1, 1), 0);
        assert_eq!(days(2026, 12, 19) - days(2026, 12, 1), 18);
        assert_eq!(wday(days(2026, 12, 19)), 6); // a Saturday
        assert_eq!(wday(days(2026, 12, 1)), 2); // a Tuesday
        for z in [-800_000, -1, 0, 59, 10957, 20806, 120_000] { let (y, m, d) = civil(z); assert_eq!(days(y, m, d), z); }
        assert_eq!(mdays(2028, 2), 29);
        assert_eq!(mdays(2100, 2), 28);
        assert_eq!(mdays(2000, 2), 29);
        assert_eq!(mdays(2026, 13), 0);
        assert_eq!(add_months(2026, 12, 1), (2027, 1));
        assert_eq!(add_months(2026, 1, -1), (2025, 12));
        assert_eq!(add_months(2026, 6, -18), (2024, 12));
    }
    #[test]
    fn month_grid_rows() {
        assert_eq!(rows(2026, 12, 1), 5); // starts on a Tuesday: one empty cell
        assert_eq!(rows(2026, 8, 1), 6); // 1 August 2026 is a Saturday
        assert_eq!(rows(2026, 2, 0), 4); // 1 February 2026 is a Sunday
        assert_eq!(rows(2026, 2, 1), 5);
    }
    #[test]
    fn solar_hijri() {
        assert_eq!(jalali(2026, 3, 21), (1405, 1, 1));
        assert_eq!(jalali(2026, 12, 19), (1405, 9, 28));
        assert_eq!(jalali(2026, 3, 20), (1404, 12, 29));
        assert_eq!(jalali(2025, 3, 21), (1404, 1, 1));
        assert_eq!(jalali(2000, 1, 1), (1378, 10, 11));
        assert_eq!(jalali(2024, 3, 20), (1403, 1, 1)); // after a leap year, Nowruz falls on the 20th
        assert_eq!(jalali(2025, 3, 20), (1403, 12, 30)); // 1403 is a leap year
        let _ = jalali(0, 0, 0);
        let _ = jalali(i32::MAX, 99, -5);
    }
    #[test]
    fn hijri_parts_split() {
        let (d, m, y) = hijri_parts((2026, 12, 19), 0);
        assert_eq!((d.as_str(), m.as_str(), y.as_str()), ("9", "Rajab", "1448"));
        let (d, m, _) = hijri_parts((2026, 12, 1), 0);
        assert_eq!((d.as_str(), m.as_str()), ("20", "Jumada II"));
    }
    #[test]
    fn week_start_by_region() {
        assert_eq!(week_start_for("US"), 0);
        assert_eq!(week_start_for("PK"), 0);
        assert_eq!(week_start_for("GB"), 1);
        assert_eq!(week_start_for("DE"), 1);
        assert_eq!(week_start_for("EG"), 6);
        assert_eq!(week_start_for(""), 1);
    }
    #[test]
    fn links() {
        assert_eq!(normalise("webcal://p01-caldav.icloud.com/published/2/abc").as_deref(), Some("https://p01-caldav.icloud.com/published/2/abc"));
        assert_eq!(normalise("  WEBCAL://example.com/a.ics ").as_deref(), Some("https://example.com/a.ics"));
        assert_eq!(normalise("https://calendar.google.com/calendar/ical/x%40group/private-1/basic.ics").as_deref(), Some("https://calendar.google.com/calendar/ical/x%40group/private-1/basic.ics"));
        assert_eq!(normalise("\"https://outlook.live.com/owa/calendar/1/2/calendar.ics\"").as_deref(), Some("https://outlook.live.com/owa/calendar/1/2/calendar.ics"));
        assert!(normalise("http://example.com/c.ics").is_some());
        for bad in ["", "ftp://x.com/a", "file:///c:/a.ics", "calendar.google.com", "https://", "https://exa mple.com/", "javascript:alert(1)", "https://bad_host/x"] { assert_eq!(normalise(bad), None, "{bad}"); }
        assert_eq!(host("https://calendar.google.com/calendar/ical/secret/basic.ics").as_deref(), Some("calendar.google.com"));
        assert_eq!(host("https://user:pw@Example.COM:8443/x?y#z").as_deref(), Some("example.com"));
        assert_eq!(host("nothing"), None);
    }
    #[test]
    fn reads_times_and_text() {
        assert_eq!(when("20261221", false), Some(When::Day(days(2026, 12, 21))));
        assert_eq!(when("20261221T100000", true), Some(When::Day(days(2026, 12, 21))));
        assert_eq!(when("20261221T100000", false), Some(When::Local(at(2026, 12, 21, 10, 0))));
        assert_eq!(when("20261221T100000Z", false), Some(When::Utc(at(2026, 12, 21, 10, 0))));
        for bad in ["", "2026", "20261321", "20260230", "20261221X100000", "20261221T250000", "20261221T10", "２０２６１２２１", "18001221", "abcdefgh"] { assert_eq!(when(bad, false), None, "{bad}"); }
        assert_eq!(unescape("Lunch\\, then \\;review\\nwith \\\\ Ali"), "Lunch, then ;review with \\ Ali");
        assert_eq!(unescape("trailing\\"), "trailing");
        assert_eq!(unescape(&"x".repeat(5000)).len(), MAX_TEXT);
        assert_eq!(duration("PT1H30M"), Some(90));
        assert_eq!(duration("P1D"), Some(1440));
        assert_eq!(duration("P1W"), Some(10080));
        assert_eq!(duration("-PT15M"), Some(-15));
        assert_eq!(duration("P1DT2H"), Some(1560));
        for bad in ["", "P", "1H", "PT", "PT1", "PTXM", "P99999999999D"] { assert_eq!(duration(bad), None, "{bad}"); }
    }
    #[test]
    fn knows_a_calendar_from_a_web_page() {
        assert!(is_calendar("BEGIN:VCALENDAR\r\nEND:VCALENDAR"));
        assert!(is_calendar("\u{FEFF}\r\n begin:vcalendar\n"));
        assert!(!is_calendar("<!DOCTYPE html><html>BEGIN:VCALENDAR"));
        assert!(!is_calendar(""));
        assert!(!is_calendar("BEGIN:VCAL"));
    }
    #[test]
    fn single_events() {
        let text = cal("BEGIN:VEVENT\r\nUID:1\r\nDTSTART:20261221T050000Z\r\nDTEND:20261221T060000Z\r\nSUMMARY:Dentist\\, Dr Ali\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261225\r\nDTEND;VALUE=DATE:20261227\r\nSUMMARY:Holiday\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nDTSTART;TZID=Europe/London:20261222T150000\r\nDURATION:PT45M\r\nSUMMARY:Team re\r\n view\r\nEND:VEVENT\r\n");
        let s = parse(&text, &pk);
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].title, "Dentist, Dr Ali");
        assert_eq!(s[0].dur, 60);
        assert_eq!(s[1].start, When::Day(days(2026, 12, 25)));
        assert_eq!(s[1].dur, 2);
        assert_eq!(s[2].title, "Team review"); // folded line joined
        assert_eq!(s[2].start, When::Local(at(2026, 12, 22, 15, 0)));
        assert_eq!(s[2].dur, 45);
        let o = expand(&s, days(2026, 12, 1), days(2026, 12, 31), &pk);
        assert_eq!(o.len(), 3);
        assert_eq!(o[0].start, at(2026, 12, 21, 10, 0)); // 05:00 UTC is 10:00 at UTC+5
        assert_eq!(o[1].start, at(2026, 12, 22, 15, 0)); // TZID is taken as local
        assert!(o[2].all_day && o[2].end - o[2].start == 2 * 1440);
    }
    #[test]
    fn lf_only_and_tab_folding() {
        let s = parse("BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20261221T100000\nSUMMARY:One\n\ttwo\nEND:VEVENT\nEND:VCALENDAR", &pk);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].title, "Onetwo");
    }
    #[test]
    fn alarms_and_time_zones_are_not_events() {
        let text = cal("BEGIN:VTIMEZONE\r\nTZID:X\r\nBEGIN:STANDARD\r\nDTSTART:19701025T030000\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\n\
            BEGIN:VEVENT\r\nDTSTART:20261221T100000\r\nSUMMARY:Real\r\nBEGIN:VALARM\r\nSUMMARY:Alarm text\r\nDTSTART:20000101T000000\r\nEND:VALARM\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nDTSTART:20261222T100000\r\nSTATUS:CANCELLED\r\nSUMMARY:Off\r\nEND:VEVENT\r\n");
        let s = parse(&text, &pk);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].title, "Real");
        assert_eq!(s[0].start, When::Local(at(2026, 12, 21, 10, 0)));
    }
    #[test]
    fn daily_count_and_exdate() {
        let s = parse(&cal("BEGIN:VEVENT\r\nDTSTART:20261201T090000\r\nRRULE:FREQ=DAILY;COUNT=5\r\nEXDATE:20261203T090000,20261204T090000\r\nEND:VEVENT\r\n"), &pk);
        assert_eq!(starts(&s, (2026, 11, 1), (2026, 12, 31)), vec![at(2026, 12, 1, 9, 0), at(2026, 12, 2, 9, 0), at(2026, 12, 5, 9, 0)]);
        // Every other day until the 9th, written as a UTC time.
        let s = parse(&cal("BEGIN:VEVENT\r\nDTSTART:20261201T090000\r\nRRULE:FREQ=DAILY;INTERVAL=2;UNTIL=20261209T040000Z\r\nEND:VEVENT\r\n"), &pk);
        assert_eq!(starts(&s, (2026, 12, 1), (2026, 12, 31)).len(), 5); // 1, 3, 5, 7, 9 (9th 09:00 is 04:00 UTC)
    }
    #[test]
    fn weekly_by_day() {
        // Every weekday from Monday 7 December, ten times.
        let s = parse(&cal("BEGIN:VEVENT\r\nDTSTART:20261207T083000\r\nRRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR;COUNT=10\r\nEND:VEVENT\r\n"), &pk);
        let o = starts(&s, (2026, 12, 1), (2027, 1, 31));
        assert_eq!(o.len(), 10);
        assert_eq!(o[9], at(2026, 12, 18, 8, 30));
        assert!(o.iter().all(|m| (1..=5).contains(&wday(m.div_euclid(1440)))));
        // Every second Saturday, with no end: only the window is worked out, even years later.
        let s = parse(&cal("BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20200104\r\nRRULE:FREQ=WEEKLY;INTERVAL=2\r\nEND:VEVENT\r\n"), &pk);
        let o = starts(&s, (2026, 12, 1), (2026, 12, 31));
        assert!(!o.is_empty() && o.len() <= 3);
        assert!(o.iter().all(|m| wday(m / 1440) == 6 && (m / 1440 - days(2020, 1, 4)) % 14 == 0));
    }
    #[test]
    fn monthly_and_yearly() {
        // The 31st: months without one are skipped.
        let s = parse(&cal("BEGIN:VEVENT\r\nDTSTART:20260131T120000\r\nRRULE:FREQ=MONTHLY;COUNT=4\r\nEND:VEVENT\r\n"), &pk);
        assert_eq!(starts(&s, (2026, 1, 1), (2026, 12, 31)), vec![at(2026, 1, 31, 12, 0), at(2026, 3, 31, 12, 0), at(2026, 5, 31, 12, 0), at(2026, 7, 31, 12, 0)]);
        // The second Tuesday of each month, and the last Friday.
        let s = parse(&cal("BEGIN:VEVENT\r\nDTSTART:20260113T100000\r\nRRULE:FREQ=MONTHLY;BYDAY=2TU\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART:20260130T100000\r\nRRULE:FREQ=MONTHLY;BYDAY=-1FR\r\nEND:VEVENT\r\n"), &pk);
        let o = starts(&s, (2026, 12, 1), (2026, 12, 31));
        assert_eq!(o, vec![at(2026, 12, 8, 10, 0), at(2026, 12, 25, 10, 0)]);
        // A birthday, all day, every year; 29 February only in leap years.
        let s = parse(&cal("BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:19900319\r\nRRULE:FREQ=YEARLY\r\nSUMMARY:Birthday\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20240229\r\nRRULE:FREQ=YEARLY\r\nEND:VEVENT\r\n"), &pk);
        assert_eq!(starts(&s, (2026, 1, 1), (2026, 12, 31)), vec![days(2026, 3, 19) * 1440]);
        assert_eq!(starts(&s, (2028, 2, 1), (2028, 2, 29)), vec![days(2028, 2, 29) * 1440]);
        // Thanksgiving: the fourth Thursday of November.
        let s = parse(&cal("BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20201126\r\nRRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=4TH\r\nEND:VEVENT\r\n"), &pk);
        assert_eq!(starts(&s, (2026, 1, 1), (2026, 12, 31)), vec![days(2026, 11, 26) * 1440]);
        // Monthly on the last day by BYMONTHDAY=-1.
        let s = parse(&cal("BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20260131\r\nRRULE:FREQ=MONTHLY;BYMONTHDAY=-1;COUNT=3\r\nEND:VEVENT\r\n"), &pk);
        assert_eq!(starts(&s, (2026, 1, 1), (2026, 12, 31)), vec![days(2026, 1, 31) * 1440, days(2026, 2, 28) * 1440, days(2026, 3, 31) * 1440]);
    }
    #[test]
    fn utc_repeats_and_moved_occurrence() {
        // A weekly UTC meeting; one occurrence moved to another day under the same UID.
        let s = parse(&cal("BEGIN:VEVENT\r\nUID:abc\r\nDTSTART:20261207T100000Z\r\nDTEND:20261207T110000Z\r\nRRULE:FREQ=WEEKLY\r\nSUMMARY:Sync\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nUID:abc\r\nRECURRENCE-ID:20261214T100000Z\r\nDTSTART:20261215T100000Z\r\nDTEND:20261215T110000Z\r\nSUMMARY:Sync (moved)\r\nEND:VEVENT\r\n"), &pk);
        let o = expand(&s, days(2026, 12, 1), days(2026, 12, 31), &pk);
        let st: Vec<i64> = o.iter().map(|o| o.start).collect();
        assert_eq!(st, vec![at(2026, 12, 7, 15, 0), at(2026, 12, 15, 15, 0), at(2026, 12, 21, 15, 0), at(2026, 12, 28, 15, 0)]);
        assert_eq!(o[1].src, 1);
        assert_eq!(o[0].end - o[0].start, 60);
    }
    #[test]
    fn rules_not_followed_show_once() {
        let s = parse(&cal("BEGIN:VEVENT\r\nDTSTART:20261201T100000\r\nRRULE:FREQ=HOURLY;COUNT=5\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART:20261201T110000\r\nRRULE:FREQ=MONTHLY;BYSETPOS=-1;BYDAY=MO,TU\r\nEND:VEVENT\r\n"), &pk);
        assert_eq!(starts(&s, (2026, 11, 1), (2027, 12, 31)).len(), 2);
        assert!(rule("FREQ=WEEKLY;BYDAY=XX").is_none());
        assert!(rule("INTERVAL=2").is_none());
        assert_eq!(rule("FREQ=WEEKLY;INTERVAL=0;WKST=SU").map(|r| (r.interval, r.wkst)), Some((1, 0)));
        assert_eq!(rule("FREQ=MONTHLY;BYDAY=+1MO,-1FR").map(|r| r.byday), Some(vec![(1, 1), (-1, 5)]));
    }
    #[test]
    fn malformed_input_never_panics() {
        let junk = ["", "garbage", "BEGIN:VEVENT", "END:VEVENT", ":::", ";;;:", "BEGIN:VEVENT\nDTSTART:\nEND:VEVENT", "BEGIN:VEVENT\nDTSTART:2026\nEND:VEVENT",
            "BEGIN:VEVENT\nDTSTART:20261221T100000\nDTEND:19000101\nEND:VEVENT", "BEGIN:VEVENT\nSUMMARY;LANGUAGE=\"a:b\":Hi\nDTSTART:20261221\nEND:VEVENT",
            "BEGIN:VEVENT\nDTSTART:20261221\nRRULE:FREQ=DAILY;COUNT=abc\nEND:VEVENT", "BEGIN:VEVENT\nDTSTART:20261221\nRRULE:FREQ=YEARLY;BYMONTH=13\nEND:VEVENT",
            "BEGIN:VEVENT\nDTSTART:20261221\nRRULE:FREQ=MONTHLY;BYDAY=9MO\nEND:VEVENT", "BEGIN:VEVENT\nDTSTART:22001231T235900Z\nRRULE:FREQ=YEARLY;INTERVAL=1000\nEND:VEVENT",
            "BEGIN:VEVENT\nDTSTART:20261221\nRRULE:FREQ=DAILY;UNTIL=nope\nEND:VEVENT", "BEGIN:VEVENT\nDTSTART:20261221T10ü000\nSUMMARY:é\\\nEND:VEVENT",
            "\u{FEFF}BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\n DTSTART:20261221\r\nEND:VEVENT", "BEGIN:VEVENT\nBEGIN:VALARM\nEND:VEVENT\nDTSTART:20261221\nEND:VEVENT\nEND:VEVENT"];
        for j in junk {
            let s = parse(j, &pk);
            let _ = expand(&s, days(2026, 1, 1), days(2027, 12, 31), &pk);
        }
        // A quoted parameter with a colon does not cut the value.
        let s = parse("BEGIN:VEVENT\nSUMMARY;ALTREP=\"http://x/y\":Hi\nDTSTART:20261221\nEND:VEVENT", &pk);
        assert_eq!(s[0].title, "Hi");
        // An end before the start gives no negative length.
        let s = parse("BEGIN:VEVENT\nDTSTART:20261221T100000\nDTEND:20261220T100000\nEND:VEVENT", &pk);
        assert_eq!(s[0].dur, 0);
    }
    #[test]
    fn huge_and_hostile_files_are_capped() {
        // Many events: only the first MAX_EVENTS are kept.
        let mut body = String::new();
        for i in 0..(MAX_EVENTS + 300) { body.push_str(&format!("BEGIN:VEVENT\nDTSTART:20261221T{:02}0000\nSUMMARY:E{i}\nEND:VEVENT\n", i % 24)); }
        assert_eq!(parse(&body, &pk).len(), MAX_EVENTS);
        // Thousands of daily repeats over many years stay within the caps and finish quickly.
        let mut body = String::new();
        for _ in 0..2000 { body.push_str("BEGIN:VEVENT\nDTSTART:19000101T000000\nRRULE:FREQ=DAILY;COUNT=10000\nEND:VEVENT\n"); }
        let s = parse(&body, &pk);
        let t = std::time::Instant::now();
        let o = expand(&s, days(2026, 1, 1), days(2027, 12, 31), &pk);
        assert!(o.len() <= MAX_OCC);
        assert!(t.elapsed().as_secs() < 5);
        let s = parse("BEGIN:VEVENT\nDTSTART:20000101T000000\nRRULE:FREQ=DAILY\nEND:VEVENT\n", &pk);
        assert!(expand(&s, days(2026, 1, 1), days(2030, 12, 31), &pk).len() <= MAX_PER_EVENT);
        // A single enormous folded line and a long title.
        let long = format!("BEGIN:VEVENT\nDTSTART:20261221\nSUMMARY:{}\n{}END:VEVENT\n", "a".repeat(100_000), " b\n".repeat(50_000));
        let s = parse(&long, &pk);
        assert_eq!(s.len(), 1);
        assert!(s[0].title.chars().count() <= MAX_TEXT);
        // Too many exceptions.
        let ex: Vec<String> = (0..2000).map(|_| "20261221".to_string()).collect();
        let s = parse(&format!("BEGIN:VEVENT\nDTSTART;VALUE=DATE:20261201\nRRULE:FREQ=DAILY\nEXDATE;VALUE=DATE:{}\nEND:VEVENT\n", ex.join(",")), &pk);
        assert!(s[0].ex.len() <= MAX_EX);
    }
    #[test]
    fn all_day_exdate_and_multi_day_window() {
        let s = parse(&cal("BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261228\r\nDTEND;VALUE=DATE:20270103\r\nSUMMARY:Trip\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261201\r\nRRULE:FREQ=WEEKLY;BYDAY=TU\r\nEXDATE;VALUE=DATE:20261208\r\nEND:VEVENT\r\n"), &pk);
        // A trip that started before the window still touches it.
        let o = expand(&s, days(2027, 1, 1), days(2027, 1, 31), &pk);
        assert!(o.iter().any(|o| o.src == 0));
        let o = starts(&s[1..], (2026, 12, 1), (2026, 12, 31));
        assert_eq!(o, vec![days(2026, 12, 1) * 1440, days(2026, 12, 15) * 1440, days(2026, 12, 22) * 1440, days(2026, 12, 29) * 1440]);
    }
    #[test]
    fn cancelled_occurrence_leaves_the_series() {
        // How Google and Outlook write one cancelled meeting of a weekly series.
        let s = parse(&cal("BEGIN:VEVENT\r\nUID:w1\r\nDTSTART:20261207T100000\r\nRRULE:FREQ=WEEKLY\r\nSUMMARY:Standup\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nUID:w1\r\nRECURRENCE-ID:20261214T100000\r\nDTSTART:20261214T100000\r\nSTATUS:CANCELLED\r\nSUMMARY:Standup\r\nEND:VEVENT\r\n"), &pk);
        assert_eq!(s.len(), 1);
        assert_eq!(starts(&s, (2026, 12, 1), (2026, 12, 31)), vec![at(2026, 12, 7, 10, 0), at(2026, 12, 21, 10, 0), at(2026, 12, 28, 10, 0)]);
    }
    #[test]
    fn month_and_day_filters() {
        // Friday the 13th.
        let s = parse(&cal("BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20260213\r\nRRULE:FREQ=MONTHLY;BYDAY=FR;BYMONTHDAY=13\r\nEND:VEVENT\r\n"), &pk);
        assert_eq!(starts(&s, (2026, 1, 1), (2026, 12, 31)), vec![days(2026, 2, 13) * 1440, days(2026, 3, 13) * 1440, days(2026, 11, 13) * 1440]);
        // Every day, but only in March.
        let s = parse(&cal("BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20260101\r\nRRULE:FREQ=DAILY;BYMONTH=3\r\nEND:VEVENT\r\n"), &pk);
        let o = starts(&s, (2026, 1, 1), (2026, 12, 31));
        assert_eq!((o.len(), o[0], o[30]), (31, days(2026, 3, 1) * 1440, days(2026, 3, 31) * 1440));
        // A stray comma in BYDAY does not lose the rule.
        assert_eq!(rule("FREQ=WEEKLY;BYDAY=MO,WE,").map(|r| r.byday), Some(vec![(0, 1), (0, 3)]));
    }
    #[test]
    fn counted_series_skip_ahead_and_stop_on_time() {
        // A thousand days from 1 January 2025: the last is 27 September 2027.
        let s = parse(&cal("BEGIN:VEVENT\r\nDTSTART:20250101T080000Z\r\nRRULE:FREQ=DAILY;COUNT=1000\r\nEND:VEVENT\r\n"), &pk);
        let o = starts(&s, (2027, 9, 20), (2027, 10, 10));
        assert_eq!((o.len(), *o.last().unwrap_or(&0)), (8, at(2027, 9, 27, 13, 0)));
        // Weekly, 100 times from Monday 5 January 2026: the last is Monday 29 November 2027.
        let s = parse(&cal("BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20260105\r\nRRULE:FREQ=WEEKLY;INTERVAL=1;COUNT=100\r\nEND:VEVENT\r\n"), &pk);
        assert_eq!(starts(&s, (2027, 11, 1), (2027, 12, 31)), vec![days(2027, 11, 1) * 1440, days(2027, 11, 8) * 1440, days(2027, 11, 15) * 1440, days(2027, 11, 22) * 1440, days(2027, 11, 29) * 1440]);
        // A UTC series that ends inside the window, written to the second.
        let s = parse(&cal("BEGIN:VEVENT\r\nDTSTART:20200101T200000Z\r\nRRULE:FREQ=DAILY;UNTIL=20261210T200000Z\r\nEND:VEVENT\r\n"), &pk);
        let o = starts(&s, (2026, 12, 1), (2026, 12, 31));
        assert_eq!((o.len(), o[0], *o.last().unwrap_or(&0)), (11, at(2026, 12, 1, 1, 0), at(2026, 12, 11, 1, 0)));
    }
    #[test]
    fn single_events_survive_a_spent_budget() {
        let mut body = String::new();
        for _ in 0..400 { body.push_str("BEGIN:VEVENT\nDTSTART:19000101\nRRULE:FREQ=MONTHLY;BYDAY=MO;COUNT=10000\nEND:VEVENT\n"); }
        body.push_str("BEGIN:VEVENT\nDTSTART:20261221T100000\nSUMMARY:Last\nEND:VEVENT\n");
        let s = parse(&body, &pk);
        let o = expand(&s, days(2026, 12, 1), days(2026, 12, 31), &pk);
        assert!(o.iter().any(|o| o.src as usize == s.len() - 1));
    }
    #[test]
    fn a_full_size_calendar_reads_quickly() {
        // About 4 MB of ordinary events, many of them weekly, read and worked out for a year.
        let mut body = String::from("BEGIN:VCALENDAR\r\n");
        let mut i = 0;
        while body.len() < MAX_BYTES - 400 {
            body.push_str(&format!("BEGIN:VEVENT\r\nUID:{i}@example.com\r\nDTSTAMP:20261201T000000Z\r\nDTSTART:2026{:02}{:02}T{:02}0000Z\r\nDTEND:2026{:02}{:02}T{:02}3000Z\r\n{}SUMMARY:Meeting number {i} about something\r\nDESCRIPTION:A longer description that is not read\\, but has to be skipped\r\nEND:VEVENT\r\n",
                i % 12 + 1, i % 28 + 1, i % 24, i % 12 + 1, i % 28 + 1, i % 24, if i % 3 == 0 { "RRULE:FREQ=WEEKLY\r\n" } else { "" }));
            i += 1;
        }
        let t = std::time::Instant::now();
        let s = parse(&body, &pk);
        let o = expand(&s, days(2026, 12, 19), days(2027, 12, 20), &pk);
        assert_eq!(s.len(), MAX_EVENTS);
        assert!(!o.is_empty() && o.len() <= MAX_OCC);
        assert!(t.elapsed().as_millis() < 3000, "{:?}", t.elapsed());
    }
}
