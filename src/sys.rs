//! The settings file. What differs between Windows and macOS is in `os`.
use crate::widgets::{self, Size};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// What each system does its own way: theme, region, location, installing, app names and icons.
#[cfg(windows)]
#[path = "sys_win.rs"]
mod os;
#[cfg(target_os = "macos")]
#[path = "../mac/src/sys.rs"]
mod os;
pub use os::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode { Pinned, Desktop, Window }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Look { Solid, Frosted, Clear }
#[derive(Clone)]
pub struct Cfg {
    pub mode: Mode, pub look: Look, pub tint: i32, pub right: bool, pub monitor: i32,
    /// The widgets on the dock, in order, each with its size. A widget that is not listed is hidden.
    pub layout: Vec<(usize, Size)>,
    /// How many columns wide the bar is, 1 to 4.
    pub cols: usize,
    /// 0 dark, 1 light, 2 follow Windows, 3 high contrast.
    pub theme: usize,
    /// 0 cards, 1 flat, 2 minimal.
    pub style: usize,
    /// 0, 1, 2: everything drawn at 100%, 115% or 130%.
    pub zoom: usize,
    /// Language code from `i18n::LANGS`, such as "en" or "ur".
    pub lang: String,
    /// 0: digits follow the language, 1: always 0-9.
    pub numerals: usize,
    /// Moving sun, stars and weather.
    pub anim: bool,
    /// Each widget's own settings, as text, under keys such as "weather.source".
    pub kv: BTreeMap<String, String>,
    pub locate: bool, pub asked: bool, pub place: String, pub cc: String, pub lat: f64, pub lon: f64,
    pub method: usize, pub school: usize, pub adjust: [i32; 6], pub hijri: i32, pub azan: bool, pub alert: [bool; 6], pub sound: bool, pub low: bool,
    pub clock_col: usize, pub date_col: usize, pub accent: usize, pub h24: bool, pub secs: bool,
    pub by_mem: bool, pub x: i32, pub y: i32, pub h: i32,
}
/// Where prayer times point until the user allows location or picks a city.
pub const FALLBACK: (&str, &str, f64, f64) = ("New York City", "US", 40.71, -74.01);
impl Default for Cfg {
    fn default() -> Self {
        Cfg {
            mode: Mode::Pinned, look: Look::Frosted, tint: 1, right: true, monitor: -1,
            // Prayer times start off; turning them on asks for location once.
            layout: [(widgets::CPU, Size::M), (widgets::MEM, Size::S), (widgets::GPU, Size::S), (widgets::APPS, Size::M), (widgets::NET, Size::M), (widgets::DRIVES, Size::M)].to_vec(),
            cols: 2, theme: 0, style: 0, zoom: 0, lang: crate::i18n::system_lang(), numerals: 0, anim: true, kv: BTreeMap::new(),
            locate: false, asked: false, place: FALLBACK.0.into(), cc: FALLBACK.1.into(), lat: FALLBACK.2, lon: FALLBACK.3,
            method: 0, school: 0, adjust: [0; 6], hijri: 0, azan: true, alert: [true, false, true, true, true, true], sound: true, low: true,
            clock_col: 0, date_col: 0, accent: 0, h24: false, secs: false,
            by_mem: true, x: i32::MIN, y: 80, h: 790,
        }
    }
}

/// Settings live in the user's own folder, not in AppData, so they outlast an uninstall (the Store clears an app's
/// AppData when it's removed) and a reinstall picks up where the user left off. "Reset settings" deletes them.
pub fn file() -> PathBuf { PathBuf::from(std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_else(|| ".".into())).join(".sidebardock").join("settings.ini") }
/// Earlier homes of the settings file: version 0.4-0.5, then Gads. Each is moved over once.
fn old_files() -> Vec<PathBuf> { if cfg!(windows) { ["SidebarDock", "Gads"].iter().map(|d| PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into())).join(d).join("settings.ini")).collect() } else { vec![] } }
impl Cfg {
    pub fn load() -> Self {
        let mut c = Cfg::default();
        // Method and madhab start from what is usual where the user lives; anything saved overrides them.
        (c.method, c.school) = crate::prayer::regional(&country());
        let mut from_old = false;
        let text = std::fs::read_to_string(file()).ok().or_else(|| { from_old = true; old_files().iter().find_map(|f| std::fs::read_to_string(f).ok()) }).unwrap_or_default();
        c.apply(&text);
        // Versions before 0.8 were English only, so an upgrade stays in English until the user picks a language.
        if !text.is_empty() && !text.lines().any(|l| l.starts_with("lang=")) { c.lang = "en".into(); }
        if from_old && !text.is_empty() { c.save(); }
        if file().exists() {
            for f in old_files() { if f.exists() { let _ = std::fs::remove_file(&f); let _ = std::fs::remove_dir(f.parent().unwrap()); } }
        }
        c
    }
    /// Reads settings text over the current values: a line that is missing leaves its setting alone.
    pub fn apply(&mut self, text: &str) {
        let c = self;
        let mut shown: Option<i32> = None;
        let mut laid = false;
        for l in text.lines() {
            let Some((k, v)) = l.split_once('=') else { continue };
            let f = v.trim().parse::<f64>();
            if let Some(key) = k.trim().strip_prefix("kv.") { c.kv.insert(key.to_string(), unescape(v)); continue; }
            match k.trim() {
                "lang" => { if crate::i18n::LANGS.iter().any(|l| l.0 == v.trim()) { c.lang = v.trim().to_string(); } continue }
                "layout" => {
                    laid = true;
                    c.layout = v.split(',').filter_map(|e| { let (id, sz) = e.trim().split_once(':')?; Some((widgets::kind(id)?, match sz { "s" => Size::S, "l" => Size::L, _ => Size::M })) }).collect();
                    let mut seen = vec![];
                    c.layout.retain(|e| if seen.contains(&e.0) { false } else { seen.push(e.0); true });
                    continue
                }
                "place" => { c.place = v.trim().to_string(); continue }
                "cc" => { c.cc = v.trim().to_string(); continue }
                "lat" => { if let Ok(f) = f { c.lat = f.clamp(-90.0, 90.0) } continue }
                "lon" => { if let Ok(f) = f { c.lon = f.clamp(-180.0, 180.0) } continue }
                _ => {}
            }
            if k.trim() == "adjust" {
                for (i, x) in v.split(',').take(6).enumerate() { c.adjust[i] = x.trim().parse::<i32>().unwrap_or(0).clamp(-30, 30); }
                continue;
            }
            let Ok(n) = v.trim().parse::<i32>() else { continue };
            let b = n != 0;
            let pick = |len: usize| n.clamp(0, len as i32 - 1) as usize;
            match k.trim() {
                "mode" => c.mode = match n { 1 => Mode::Desktop, 2 => Mode::Window, _ => Mode::Pinned },
                "look" => c.look = match n { 0 => Look::Solid, 2 => Look::Clear, _ => Look::Frosted }, "tint" => c.tint = n.clamp(0, 2),
                "right" => c.right = b, "monitor" => c.monitor = n,
                "show" => shown = Some(n), // versions before 0.8 kept seven on/off switches
                "cols" => c.cols = n.clamp(1, 4) as usize, "theme" => c.theme = pick(4), "style" => c.style = pick(3), "zoom" => c.zoom = pick(3),
                "numerals" => c.numerals = pick(2), "anim" => c.anim = b,
                "city" => { // versions up to 0.4 saved a place in a fixed list of 12
                    let o = crate::prayer::OLD_CITIES[pick(12)];
                    (c.place, c.cc, c.lat, c.lon) = (o.0.into(), o.1.into(), o.2, o.3);
                    c.asked = true;
                }
                "locate" => c.locate = b, "asked" => c.asked = b,
                "method" => c.method = pick(crate::prayer::METHODS.len()),
                "hanafi" => c.school = if b { 0 } else { 1 }, // older settings files
                "school" => c.school = pick(crate::prayer::SCHOOLS.len()), "hijri" => c.hijri = n.clamp(-2, 2), "azan" => c.azan = b, "sound" => c.sound = b,
                "alerts" => for i in 0..6 { c.alert[i] = n >> i & 1 == 1 },
                "font" => { c.kv.insert("font.en".into(), FONTS[pick(FONTS.len())].into()); } "clock_col" => c.clock_col = pick(COLORS.len()), "date_col" => c.date_col = pick(COLORS.len()),
                "accent" => c.accent = pick(ACCENTS.len()), "h24" => c.h24 = b, "secs" => c.secs = b,
                "low" => c.low = b, "by_mem" => c.by_mem = b,
                "x" => c.x = n, "y" => c.y = n, "h" => c.h = n.clamp(300, 4000), _ => {}
            }
        }
        // Settings from before 0.8: the seven switches become the widget list, in the old order.
        if let (false, Some(n)) = (laid, shown) {
            let on = |i: usize| n >> i & 1 == 1;
            c.layout = [(0, widgets::PRAYER, Size::M), (1, widgets::CPU, Size::M), (2, widgets::MEM, Size::S), (3, widgets::GPU, Size::S), (4, widgets::APPS, Size::M), (5, widgets::NET, Size::M), (6, widgets::DRIVES, Size::M)]
                .into_iter().filter(|e| on(e.0)).map(|e| (e.1, e.2)).collect();
        }
        // A place saved by version 0.5 counts as already chosen, so nobody is asked again after updating.
        if text.contains("place=") && !text.contains("asked=") { c.asked = true; }
    }
    pub fn set_city(&mut self, t: &crate::places::City) {
        self.place = t.name.into();
        self.cc = crate::places::country(t.country).0.into();
        (self.lat, self.lon) = (t.lat, t.lon);
    }
    /// True when the widget is on the dock.
    pub fn has(&self, kind: usize) -> bool { self.layout.iter().any(|e| e.0 == kind) }
    /// The typeface for the current language: the user's pick, or the built-in one.
    pub fn font(&self) -> String { self.kv.get(&format!("font.{}", self.lang)).cloned().unwrap_or_else(|| "Geist".into()) }
    pub fn save(&self) {
        let layout = self.layout.iter().map(|e| format!("{}:{}", widgets::KINDS[e.0].id, match e.1 { Size::S => "s", Size::M => "m", Size::L => "l" })).collect::<Vec<_>>().join(",");
        let kv: String = self.kv.iter().map(|(k, v)| format!("kv.{k}={}\n", escape(v))).collect();
        let alerts = (0..6).fold(0, |a, i| a | (self.alert[i] as i32) << i);
        let s = format!(
            "alerts={alerts}\nsound={}\nmode={}\nlook={}\ntint={}\nright={}\nmonitor={}\nlayout={layout}\ncols={}\ntheme={}\nstyle={}\nzoom={}\nlang={}\nnumerals={}\nanim={}\nlocate={}\nasked={}\nplace={}\ncc={}\nlat={:.4}\nlon={:.4}\nmethod={}\nschool={}\nadjust={}\nhijri={}\nazan={}\nlow={}\nclock_col={}\ndate_col={}\naccent={}\nh24={}\nsecs={}\nby_mem={}\nx={}\ny={}\nh={}\n{kv}",
            self.sound as i32, self.mode as i32, self.look as i32, self.tint, self.right as i32, self.monitor, self.cols, self.theme, self.style, self.zoom, self.lang, self.numerals, self.anim as i32, self.locate as i32, self.asked as i32, self.place, self.cc, self.lat, self.lon,
            self.method, self.school, self.adjust.map(|x| x.to_string()).join(","), self.hijri, self.azan as i32, self.low as i32,
            self.clock_col, self.date_col, self.accent, self.h24 as i32, self.secs as i32, self.by_mem as i32, self.x, self.y, self.h);
        let f = file();
        if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
        // The file now holds notes and tasks too, so it is written beside itself and swapped in: a crash or power cut
        // mid-write leaves the old file whole.
        let tmp = f.with_extension("tmp");
        if std::fs::write(&tmp, s).is_ok() && std::fs::rename(&tmp, &f).is_err() { let _ = std::fs::remove_file(&tmp); }
    }
}
/// Widget settings can hold any text, such as a note, so line breaks and backslashes are written as \n and \\.
fn escape(v: &str) -> String { v.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "") }
fn unescape(v: &str) -> String {
    let (mut out, mut it) = (String::new(), v.chars());
    while let Some(c) = it.next() { if c == '\\' { match it.next() { Some('n') => out.push('\n'), Some(o) => out.push(o), None => {} } } else { out.push(c) } }
    out
}
/// Font files the user has downloaded, in the `fonts` folder beside the settings file.
pub fn font_files() -> Vec<PathBuf> {
    let Ok(d) = std::fs::read_dir(folder().join("fonts")) else { return vec![] };
    d.flatten().map(|e| e.path()).filter(|p| p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("ttf") || x.eq_ignore_ascii_case("otf"))).collect()
}
/// The folder beside the settings file, for things such as downloaded fonts.
pub fn folder() -> PathBuf { file().parent().unwrap().to_path_buf() }
/// Deletes the settings file, so the next start is a fresh one.
pub fn reset_settings() { let _ = std::fs::remove_file(file()); let _ = std::fs::remove_dir_all(folder().join("fonts")); let _ = std::fs::remove_dir(folder()); }

/// Typefaces for the dock's text. The first is built in; the rest come with Windows.
pub const FONTS: [&str; 6] = ["Geist", "Segoe UI Variable Display", "Bahnschrift", "Cascadia Mono", "Georgia", "Consolas"];
/// Colours for the time and the date.
pub const COLORS: [(&str, u32); 7] = [("White", 0xFFF3F6F9), ("Blue", 0xFF7DB9FF), ("Teal", 0xFF5ED6AE), ("Gold", 0xFFF5C451), ("Rose", 0xFFFF8FA3), ("Violet", 0xFFC0A8FF), ("Silver", 0xFFAAB4C0)];
/// Accent for bars, charts, switches and highlights.
pub const ACCENTS: [(&str, u32); 6] = [("Blue", 0xFF4F9EF5), ("Teal", 0xFF35B88F), ("Violet", 0xFF9B7BF7), ("Amber", 0xFFE8A317), ("Rose", 0xFFE8607A), ("Green", 0xFF56B84A)];
