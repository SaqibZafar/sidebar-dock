//! Sidebar Dock for macOS: the window, menus, notifications and mouse. The widgets, layout and settings are the Windows
//! version's own files, used as they are.
#[path = "../../src/fonts.rs"] mod fonts;
#[path = "../../src/i18n.rs"] mod i18n;
#[path = "../../src/json.rs"] mod json;
#[path = "../../src/lang/mod.rs"] mod lang;
#[path = "../../src/net.rs"] mod net;
#[path = "../../src/places.rs"] mod places;
#[path = "../../src/prayer.rs"] mod prayer;
#[path = "../../src/sys.rs"] mod sys;
#[path = "../../src/ui.rs"] mod ui;
#[path = "../../src/widgets/mod.rs"] mod widgets;
mod data;
mod gfx;
mod kit;
mod mover;
mod os;
mod picker;
mod room;
mod words;
use data::Data;
use gfx::Gfx;
use i18n::{n, t, tf};
use kit::*;
use objc2::runtime::{AnyObject, Bool, Sel};
use objc2::{class, msg_send, sel};
use os::{ns, pool, Id, NIL};
pub use os::open_url;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicI32, AtomicPtr, Ordering};
use std::sync::Mutex;
use std::time::Instant;
use sys::{Cfg, Look, Mode};
use ui::{bar_w, Act, Drag, Theme, SET_W};
use widgets::{Size, KINDS, R};

pub struct App {
    win_id: Id, view_id: Id, glass: Id, pub cfg: Cfg, pub d: Data, pub g: Gfx,
    pub zones: Vec<(f32, f32, f32, f32, Act)>, pub hover: Option<Act>, pub mouse: (f32, f32),
    pub settings: bool, pub scroll: f32, pub page_scroll: f32, pub page_max: f32, pub list: (f32, f32, f32, f32),
    pub confirm: Option<String>, pub note: Option<(String, Instant)>, pub names: HashMap<String, (String, Option<gfx::Bitmap>)>,
    pub public_ip: Option<String>, pub ip_busy: bool, pub auto: bool, pub snap: bool,
    pub now: f64, pub date: (i32, i32, i32), pub date_text: String, pub prayers: [f64; 6], pub fajr_next: f64, fake: Option<f64>, last_min: i64,
    covered: bool, snap_to: Option<(i32, bool)>, warned: Vec<String>, grip: Option<Grip>, cursor: Pointer, shown_on: Area,
    pub cards: Vec<R>, shape: Option<Vec<(i32, i32, i32, i32)>>,
    toast_win: Id, toast_view: Id, queue: VecDeque<Note>, toast: Option<Toast>, tg: Option<Gfx>, tray: Id, sound: Id,
    pub loc_busy: bool, loc_at: Option<Instant>, pub loc_err: Option<String>, loc_first: bool, loc: Id,
    /// The colours of the current theme; set at the start of every paint.
    pub th: Theme,
    /// What each widget remembers.
    pub ws: widgets::States,
    /// Arrange mode, the widget being dragged in it, and where each widget was last drawn.
    pub arrange: bool, pub drag: Option<Drag>, pub placed: Vec<(usize, R, Size)>,
    /// The visible band below the header: its top and bottom, in dock units.
    pub view: (f32, f32),
    /// The Mac's own theme: light, and increased contrast.
    pub win: (bool, bool),
    /// Seconds since the dock started, for animation.
    pub anim: f32, t0: Instant, anim_ms: u32, anim_timer: Id, toast_timer: Id, sizing: bool, away: bool, ticks: u32,
    /// True for screenshots: widgets show sample data and nothing goes online.
    pub demo: bool,
    /// False while testing: no question about moving windows comes up by itself.
    asks: bool,
    /// Out of sight while a program fills the screen.
    hidden: bool,
}
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Held while the mouse button is down on the header or an edge: moving the dock, or resizing it.
#[derive(Clone, Copy)]
enum Grip { Move { from: (f64, f64), was: Area, moving: bool }, Left(Area), Right(Area), Bottom(Area) }

/// What background threads send to the main one.
enum Mail { Data(usize, u32, Result<Vec<u8>, String>), Ip(Option<String>), Icon(String, Vec<u8>, i32), Full(bool), Quit }
/// A program has filled the dock's screen, or no longer does.
pub fn post_full(on: bool) { post(Mail::Full(on)); }
pub fn post_icon(name: String, pixels: Vec<u8>, px: i32) { post(Mail::Icon(name, pixels, px)); }
static MAIL: Mutex<VecDeque<Mail>> = Mutex::new(VecDeque::new());
fn post(m: Mail) {
    if let Ok(mut q) = MAIL.lock() { q.push_back(m); }
    unsafe { let _: () = msg_send![target(|_| {}), performSelectorOnMainThread: sel!(mail:), withObject: NIL, waitUntilDone: Bool::NO]; }
}
/// Delivers a background thread's result to a widget on the main thread. Cheap to copy and safe to move to a thread.
#[derive(Clone, Copy)]
pub struct Poster(isize);
impl Poster {
    /// Sends `r` to the `data` function of widget `kind`, with a `tag` of the widget's choosing.
    pub fn send(&self, kind: usize, tag: u32, r: Result<Vec<u8>, String>) { if self.0 != 0 { post(Mail::Data(kind, tag, r)); } }
}
/// A notification: title, one line of detail, icon, accent colour.
#[derive(Clone)]
pub struct Note { pub title: String, pub body: String, pub icon: char, pub accent: u32 }
/// The notification on screen. It slides up from the bottom edge of its own window, waits, then slides back down.
struct Toast { note: Note, phase: u8, t: Instant, hover: bool, zoom: f32 }
const SLIDE_IN: f32 = 0.32;
const SLIDE_OUT: f32 = 0.24;
const SHOW_FOR: f32 = 5.0;
pub const TOAST_H: f32 = 84.0;

/// A soft two-note chime, made once in memory so it plays the same whatever sound scheme Windows uses.
fn chime() -> &'static [u8] {
    static W: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    W.get_or_init(|| {
        let rate = 22050u32;
        let n = (rate as f32 * 1.6) as usize;
        let mut pcm = vec![0f32; n];
        for (start, f) in [(0.0f32, 659.25f32), (0.26, 523.25)] {
            for i in (start * rate as f32) as usize..n {
                let t = i as f32 / rate as f32 - start;
                let env = (t / 0.006).min(1.0) * (-t * 3.4).exp();
                let w = std::f32::consts::TAU * f * t;
                pcm[i] += env * (w.sin() + 0.32 * (2.0 * w).sin() * (-t * 4.0).exp() + 0.1 * (3.0 * w).sin() * (-t * 6.0).exp());
            }
        }
        let data: Vec<u8> = pcm.iter().flat_map(|x| (((x * 0.28).clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
        let mut w = Vec::with_capacity(data.len() + 44);
        w.extend(b"RIFF"); w.extend((36 + data.len() as u32).to_le_bytes()); w.extend(b"WAVEfmt ");
        w.extend(16u32.to_le_bytes()); w.extend(1u16.to_le_bytes()); w.extend(1u16.to_le_bytes());
        w.extend(rate.to_le_bytes()); w.extend((rate * 2).to_le_bytes()); w.extend(2u16.to_le_bytes()); w.extend(16u16.to_le_bytes());
        w.extend(b"data"); w.extend((data.len() as u32).to_le_bytes()); w.extend(data);
        w
    })
}

impl App {
    fn new() -> Result<Self, String> {
        let cfg = Cfg::load();
        let mut d = Data::new(cfg.has(widgets::GPU));
        d.by_mem = cfg.by_mem;
        let mut a = App {
            win_id: NIL, view_id: NIL, glass: NIL, d, g: Gfx::new()?, zones: vec![], hover: None, mouse: (-1.0, -1.0), settings: false, scroll: 0.0, page_scroll: 0.0, page_max: 0.0, list: (0.0, 0.0, 0.0, 0.0),
            confirm: None, note: None, names: HashMap::new(), public_ip: None, ip_busy: false, auto: sys::autostart(), snap: false, now: 0.0, date: (0, 0, 0), date_text: String::new(), prayers: [0.0; 6], fajr_next: 0.0, fake: None, last_min: -1,
            covered: false, snap_to: None, warned: vec![], grip: None, cursor: Pointer::Arrow, shown_on: Area::default(), cards: vec![], shape: None,
            toast_win: NIL, toast_view: NIL, queue: VecDeque::new(), toast: None, tg: None, tray: NIL, sound: NIL, loc_busy: false, loc_at: None, loc_err: None, loc_first: false, loc: NIL,
            th: Theme::default(), ws: Default::default(), arrange: false, drag: None, placed: vec![], view: (0.0, 0.0), win: (sys::windows_light(), sys::windows_contrast()),
            anim: 0.0, t0: Instant::now(), anim_ms: 0, anim_timer: NIL, toast_timer: NIL, sizing: false, away: false, ticks: 0, demo: false, asks: false, hidden: false, cfg,
        };
        i18n::set(&a.cfg.lang, a.cfg.numerals == 1);
        // A Mac whose graphics card can't be read shows no graphics tile rather than an empty one.
        if a.d.gpu.is_none() { a.cfg.layout.retain(|e| e.0 != widgets::GPU); }
        let _ = a.g.load_fonts(&sys::font_files());
        a.clock();
        Ok(a)
    }
    fn monitor_index(&self, n: usize) -> usize {
        if self.cfg.monitor < 0 || self.cfg.monitor as usize >= n { if self.cfg.right { n.saturating_sub(1) } else { 0 } } else { self.cfg.monitor as usize }
    }
    pub fn monitor_name(&self) -> String {
        let n = screens().len();
        let i = self.monitor_index(n);
        if n <= 1 { t("Only screen").into() } else if i == 0 { t("Left screen").into() } else if i == n - 1 { t("Right screen").into() } else { tf("Screen {0} of {1}", &[&i18n::n(&(i + 1).to_string()), &i18n::n(&n.to_string())]) }
    }
    fn clock(&mut self) {
        i18n::set(&self.cfg.lang, self.cfg.numerals == 1); // the date below is worded in the current language
        let unix = os::unix_now();
        let mut l: libc::tm = unsafe { std::mem::zeroed() };
        unsafe { libc::tzset(); libc::localtime_r(&unix, &mut l); }
        let tz = (l.tm_gmtoff as f64 / 60.0).round();
        self.now = self.fake.unwrap_or(l.tm_hour as f64 * 60.0 + l.tm_min as f64 + l.tm_sec as f64 / 60.0);
        self.date = (l.tm_year + 1900, l.tm_mon + 1, l.tm_mday);
        let (year, month, mday) = self.date;
        const D: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
        self.date_text = tf("{0} {1} {2}", &[t(D[l.tm_wday as usize % 7]), &n(&mday.to_string()), t(M[(month as usize).clamp(1, 12) - 1])]);
        if self.cfg.lang == "fa" {
            // Persian uses the Solar Hijri calendar for everyday dates.
            const JM: [&str; 12] = ["Farvardin", "Ordibehesht", "Khordad", "Tir", "Mordad", "Shahrivar", "Mehr", "Aban", "Azar", "Dey", "Bahman", "Esfand"];
            let (jy, jm, jd) = widgets::calendar::jalali(year, month, mday);
            self.date_text = tf("{0} {1} {2} {3}", &[t(D[l.tm_wday as usize % 7]), &n(&jd.to_string()), t(JM[(jm as usize).clamp(1, 12) - 1]), &n(&jy.to_string())]);
        }
        let c = (0, self.cfg.lat, self.cfg.lon);
        let (y, m, dd) = self.date;
        let hanafi = self.cfg.school == 0;
        let adj = self.cfg.adjust.map(|x| x as f64);
        self.prayers = prayer::times((y, m, dd), c.1, c.2, tz, self.cfg.method, hanafi);
        for (p, a) in self.prayers.iter_mut().zip(adj) { *p += a; }
        self.fajr_next = prayer::times((y, m, dd + 1), c.1, c.2, tz, self.cfg.method, hanafi)[0] + adj[0];
    }
    fn alerts(&mut self) {
        let m = self.now as i64;
        if m == self.last_min { return; }
        let first = self.last_min < 0;
        self.last_min = m;
        if first { return; }
        if self.cfg.azan && self.cfg.has(widgets::PRAYER) {
            for i in 0..6 {
                if !self.cfg.alert[i] { continue; }
                let p = self.prayers[i] as i64;
                if m == p - 5 { self.prayer_note(i, true) } else if m == p { self.prayer_note(i, false) }
            }
        }
        if self.cfg.low {
            for i in 0..self.d.drives.len() {
                let d = &self.d.drives[i];
                if d.total > 0 && (d.free as f64) < d.total as f64 * 0.10 && !self.warned.contains(&d.name) {
                    let (l, f) = (d.name.clone(), ui::bytes(d.free));
                    self.warned.push(l.clone());
                    self.notify(Note { title: tf("Drive {0}: is nearly full", &[&l]).replace(&format!("{l}:"), &l), body: tf("{0} left. Free some space to keep Windows running well.", &[&n(&f)]), icon: '\u{EDA2}', accent: 0xFFF0B429 });
                }
            }
        }
    }
    pub fn prayer_note(&mut self, i: usize, before: bool) {
        let (name, p) = (t(prayer::NAMES[i]), self.prayers[i]);
        let at = self.hm_full(p);
        let city = self.cfg.place.clone();
        let (title, body) = match (i, before) {
            (1, true) => (t("Sunrise in 5 minutes").to_string(), tf("Fajr time ends at {0}, {1}.", &[&at, &city])),
            (1, false) => (t("The sun is rising").to_string(), tf("Fajr time has ended, {0}.", &[&city])),
            (_, true) => (tf("{0} in 5 minutes", &[name]), tf("Azan at {0}, {1}.", &[&at, &city])),
            (_, false) => (tf("It is time for {0}", &[name]), tf("Azan {0}, {1}.", &[&at, &city])),
        };
        self.notify(Note { title, body, icon: if i == 1 { '\u{E706}' } else { '\u{EA8F}' }, accent: sys::ACCENTS[self.cfg.accent].1 });
    }
    pub fn notify(&mut self, n: Note) {
        self.queue.push_back(n);
        if self.toast.is_none() { self.next_toast(); }
    }
    /// Where the notification goes: over the bottom of the dock, or the bottom-right corner when the dock sits on the desktop.
    fn next_toast(&mut self) {
        let Some(note) = self.queue.pop_front() else { return };
        let zoom = self.zoom();
        let r = if self.cfg.mode == Mode::Desktop {
            let all = screens();
            let k = all.get(self.monitor_index(all.len())).copied().unwrap_or_default().work;
            Area { left: k.right - (SET_W * zoom) as f64, top: k.bottom - (TOAST_H * zoom) as f64, ..k }
        } else { let f = frame(self.win_id); Area { top: f.bottom - (TOAST_H * zoom) as f64, ..f } };
        if self.tg.is_none() { self.tg = Gfx::new().ok(); if let Some(g) = self.tg.as_mut() { let _ = g.load_fonts(&sys::font_files()); } }
        self.toast = Some(Toast { note, phase: 0, t: Instant::now(), hover: false, zoom });
        set_frame(self.toast_win, r);
        self.toast_frame();
        unsafe {
            if self.cfg.sound && !self.sound.is_null() { let _: Bool = msg_send![self.sound, stop]; let _: Bool = msg_send![self.sound, play]; }
            let _: () = msg_send![self.toast_win, orderFrontRegardless];
        }
        self.toast_every(0.016);
    }
    fn toast_every(&mut self, secs: f64) { stop_timer(&mut self.toast_timer); self.toast_timer = timer(secs, sel!(toast:)); }
    fn toast_frame(&mut self) {
        let Some(t) = self.toast.as_mut() else { return };
        let e = t.t.elapsed().as_secs_f32();
        let ease = |x: f32| 1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(3);
        let mut every = None;
        let (shown, left) = match t.phase {
            0 if e >= SLIDE_IN => { t.phase = 1; t.t = Instant::now(); every = Some(0.05); (1.0, 1.0) }
            0 => (ease(e / SLIDE_IN), 1.0),
            1 if t.hover => { t.t = Instant::now(); (1.0, 1.0) }
            1 if e >= SHOW_FOR => { t.phase = 2; t.t = Instant::now(); every = Some(0.016); (1.0, 0.0) }
            1 => (1.0, 1.0 - e / SHOW_FOR),
            _ if e >= SLIDE_OUT => {
                self.toast = None;
                stop_timer(&mut self.toast_timer);
                unsafe { let _: () = msg_send![self.toast_win, orderOut: NIL]; }
                return self.next_toast();
            }
            _ => (1.0 - ease(e / SLIDE_OUT).powf(0.6), 0.0),
        };
        let (zoom, note) = (t.zoom, t.note.clone());
        if let Some(s) = every { self.toast_every(s); }
        let (f, back) = (frame(self.toast_win), backing(self.toast_win));
        let (w, h, s) = ((f.w() * back).round() as i32, (f.h() * back).round() as i32, zoom * back as f32);
        let Some(mut g) = self.tg.take() else { return };
        std::mem::swap(&mut self.g, &mut g);
        if self.g.begin(w, h, s).is_ok() { self.paint_toast(&note, w as f32 / s, h as f32 / s, shown, left); self.g.end(); }
        std::mem::swap(&mut self.g, &mut g);
        show_picture(self.toast_view, &g, back);
        self.tg = Some(g);
    }
    fn dismiss_toast(&mut self) {
        if let Some(t) = self.toast.as_mut() { if t.phase < 2 { t.phase = 2; t.t = Instant::now(); self.toast_every(0.016); } }
    }
    /// The dock's icon in the menu bar: a click opens its menu.
    fn add_tray(&mut self) {
        pool(|| unsafe {
            let b: Id = msg_send![class!(NSStatusBar), systemStatusBar];
            let i: Id = msg_send![b, statusItemWithLength: -2.0f64];
            let i: Id = msg_send![i, retain];
            let k: Id = msg_send![i, button];
            let (name, tip) = (ns("sidebar.right"), ns("Sidebar Dock"));
            let p: Id = msg_send![class!(NSImage), imageWithSystemSymbolName: name.id(), accessibilityDescription: tip.id()];
            let _: () = msg_send![k, setImage: p];
            let _: () = msg_send![k, setToolTip: tip.id()];
            let _: () = msg_send![k, setTarget: target(|_| {})];
            let _: () = msg_send![k, setAction: Some(sel!(tray:))];
            let _: isize = msg_send![k, sendActionOn: 10usize]; // left or right button down
            self.tray = i;
        })
    }

    // ---- window ----
    /// Puts the window where the current mode wants it. macOS has no way for a program to keep an edge of the screen for
    /// itself, so a pinned dock stays in front and `mover` moves the other windows out from under it.
    fn place(&mut self) {
        let all = screens();
        if all.is_empty() { return; }
        let m = all[self.monitor_index(all.len())];
        self.shown_on = m.work;
        let zoom = self.zoom() as f64;
        let (w, k) = ((self.lw() as f64 * zoom).round(), m.work);
        let (r, level, spaces) = match self.cfg.mode {
            // On every Space, and still while Mission Control moves the others.
            Mode::Pinned => (if self.cfg.right { Area { left: k.right - w, ..k } } else { Area { right: k.left + w, ..k } }, LEVEL_FLOAT, 1usize | 1 << 4 | 1 << 6),
            Mode::Desktop => (if self.cfg.right { Area { left: k.right - w, ..k } } else { Area { right: k.left + w, ..k } }, level_desktop(), 1 | 1 << 4 | 1 << 6),
            Mode::Window => {
                let h = (self.cfg.h as f64 * zoom).min(k.h());
                let (x, y) = (self.cfg.x as f64, self.cfg.y as f64);
                if !all.iter().any(|s| x + w > s.all.left && x < s.all.right && y >= s.all.top && y < s.all.bottom - 40.0) {
                    self.cfg.x = if self.cfg.right { k.right - w - 60.0 } else { k.left + 60.0 } as i32;
                    self.cfg.y = k.top as i32 + 40;
                }
                let (x, y) = (self.cfg.x as f64, self.cfg.y as f64);
                (Area { left: x, top: y, right: x + w, bottom: y + h }, LEVEL_FLOAT, 1 | 1 << 6)
            }
        };
        unsafe {
            let _: () = msg_send![self.win_id, setLevel: level];
            let _: () = msg_send![self.win_id, setCollectionBehavior: spaces];
            let _: () = msg_send![self.win_id, setHasShadow: Bool::new(self.cfg.mode == Mode::Window)];
        }
        set_frame(self.win_id, r);
        let pinned = self.cfg.mode == Mode::Pinned;
        if !pinned { self.hidden = false; }
        if !self.hidden { unsafe { let _: () = msg_send![self.win_id, orderFrontRegardless]; } }
        mover::set(pinned.then_some(mover::Pin { room: room::Room { all: m.all, work: k, strip: r, right: self.cfg.right }, display: m.id, make: self.makes_room() }));
        self.draw();
    }
    /// A pinned dock leaves the screen to a full-screen program. Reminders still show over it.
    fn hide(&mut self, on: bool) {
        let on = on && self.cfg.mode == Mode::Pinned;
        if on == self.hidden { return; }
        self.hidden = on;
        unsafe { if on { let _: () = msg_send![self.win_id, orderOut: NIL]; } else { let _: () = msg_send![self.win_id, orderFrontRegardless]; } }
        if !on { self.covered = false; self.away = false; }
    }
    /// Other programs' windows are to keep clear of the pinned dock. On from the start, as on Windows.
    fn makes_room(&self) -> bool { self.kv("mac.room") != Some("0") }
    fn word(&self, w: usize) -> &'static str { words::word(&self.cfg.lang, w) }
    /// Explains why the permission is needed, then has macOS ask for it.
    fn ask_room(&mut self) {
        self.set_kv("mac.asked", VERSION);
        if ask(self.word(words::TITLE), self.word(words::WHY), &[self.word(words::GO), self.word(words::LATER)]) == 0 { mover::request(sys::LABEL); }
    }
    /// The height the setting takes on the settings page, and the setting itself.
    pub fn room_rows(&self) -> f32 { if self.cfg.mode != Mode::Pinned { 0.0 } else if self.makes_room() && !mover::allowed() { 50.0 } else { 31.0 } }
    pub fn draw_room(&mut self, y: f32) {
        let rows = self.room_rows();
        if rows == 0.0 { return; }
        self.s_toggle(self.word(words::ROOM), rows < 40.0 && self.makes_room(), y, Act::Room);
        if rows > 40.0 {
            self.zone(ui::IX, y + 26.0, ui::IW, 20.0, Act::Room);
            let c = self.th.link;
            self.g.text(self.word(words::HINT), ui::IX, y + 26.0, ui::IW, 18.0, ui::META, 400, c, gfx::Al::L);
        }
    }
    /// Frosted glass is blurred live by macOS itself, so it costs this program nothing per frame. On the desktop only the
    /// cards are glass, so it is cut to their shape.
    fn backdrop(&mut self) {
        let on = self.cfg.look == Look::Frosted && !self.th.hc;
        let (f, back) = (frame(self.win_id), backing(self.win_id));
        let (w, h, s) = ((f.w() * back).round() as i32, (f.h() * back).round() as i32, self.g.scale);
        let px = |v: f32| (v * s).round() as i32;
        let want = on.then(|| {
            let mut v = vec![(w, h, self.th.light as i32, self.cfg.mode as i32)];
            if self.cfg.mode == Mode::Desktop { v.extend(self.cards.iter().map(|c| (px(self.g.mx(c.x, c.w)), px(c.y), px(c.w), px(c.h)))); }
            v
        });
        if want == self.shape { return; }
        let on = want.is_some();
        pool(|| unsafe {
            let _: () = msg_send![self.glass, setHidden: Bool::new(!on)];
            if let Some(v) = &want {
                appearance(self.glass, !self.th.light);
                let all = [(0.0, 0.0, w as f32, h as f32)];
                let cards: Vec<_> = v[1..].iter().map(|c| (c.0 as f32, c.1 as f32, c.2 as f32, c.3 as f32)).collect();
                let cut = match self.cfg.mode { Mode::Pinned => None, Mode::Window => gfx::stencil(w, h, &all, 8.0 * s), Mode::Desktop => gfx::stencil(w, h, &cards, self.th.radius * s) };
                let i: Id = match cut {
                    Some(c) => { let i: Id = msg_send![class!(NSImage), alloc]; let i: Id = msg_send![i, initWithCGImage: c.0 as *mut gfx::CGImage, size: os::Extent { w: f.w(), h: f.h() }]; msg_send![i, autorelease] }
                    None => NIL,
                };
                let _: () = msg_send![self.glass, setMaskImage: i];
            }
            if self.cfg.mode == Mode::Window { let _: () = msg_send![self.win_id, invalidateShadow]; }
        });
        self.shape = want;
    }
    fn render(&mut self, w: i32, h: i32, s: f32) {
        if self.g.begin(w, h, s).is_err() { return; }
        self.paint(h as f32 / s);
        self.g.end();
    }
    /// The window's size in pixels, pixels per dock unit, and pixels per point.
    fn sizes(&self) -> (i32, i32, f32, f64) {
        let (f, back) = (frame(self.win_id), backing(self.win_id));
        let (w, h) = ((f.w() * back).round() as i32, (f.h() * back).round() as i32);
        (w, h, w as f32 / self.lw(), back)
    }
    fn draw(&mut self) {
        if self.win_id.is_null() { return; }
        let (w, h, s, back) = self.sizes();
        if w <= 0 || h <= 0 { return; }
        self.anim = self.t0.elapsed().as_secs_f32();
        self.render(w, h, s);
        show_picture(self.view_id, &self.g, back);
        self.backdrop();
        // Moving pictures get their own timer, which runs only while one is on screen.
        let want = self.should_animate();
        // Slow drifts and fades need five frames a second; only falling rain and snow get twelve.
        let ms = if !want { 0 } else if self.cfg.has(widgets::WEATHER) && widgets::weather::quick(self) { 80 } else { 200 };
        if ms != self.anim_ms { self.anim_ms = ms; stop_timer(&mut self.anim_timer); if ms > 0 { self.anim_timer = timer(ms as f64 / 1000.0, sel!(anim:)); } }
    }
    /// Animation runs only while somebody can see it and nothing else is going on.
    fn should_animate(&self) -> bool {
        self.cfg.anim && !self.covered && !self.away && !self.settings && !self.arrange && !self.snap && !self.sizing && !os::low_power()
            && self.cfg.layout.iter().any(|e| (KINDS[e.0].animated)(self))
    }
    /// True when nobody can see the dock: other windows or a full-screen app cover it, or the screen is locked or off.
    fn unseen(&self) -> bool { let s: usize = unsafe { msg_send![self.win_id, occlusionState] }; s & 2 == 0 }
    /// An animation frame: only the cards with something moving are redrawn, over the last full frame.
    fn draw_moving(&mut self) {
        if !self.should_animate() { self.anim_ms = 0; stop_timer(&mut self.anim_timer); return; }
        let (w, h, s, back) = self.sizes();
        if w <= 0 || h <= 0 { return; }
        if self.settings || self.arrange || self.drag.is_some() || !self.g.begin_over(w, h, s) { return self.draw(); }
        self.anim = self.t0.elapsed().as_secs_f32();
        self.paint_moving(h as f32 / s);
        self.g.end();
        show_picture(self.view_id, &self.g, back);
    }
    /// 1.0, 1.15 or 1.3: the "Size" setting, which scales everything.
    fn zoom(&self) -> f32 { [1.0, 1.15, 1.3][self.cfg.zoom.min(2)] }
    /// A widget's own setting, kept as text in the settings file. Use keys that start with the widget's id.
    pub fn kv(&self, key: &str) -> Option<&str> { self.cfg.kv.get(key).map(String::as_str) }
    pub fn set_kv(&mut self, key: &str, val: &str) { self.cfg.kv.insert(key.to_string(), val.to_string()); self.cfg.save(); }
    pub fn del_kv(&mut self, key: &str) { self.cfg.kv.remove(key); self.cfg.save(); }
    /// Fetches a web address in the background. The widget's `data` function gets `tag` and the reply, on the main thread.
    pub fn fetch(&self, kind: usize, tag: u32, url: &str) { self.fetch_with(kind, tag, url, &[], net::AGENT) }
    /// The same with extra request headers and the name the program gives the server.
    pub fn fetch_with(&self, kind: usize, tag: u32, url: &str, headers: &[(&str, &str)], agent: &str) {
        if self.demo || self.win_id.is_null() { return; }
        let (h, url, agent) = (self.win_id as isize, url.to_string(), agent.to_string());
        let headers: Vec<(String, String)> = headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        std::thread::spawn(move || {
            let hs: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            Poster(h).send(kind, tag, net::get_as(&url, &hs, &agent));
        });
    }
    /// The window, for the pop-ups.
    pub fn hwnd(&self) -> Id { self.win_id }
    /// For a widget's own background work: hand `poster()` to a thread, and what it sends arrives in the widget's `data`.
    pub fn poster(&self) -> Poster { Poster(if self.demo { 0 } else { self.win_id as isize }) }
    /// A searchable list near the pointer; returns the chosen row.
    pub fn pick(&mut self, title: &str, items: &[picker::Choice]) -> Option<usize> { picker::set_style(&self.th, &self.cfg.font(), i18n::rtl()); let r = picker::pick(self.win_id, title, items); self.mouse = (-1.0, -1.0); self.hover = None; r }
    /// A box to type text in; None when cancelled.
    pub fn prompt(&mut self, title: &str, text: &str, multiline: bool) -> Option<String> { picker::set_style(&self.th, &self.cfg.font(), i18n::rtl()); let r = picker::prompt(self.win_id, title, text, multiline); self.mouse = (-1.0, -1.0); self.hover = None; r }
    /// Redraws the dock now. Widgets call it after something they show has changed.
    pub fn redraw(&mut self) { self.draw() }
    fn tick(&mut self) {
        self.clock();
        self.alerts();
        self.ticks += 1;
        // Once for each version: a new one needs the permission anew, as it isn't signed with an Apple account.
        if self.ticks >= 3 && self.asks && self.cfg.mode == Mode::Pinned && self.makes_room() && !mover::allowed() && self.kv("mac.asked") != Some(VERSION) {
            // Not from here: the clock would stand still for as long as the question is open.
            self.set_kv("mac.asked", VERSION);
            unsafe { let _: () = msg_send![target(|_| {}), performSelector: sel!(askRoom:), withObject: NIL, afterDelay: 0.0f64]; }
        }
        if self.note.as_ref().is_some_and(|n| n.1.elapsed().as_secs() >= 5) { self.note = None; }
        // A detected location is refreshed every few hours, in case the Mac has travelled.
        if self.cfg.locate && !self.loc_busy && self.loc_at.is_none_or(|t| t.elapsed().as_secs() > 3 * 3600) { self.locate(); }
        if self.loc_busy && self.loc_at.is_some_and(|t| t.elapsed().as_secs() > 90) { self.located(Err(NO_PLACE.into())); }
        // Widgets keep time even under a full-screen app, so a timer still rings; only sampling and drawing stop.
        for kind in self.cfg.layout.iter().map(|e| e.0).collect::<Vec<_>>() { (KINDS[kind].tick)(self); }
        self.away = self.unseen();
        self.covered = self.away && self.cfg.mode != Mode::Desktop;
        if self.covered { return; }
        if self.ticks % 3 == 0 { self.look_again(); }
        let hold = self.over_list() || self.confirm.is_some();
        self.d.tick(hold, self.cfg.has(widgets::APPS));
        self.draw();
    }
    /// The Mac's theme may have changed, or the Dock and menu bar may have moved.
    fn look_again(&mut self) {
        self.win = (sys::windows_light(), sys::windows_contrast());
        if self.grip.is_some() || self.cfg.mode == Mode::Window { return; }
        let all = screens();
        if all.get(self.monitor_index(all.len())).is_some_and(|s| s.work != self.shown_on) { self.place(); }
    }
    fn over_list(&self) -> bool {
        let (x, y) = self.mouse;
        let l = self.list;
        !self.settings && !self.arrange && self.cfg.layout.iter().any(|e| e.0 == widgets::APPS && (e.1 != Size::S && self.cols() > 1)) && x >= self.g.mx(l.0, l.2) && x < self.g.mx(l.0, l.2) + l.2 && y >= l.1 && y < l.1 + l.3
    }
    fn hit(&self, x: f32, y: f32) -> Option<Act> { self.zones.iter().rev().find(|z| x >= z.0 && x < z.0 + z.2 && y >= z.1 && y < z.1 + z.3).map(|z| z.4.clone()) }
    fn set_mode(&mut self, m: Mode) {
        if m == Mode::Window && self.cfg.mode != m {
            let r = frame(self.win_id);
            self.cfg.x = (if self.cfg.right { r.left - r.w() / 4.0 } else { r.left + r.w() / 4.0 }) as i32;
            self.cfg.y = r.top as i32 + 40;
        }
        self.cfg.mode = m;
        self.covered = false;
        self.cfg.save();
        self.place();
    }
    fn act(&mut self, a: Act) {
        trail(format!("{a:?}"));
        let mut place = false;
        match a {
            Act::Menu => return self.menu(),
            Act::Settings => { self.settings = !self.settings; self.arrange = false; self.page_scroll = 0.0; self.auto = sys::autostart(); place = self.cols() == 1; }
            Act::Sort(m) => { self.d.by_mem = m; self.cfg.by_mem = m; self.d.sort(); self.scroll = 0.0; }
            Act::Ask(n) => self.confirm = Some(n),
            Act::Cancel => self.confirm = None,
            Act::Kill(n) => {
                self.confirm = None;
                if let Err(e) = self.d.end(&n) { self.note = Some((tf("{0} not ended. {1}.", &[n.trim_end_matches(".exe"), t(&e)]), Instant::now())); }
                std::thread::sleep(std::time::Duration::from_millis(120));
                self.d.read_procs(true);
            }
            Act::PublicIp => if !self.ip_busy && self.public_ip.take().is_none() {
                self.ip_busy = true;
                std::thread::spawn(|| post(Mail::Ip(sys::public_ip())));
            },
            Act::Mode(m) => return self.set_mode(m),
            Act::Look(l) => { self.cfg.look = l; self.backdrop(); }
            Act::Tint(t) => self.cfg.tint = t,
            Act::Edge(r) => { self.cfg.right = r; place = true; }
            Act::Monitor => { let n = screens().len(); self.cfg.monitor = ((self.monitor_index(n) + 1) % n.max(1)) as i32; self.cfg.x = i32::MIN; place = true; }
            Act::Widget(k) => {
                // A hidden widget remembers its size for when it comes back.
                let key = format!("size.{}", KINDS[k].id);
                if let Some(i) = self.cfg.layout.iter().position(|e| e.0 == k) {
                    let (_, size) = self.cfg.layout.remove(i);
                    self.cfg.kv.insert(key, match size { Size::S => "s", Size::M => "m", Size::L => "l" }.into());
                } else {
                    let size = match self.cfg.kv.get(&key).map(String::as_str) { Some("s") => Size::S, Some("l") => Size::L, Some(_) => Size::M, None => if [widgets::MEM, widgets::GPU, widgets::BATTERY].contains(&k) { Size::S } else { Size::M } };
                    // Prayer times go to the top; everything else is added at the end.
                    if k == widgets::PRAYER { self.cfg.layout.insert(0, (k, size)) } else { self.cfg.layout.push((k, size)) }
                    // Prayer times need a place. The first time they're turned on, ask Windows for the location once;
                    // if that's refused, New York City is used until the user picks a city.
                    if k == widgets::PRAYER && !self.cfg.asked {
                        self.cfg.asked = true;
                        self.cfg.locate = true;
                        self.loc_first = true;
                        self.locate();
                    }
                    if k == widgets::GPU && self.d.gpu.is_none() { self.d.gpu = data::init_gpu(); }
                }
            }
            Act::Arrange => { self.arrange = !self.arrange; self.drag = None; if self.settings { self.settings = false; self.page_scroll = 0.0; place = self.cols() == 1; } }
            Act::Drag(_) | Act::Resize(..) => {} // handled where the mouse button goes down
            Act::Order(i) => {
                let items: Vec<_> = (0..self.cfg.layout.len()).map(|k| (tf("Position {0}", &[&n(&(k + 1).to_string())]), k == i)).collect();
                if let Some(to) = self.popup(&items).checked_sub(1) { if i < self.cfg.layout.len() { let e = self.cfg.layout.remove(i); self.cfg.layout.insert(to.min(self.cfg.layout.len()), e); } }
            }
            Act::W(kind, code) => { (KINDS[kind].click)(self, code); self.cfg.save(); return self.draw(); }
            Act::Cols => {
                let items: Vec<_> = (1..=4).map(|k| (if k == 1 { tf("{0} column", &[&n("1")]) } else { tf("{0} columns", &[&n(&k.to_string())]) }, k == self.cols())).collect();
                if let Some(k) = self.popup(&items).checked_sub(1) { self.cfg.cols = k + 1; place = true; }
            }
            Act::Theme(i) => self.cfg.theme = i,
            Act::Style(i) => self.cfg.style = i,
            Act::Zoom(i) => { self.cfg.zoom = i; place = true; }
            Act::Anim => self.cfg.anim = !self.cfg.anim,
            Act::Numerals => self.cfg.numerals = 1 - self.cfg.numerals.min(1),
            Act::Lang => {
                let items: Vec<_> = i18n::LANGS.iter().map(|l| (l.1.to_string(), l.0 == self.cfg.lang)).collect();
                if let Some(i) = self.popup(&items).checked_sub(1) { self.cfg.lang = i18n::LANGS[i].0.into(); i18n::set(&self.cfg.lang, self.cfg.numerals == 1); self.clock(); }
            }
            Act::City | Act::Method | Act::School => { self.choose(&a); self.clock(); }
            Act::Country => { self.choose_country(); self.clock(); }
            Act::Locate(on) => { self.cfg.locate = on; self.cfg.asked = true; self.loc_err = None; if on { self.locate() } }
            Act::Font => { fonts::choose(self); self.tg = None; } // notifications pick up a newly downloaded font
            Act::ClockCol(i) => self.cfg.clock_col = i,
            Act::DateCol(i) => self.cfg.date_col = i,
            Act::Accent(i) => self.cfg.accent = i,
            Act::H24 => self.cfg.h24 = !self.cfg.h24,
            Act::Secs => self.cfg.secs = !self.cfg.secs,
            Act::ResetSettings => {
                let words = format!("{}\n\n{}", t("Reset every Sidebar Dock setting, including your location, to how it was on first install?"), t("Your notes and to-do list are kept."));
                if ask(t("Reset settings"), &words, &[t("OK"), t("Cancel")]) == 0 {
                    // What the user wrote is not a setting: notes and tasks come through a reset.
                    let kept: Vec<(String, String)> = self.cfg.kv.iter().filter(|(k, _)| k.starts_with("notes.") || k.starts_with("todo.")).map(|(k, v)| (k.clone(), v.clone())).collect();
                    sys::reset_settings();
                    let pos = (self.cfg.mode, self.cfg.right, self.cfg.monitor);
                    self.cfg = Cfg::load();
                    (self.cfg.mode, self.cfg.right, self.cfg.monitor) = pos; // keep the dock where it is
                    self.cfg.kv.extend(kept);
                    self.loc_err = None;
                    self.ws = Default::default();
                    let _ = self.g.load_fonts(&sys::font_files());
                    i18n::set(&self.cfg.lang, self.cfg.numerals == 1);
                    self.clock();
                    place = true;
                }
            },
            Act::Relocate => self.locate(),
            Act::LocSettings => open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_LocationServices"),
            Act::Adjust(i, d) => { self.cfg.adjust[i] = (self.cfg.adjust[i] + d).clamp(-30, 30); self.clock(); }
            Act::ResetAdjust => { self.cfg.adjust = [0; 6]; self.clock(); }
            Act::Hijri(n) => self.cfg.hijri = (self.cfg.hijri + n).clamp(-2, 2),
            Act::Azan => self.cfg.azan = !self.cfg.azan,
            Act::Alert(i) => self.cfg.alert[i] = !self.cfg.alert[i],
            Act::Sound => self.cfg.sound = !self.cfg.sound,
            Act::TestNote => {
                let next = (0..6).find(|&i| i != 1 && self.prayers[i] > self.now).unwrap_or(0);
                self.prayer_note(next, true);
            }
            Act::Low => self.cfg.low = !self.cfg.low,
            Act::Auto => { sys::set_autostart(!self.auto); self.auto = sys::autostart(); }
            Act::Install => match sys::install() {
                Ok(p) => { self.cfg.save(); relaunch(&p); return self.quit(); }
                Err(e) => { ask("Sidebar Dock", &e, &[t("OK")]); }
            },
            Act::Uninstall => {
                let words = t("Remove Sidebar Dock from this PC?\n\nYour settings are kept, so reinstalling brings them back. To delete them too, click Reset settings first.");
                let (title, rest) = words.split_once("\n\n").unwrap_or((words, ""));
                if ask(title, rest, &[t("Uninstall"), t("Cancel")]) == 0 { sys::uninstall(); return self.quit(); }
            }
            Act::Profile(i) => if let Some(n) = crate::ui::contributors().get(i) { open_url(&format!("https://github.com/{n}")) },
            Act::Repo => open_url("https://github.com/SaqibZafar/sidebar-dock"),
            Act::Quit => return self.quit(),
            Act::Room => {
                let on = self.makes_room();
                if on && !mover::allowed() { self.ask_room(); } else { self.set_kv("mac.room", if on { "0" } else { "1" }); if !on && !mover::allowed() { self.ask_room(); } }
                place = true;
            }
        }
        self.cfg.save();
        if place { self.place() } else { self.draw() }
    }
    /// A plain drop-down menu at the pointer: (label, ticked) rows, an empty label for a dividing line. Returns the row number from 1, or 0.
    pub fn popup(&self, items: &[(String, bool)]) -> usize { menu(items) }
    /// Drop-down list for city, school or method. Sunni and Shia choices are kept apart by a line.
    fn choose(&mut self, what: &Act) {
        let c = &self.cfg;
        let (names, now, split): (Vec<&str>, usize, usize) = match what {
            Act::City => return self.choose_city(),
            Act::School => (prayer::SCHOOLS.to_vec(), c.school, prayer::JAFARI),
            _ => (prayer::METHODS.iter().map(|x| x.0).collect(), c.method, prayer::SHIA),
        };
        let mut items = vec![];
        let mut ids = vec![];
        for (i, n) in names.iter().enumerate() {
            if i == split { items.push((String::new(), false)); ids.push(None); }
            items.push((n.to_string(), i == now)); ids.push(Some(i));
        }
        let Some(Some(i)) = self.popup(&items).checked_sub(1).and_then(|r| ids.get(r).copied()) else { return };
        let (rm, rs) = prayer::regional(&sys::country());
        let sunni_method = if rm < prayer::SHIA { rm } else { 1 };
        let sunni_school = if rs != prayer::JAFARI { rs } else { 1 };
        let c = &mut self.cfg;
        match what {
            // A Shia school needs a Shia method and the other way round, so one follows the other.
            Act::School => {
                c.school = i;
                if i == prayer::JAFARI && c.method < prayer::SHIA { c.method = prayer::SHIA + 1; }
                if i != prayer::JAFARI && c.method >= prayer::SHIA { c.method = sunni_method; }
            }
            _ => {
                c.method = i;
                if i >= prayer::SHIA { c.school = prayer::JAFARI } else if c.school == prayer::JAFARI { c.school = sunni_school }
            }
        }
    }
    fn choose_country(&mut self) {
        let cur = places::country_index(&self.cfg.cc);
        let home = places::country_index(&sys::country());
        // The current country and the one the Mac is set to come first; then every country by name.
        let mut ids: Vec<usize> = [cur, home.filter(|h| Some(*h) != cur)].into_iter().flatten().collect();
        let mut rest: Vec<usize> = (0..places::countries().count()).filter(|i| !ids.contains(i)).collect();
        rest.sort_by_key(|&i| places::country(i).1.to_lowercase());
        ids.extend(rest);
        let items: Vec<_> = ids.iter().map(|&i| picker::Choice { label: places::country(i).1.into(), hint: String::new(), on: Some(i) == cur }).collect();
        let Some(&k) = self.pick(t("Country"), &items).and_then(|r| ids.get(r)) else { return };
        let code = places::country(k).0;
        if !code.eq_ignore_ascii_case(&self.cfg.cc) { if let Some(t) = places::in_country(code).first() { self.cfg.set_city(t); } }
    }
    fn choose_city(&mut self) {
        let list = places::in_country(&self.cfg.cc);
        if list.is_empty() { return self.choose_country(); }
        // Largest cities first, as the list is stored; typing in the box finds any of them.
        let items: Vec<_> = list.iter().map(|c| picker::Choice { label: c.name.into(), hint: String::new(), on: c.name == self.cfg.place }).collect();
        if let Some(c) = self.pick(t("City"), &items).and_then(|i| list.get(i)) { self.cfg.set_city(c); }
    }
    fn menu(&mut self) {
        let m = self.cfg.mode;
        let mut items = vec![(t("Pinned to screen edge").into(), m == Mode::Pinned), (t("On desktop").into(), m == Mode::Desktop), (t("Floating window").into(), m == Mode::Window), (String::new(), false),
            (t("Arrange widgets").into(), self.arrange), (t("Settings").into(), false), (t("Quit Sidebar Dock").into(), false)];
        if m == Mode::Pinned { items.extend([(String::new(), false), (self.word(words::ROOM).into(), self.makes_room() && mover::allowed())]); }
        match self.popup(&items) {
            1 => self.set_mode(Mode::Pinned),
            2 => self.set_mode(Mode::Desktop),
            3 => self.set_mode(Mode::Window),
            5 => self.act(Act::Arrange),
            6 => if !self.settings { self.act(Act::Settings) },
            7 => self.act(Act::Quit),
            9 => self.act(Act::Room),
            _ => {}
        }
    }
    /// Takes in what the background threads have sent. True when there was something.
    fn read_mail(&mut self) -> bool {
        let mut any = false;
        while let Some(m) = MAIL.lock().ok().and_then(|mut q| q.pop_front()) {
            any = true;
            match m {
                Mail::Full(on) => self.hide(on),
                Mail::Quit => { self.quit(); return false; }
                Mail::Ip(ip) => { self.public_ip = ip; self.ip_busy = false; if self.public_ip.is_none() { self.note = Some((t("Could not look up the public IP.").into(), Instant::now())); } }
                Mail::Icon(name, pixels, px) => { let i = self.g.bitmap(&pixels, px as u32); self.names.insert(name.to_lowercase(), (name, i)); }
                Mail::Data(kind, _, r) if kind == fonts::KIND => { fonts::arrived(self, r); self.tg = None; self.cfg.save(); }
                Mail::Data(kind, tag, r) => if kind < KINDS.len() { (KINDS[kind].data)(self, tag, r); },
            }
        }
        any
    }
    /// Asks macOS where the Mac is. The first time, macOS asks the user. The position stays on this Mac.
    fn locate(&mut self) {
        if self.loc_busy || self.win_id.is_null() { return; }
        self.loc_busy = true;
        self.loc_at = Some(Instant::now());
        pool(|| unsafe {
            if self.loc.is_null() {
                let l: Id = msg_send![class!(CLLocationManager), new];
                let _: () = msg_send![l, setDelegate: target(|_| {})];
                let _: () = msg_send![l, setDesiredAccuracy: 3000.0f64];
                self.loc = l;
            }
            let st: i32 = msg_send![self.loc, authorizationStatus];
            if st == 0 { let _: () = msg_send![self.loc, requestWhenInUseAuthorization]; }
            let _: () = msg_send![self.loc, startUpdatingLocation];
        });
    }
    fn located(&mut self, r: Result<(f64, f64), String>) {
        if !self.loc_busy { return; }
        self.loc_busy = false;
        unsafe { let _: () = msg_send![self.loc, stopUpdatingLocation]; }
        match r {
            Ok((lat, lon)) => {
                self.loc_err = None;
                if let Some(c) = places::nearest(lat, lon) { self.cfg.place = c.name.into(); self.cfg.cc = places::country(c.country).0.into(); }
                (self.cfg.lat, self.cfg.lon) = (lat, lon);
                self.cfg.save();
                self.clock();
            }
            Err(_) if self.loc_first => {
                // Location refused the first time: fall back to New York City and say how to change it.
                self.cfg.locate = false;
                let f = sys::FALLBACK;
                (self.cfg.place, self.cfg.cc, self.cfg.lat, self.cfg.lon) = (f.0.into(), f.1.into(), f.2, f.3);
                self.cfg.save();
                self.clock();
                self.notify(Note { title: t("Showing New York City").into(), body: t("Location is off. Pick your city in settings.").into(), icon: '\u{E707}', accent: sys::ACCENTS[self.cfg.accent].1 });
            }
            Err(e) => self.loc_err = Some(e),
        }
        self.loc_first = false;
        self.draw();
    }
    /// While dragging: is the pointer at an outer edge of the desktop?
    fn edge_at(&self) -> Option<(i32, bool)> {
        let (x, y) = pointer();
        let all = screens();
        let i = all.iter().position(|s| s.all.has(x.min(s.all.right - 1.0), y) && x <= s.all.right && x >= s.all.left)?;
        let r = all[i].all;
        let free = |x: f64| !all.iter().any(|s| s.all.has(x, y));
        if x - r.left < 40.0 && free(r.left - 1.0) { Some((i as i32, false)) } else if r.right - x < 40.0 && free(r.right + 1.0) { Some((i as i32, true)) } else { None }
    }
    fn quit(&mut self) {
        unsafe {
            let _: () = msg_send![self.win_id, orderOut: NIL];
            mover::leave();
            let _: () = msg_send![app(), terminate: NIL];
        }
    }

    // ---- mouse ----
    fn mouse(&mut self, m: Mouse, e: Id) {
        let zoom = self.zoom();
        let (px, py) = at(self.win_id, e);
        let (x, y) = (px as f32 / zoom, py as f32 / zoom);
        match m {
            Mouse::Move | Mouse::Enter => {
                if (x, y) == self.mouse { return; }
                self.mouse = (x, y);
                self.hover = self.hit(x, y);
                self.point(x, y);
                self.draw();
            }
            Mouse::Exit => if self.drag.is_none() && self.grip.is_none() { self.mouse = (-1.0, -1.0); self.hover = None; self.cursor = Pointer::Arrow; set_cursor(Pointer::Arrow); self.draw(); },
            Mouse::Down => {
                // Control and click is a right-click on a Mac.
                let f: usize = unsafe { msg_send![e, modifierFlags] };
                if f & 1 << 18 != 0 { return self.mouse(Mouse::Right, e); }
                self.mouse = (x, y);
                if let Some(g) = self.grip_at(x, y) { self.grip = Some(g); return; }
                match self.hit(x, y) {
                    Some(Act::Drag(i)) | Some(Act::Resize(i, _)) => if let Some(&(_, r, _)) = self.placed.iter().find(|p| p.0 == i) {
                        let resize = match self.hit(x, y) { Some(Act::Resize(_, k)) => k, _ => 0 };
                        let left = self.g.mx(r.x, r.w);
                        let side = if x > left + r.w / 2.0 { 1.0 } else { -1.0 };
                        trail(format!("pick up widget {i} ({}), resize {resize}", self.cfg.layout.get(i).map_or("?", |e| KINDS[e.0].id)));
                        self.drag = Some(Drag { i, resize, side, from: (x, y), grab: (x - left, y - r.y), was: r, moved: false, over: None });
                    },
                    Some(z) => self.act(z),
                    None => if self.confirm.take().is_some() { self.draw(); },
                }
            }
            Mouse::Drag => {
                if self.grip.is_some() { return self.pull(); }
                if (x, y) == self.mouse { return; }
                self.mouse = (x, y);
                if self.drag.is_some() { self.dragging(); }
            }
            Mouse::Up => {
                if let Some(g) = self.grip.take() { return self.let_go(g); }
                if let Some(d) = self.drag.take() {
                    // A click on a card's empty part, without moving, is not a drag: it closes an open question, as elsewhere.
                    if !d.moved { self.confirm = None; }
                    trail(format!("let go: {}", self.cfg.layout.iter().map(|e| format!("{}:{:?}", KINDS[e.0].id, e.1)).collect::<Vec<_>>().join(",")));
                    self.cfg.save();
                    self.hover = self.hit(x, y);
                    self.draw();
                }
            }
            // A right-click on a widget offers its sizes, moving it to the top and hiding it; elsewhere, the dock's menu.
            Mouse::Right => match self.hit(x, y) {
                Some(Act::Drag(i)) | Some(Act::Resize(i, _)) | Some(Act::Order(i)) if !self.settings => self.card_menu(i),
                _ => self.menu(),
            },
            Mouse::Wheel => {
                let d = picker::wheel(e, 20.0) / zoom;
                if d == 0.0 { return; }
                if self.over_list() { self.scroll -= d } else { self.page_scroll = (self.page_scroll - d).clamp(0.0, self.page_max) }
                self.hover = self.hit(self.mouse.0, self.mouse.1);
                self.draw();
            }
        }
    }
    /// What holding the button here would take hold of: an edge, the header, or nothing. The bar's inner edge resizes it;
    /// a floating window resizes from either side and the bottom.
    fn grip_at(&self, x: f32, y: f32) -> Option<Grip> {
        let (was, free) = (frame(self.win_id), self.cfg.mode == Mode::Window);
        if free && was.h() as f32 / self.zoom() - y < 7.0 { return Some(Grip::Bottom(was)); }
        if !self.settings && self.drag.is_none() {
            if x < 6.0 && (free || self.cfg.right) { return Some(Grip::Left(was)); }
            if x > self.lw() - 6.0 && (free || !self.cfg.right) { return Some(Grip::Right(was)); }
        }
        (y < self.head() && self.hit(x, y).is_none()).then(|| Grip::Move { from: pointer(), was, moving: false })
    }
    /// Shows the pointer that says what a press here does.
    fn point(&mut self, x: f32, y: f32) {
        let p = match self.grip_at(x, y) {
            Some(Grip::Left(_) | Grip::Right(_)) => Pointer::Wide,
            Some(Grip::Bottom(_)) => Pointer::Tall,
            Some(Grip::Move { .. }) => Pointer::Arrow,
            None => match self.hover {
                Some(Act::Resize(_, ui::WIDTH)) => Pointer::Wide,
                Some(Act::Resize(_, ui::HEIGHT)) => Pointer::Tall,
                Some(Act::Resize(i, _)) => {
                    // The bottom-right corner (on screen) drags along one diagonal, the bottom-left along the other.
                    let right = self.placed.iter().find(|p| p.0 == i).is_some_and(|p| x > self.g.mx(p.1.x, p.1.w) + p.1.w / 2.0);
                    if right { Pointer::Falling } else { Pointer::Rising }
                }
                Some(Act::Drag(_)) => if self.arrange { Pointer::Move } else { Pointer::Arrow },
                Some(_) => Pointer::Hand,
                None => Pointer::Arrow,
            },
        };
        if p != self.cursor || p != Pointer::Arrow { self.cursor = p; set_cursor(p); }
    }
    /// The mouse moved with the header or an edge held.
    fn pull(&mut self) {
        let (px, py) = pointer();
        let zoom = self.zoom() as f64;
        match self.grip {
            Some(Grip::Move { from, was, moving }) => {
                if !moving && (px - from.0).hypot(py - from.1) < 4.0 { return; }
                let mut r = Area { left: was.left + px - from.0, top: was.top + py - from.1, right: was.right + px - from.0, bottom: was.bottom + py - from.1 };
                if !moving {
                    self.grip = Some(Grip::Move { from, was, moving: true });
                    if self.cfg.mode != Mode::Window {
                        // Pulled off the edge, or off the desktop: from here on it floats.
                        self.cfg.mode = Mode::Window;
                        mover::set(None);
                        unsafe { let _: () = msg_send![self.win_id, setLevel: LEVEL_FLOAT]; let _: () = msg_send![self.win_id, setHasShadow: Bool::YES]; }
                    }
                }
                r.bottom = r.top + self.cfg.h as f64 * zoom;
                let resized = !moving;
                set_frame(self.win_id, r);
                let snap = self.snap;
                self.snap_to = self.edge_at();
                self.snap = self.snap_to.is_some();
                if resized || snap != self.snap { self.draw(); }
            }
            // Dragging a side edge snaps to one, two, three or four columns.
            Some(g @ (Grip::Left(was) | Grip::Right(was))) => {
                let left = matches!(g, Grip::Left(_));
                let w = (if left { was.right - px } else { px - was.left } / zoom) as f32;
                let cols = (1..=4usize).min_by(|x, y| (bar_w(*x) - w).abs().total_cmp(&(bar_w(*y) - w).abs())).unwrap_or(2);
                self.sizing = true;
                if self.cfg.cols == cols { return; }
                trail(format!("bar width: {cols} columns"));
                self.cfg.cols = cols;
                let w = (self.lw() as f64 * zoom).round();
                set_frame(self.win_id, if left { Area { left: was.right - w, ..was } } else { Area { right: was.left + w, ..was } });
                self.draw();
            }
            Some(Grip::Bottom(was)) => {
                self.sizing = true;
                set_frame(self.win_id, Area { bottom: py.max(was.top + 300.0 * zoom), ..was });
                self.draw();
            }
            None => {}
        }
    }
    fn let_go(&mut self, g: Grip) {
        self.snap = false;
        let sized = std::mem::replace(&mut self.sizing, false);
        if let Some((i, right)) = self.snap_to.take() { self.cfg.monitor = i; self.cfg.right = right; return self.set_mode(Mode::Pinned); }
        if matches!(g, Grip::Move { moving: false, .. }) { return; }
        if self.cfg.mode == Mode::Window {
            let r = frame(self.win_id);
            (self.cfg.x, self.cfg.y, self.cfg.h) = (r.left.round() as i32, r.top.round() as i32, (r.h() / self.zoom() as f64).round() as i32);
        }
        self.cfg.save();
        if sized { self.place() } else { self.draw() }
    }
}
/// The same words as on Windows, so they are already translated.
const NO_PLACE: &str = "Windows could not find this PC's location.";

impl App {
    /// The right-click menu of a widget in arrange mode.
    fn card_menu(&mut self, i: usize) {
        let Some(&(kind, size)) = self.cfg.layout.get(i) else { return };
        let one = self.cols() == 1;
        let mut items = vec![(t(KINDS[kind].name).to_string(), false), (String::new(), false)];
        if !one { items.extend([(t("Small").to_string(), size == Size::S), (t("Medium").to_string(), size == Size::M), (t("Large").to_string(), size == Size::L), (String::new(), false)]); }
        let base = items.len();
        items.extend([(t("Move to top").to_string(), false), (t("Hide").to_string(), false), (String::new(), false), (t("Arrange widgets").to_string(), self.arrange), (t("Settings").to_string(), false)]);
        match self.popup(&items) {
            3 if !one => self.cfg.layout[i].1 = Size::S,
            4 if !one => self.cfg.layout[i].1 = Size::M,
            5 if !one => self.cfg.layout[i].1 = Size::L,
            r if r == base + 1 => { let e = self.cfg.layout.remove(i); self.cfg.layout.insert(0, e); }
            r if r == base + 2 => return self.act(Act::Widget(kind)),
            r if r == base + 4 => return self.act(Act::Arrange),
            r if r == base + 5 => return self.act(Act::Settings),
            _ => return,
        }
        self.cfg.save();
        self.draw();
    }
    /// The place in the order that would put widget `i` under the pointer (window coordinates), trying each in turn.
    fn slot_at(&mut self, i: usize, mx: f32, my: f32) -> Option<usize> {
        let (top, room) = (self.head() - self.page_scroll, self.view.1 - self.head() - 2.0);
        let saved = self.cfg.layout.clone();
        let mut found = None;
        for j in 0..saved.len() {
            if j == i { continue; }
            let mut l = saved.clone();
            let e = l.remove(i);
            l.insert(j, e);
            self.cfg.layout = l;
            let (placed, _) = self.layout(room);
            if placed.iter().find(|p| p.0 == j).is_some_and(|p| { let x = self.g.mx(p.1.x, p.1.w); mx >= x && mx < x + p.1.w && my >= p.1.y + top && my < p.1.y + top + p.1.h }) { found = Some(j); break; }
        }
        self.cfg.layout = saved;
        found
    }
    /// The pointer moved while a widget is held in arrange mode: reorder it, or change its size.
    fn dragging(&mut self) {
        let Some(mut d) = self.drag else { return };
        let (mx, my) = self.mouse;
        if !d.moved && (mx - d.from.0).hypot(my - d.from.1) > 4.0 { d.moved = true; }
        if d.moved && d.i < self.cfg.layout.len() {
            if d.resize != 0 {
                // Measured from where the edge was picked up, so the outline grows the way the pointer moves.
                let (tw, th) = (d.was.w + d.side * (mx - d.from.0), d.was.h + my - d.from.1);
                let (kind, now) = self.cfg.layout[d.i];
                self.cfg.layout[d.i].1 = ui::fit(now, d.resize, tw, th, |size, w| (KINDS[kind].height)(self, size, w));
            } else {
                // Change places with the widget under the pointer, once: it moves again only after the pointer has
                // left that widget, or the two would swap back and forth on every move.
                let under = self.placed.iter().find(|p| { let x = self.g.mx(p.1.x, p.1.w); p.0 != d.i && mx >= x && mx < x + p.1.w && my >= p.1.y && my < p.1.y + p.1.h }).map(|p| p.0);
                match under.and_then(|j| self.cfg.layout.get(j).map(|e| (j, e.0))) {
                    Some((j, kind)) if d.over != Some(kind) => {
                        let e = self.cfg.layout.remove(d.i);
                        self.cfg.layout.insert(j.min(self.cfg.layout.len()), e);
                        d.i = j.min(self.cfg.layout.len() - 1);
                        d.over = Some(kind);
                    }
                    Some(_) => {}
                    None => {
                        d.over = None;
                        // Over a gap, such as the free column beside a small card: the card goes to the place in the
                        // order where it would land under the pointer, if there is one.
                        if let Some(j) = self.slot_at(d.i, mx, my) { let e = self.cfg.layout.remove(d.i); self.cfg.layout.insert(j, e); d.i = j; }
                    }
                }
            }
        }
        self.drag = Some(d);
        self.draw();
    }
}

/// The dock. Everything that touches it runs on the main thread, one call inside another when a menu is open, exactly as
/// window messages do on Windows.
static APP: AtomicPtr<App> = AtomicPtr::new(std::ptr::null_mut());
fn with(f: impl FnOnce(&mut App)) { let p = APP.load(Ordering::Relaxed); if !p.is_null() { pool(|| f(unsafe { &mut *p })); } }

fn on_mouse_event(v: Id, m: Mouse, e: Id) {
    with(|a| {
        if v == a.view_id { return a.mouse(m, e); }
        if v != a.toast_view { return; }
        match m {
            Mouse::Enter | Mouse::Move => { if let Some(t) = a.toast.as_mut() { t.hover = true; } set_cursor(Pointer::Hand); }
            Mouse::Exit => { if let Some(t) = a.toast.as_mut() { t.hover = false; } set_cursor(Pointer::Arrow); }
            Mouse::Up | Mouse::Right => a.dismiss_toast(),
            _ => {}
        }
    });
}
/// The calls macOS makes into the program: timers, the menu bar icon, mail from threads, notices and the location.
fn callbacks(b: &mut objc2::runtime::ClassBuilder) {
    type F = extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject);
    type G = extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject, *mut AnyObject);
    extern "C-unwind" fn tick(_: *mut AnyObject, _: Sel, _: *mut AnyObject) { with(|a| a.tick()) }
    extern "C-unwind" fn anim(_: *mut AnyObject, _: Sel, _: *mut AnyObject) { with(|a| a.draw_moving()) }
    extern "C-unwind" fn toast(_: *mut AnyObject, _: Sel, _: *mut AnyObject) { with(|a| a.toast_frame()) }
    extern "C-unwind" fn tray(_: *mut AnyObject, _: Sel, _: *mut AnyObject) { with(|a| a.menu()) }
    extern "C-unwind" fn screens(_: *mut AnyObject, _: Sel, _: *mut AnyObject) { with(|a| { a.names.clear(); a.shape = None; a.place() }) }
    extern "C-unwind" fn theme(_: *mut AnyObject, _: Sel, _: *mut AnyObject) { with(|a| { a.win = (sys::windows_light(), sys::windows_contrast()); a.draw() }) }
    extern "C-unwind" fn seen(_: *mut AnyObject, _: Sel, _: *mut AnyObject) { with(|a| { let was = a.away; a.away = a.unseen(); if was && !a.away { a.covered = false; a.draw(); } }) }
    extern "C-unwind" fn leaving(_: *mut AnyObject, _: Sel, _: *mut AnyObject) { mover::leave() }
    extern "C-unwind" fn ask_room(_: *mut AnyObject, _: Sel, _: *mut AnyObject) { with(|a| a.ask_room()) }
    extern "C-unwind" fn mail(_: *mut AnyObject, _: Sel, _: *mut AnyObject) {
        with(|a| if a.read_mail() { a.draw(); })
    }
    extern "C-unwind" fn found(_: *mut AnyObject, _: Sel, _: *mut AnyObject, all: *mut AnyObject) {
        let c: Coord = unsafe { let l: Id = msg_send![all, lastObject]; if l.is_null() { return; } msg_send![l, coordinate] };
        with(|a| a.located(Ok((c.lat, c.lon))))
    }
    extern "C-unwind" fn lost(_: *mut AnyObject, _: Sel, _: *mut AnyObject, e: *mut AnyObject) {
        let code: isize = unsafe { msg_send![e, code] };
        // 0 is "not yet"; macOS keeps trying, and the dock gives up after a while. 1 is "not allowed", which is also
        // what it says while its question is still on screen.
        with(|a| { let st: i32 = unsafe { msg_send![a.loc, authorizationStatus] }; if code == 1 && st != 0 { a.located(Err("Location is off for this app in Windows.".into())) } })
    }
    extern "C-unwind" fn allowed(_: *mut AnyObject, _: Sel, l: *mut AnyObject) {
        let st: i32 = unsafe { msg_send![l, authorizationStatus] };
        with(|a| if a.loc_busy { if st == 1 || st == 2 { a.located(Err("Location is off for this app in Windows.".into())) } else if st > 2 { unsafe { let _: () = msg_send![l, startUpdatingLocation]; } } })
    }
    unsafe {
        for (s, f) in [(sel!(tick:), tick as F), (sel!(anim:), anim), (sel!(toast:), toast), (sel!(tray:), tray), (sel!(screens:), screens), (sel!(theme:), theme), (sel!(seen:), seen), (sel!(mail:), mail), (sel!(askRoom:), ask_room), (sel!(leaving:), leaving), (sel!(locationManagerDidChangeAuthorization:), allowed)] { b.add_method(s, f); }
        b.add_method(sel!(locationManager:didUpdateLocations:), found as G);
        b.add_method(sel!(locationManager:didFailWithError:), lost as G);
    }
}
#[repr(C)] #[derive(Clone, Copy)] struct Coord { lat: f64, lon: f64 }
unsafe impl objc2::encode::Encode for Coord { const ENCODING: objc2::encode::Encoding = objc2::encode::Encoding::Struct("CLLocationCoordinate2D", &[f64::ENCODING, f64::ENCODING]); }

/// `--shot out.bmp [pin|desk|window] [height] [minutes] [settings|-] [scale] [settings file] [seconds]` renders the dock
/// to a file without showing a window, from default settings and with a placeholder address.
fn shot(a: &[String]) -> Result<(), String> {
    let mut app = App::new()?;
    let g = |i: usize| a.get(i).map(String::as_str).unwrap_or("");
    app.demo = true;
    app.cfg = Cfg { look: if g(1) == "desk" { Look::Frosted } else { Look::Solid }, lang: "en".into(), place: "Lahore".into(), cc: "PK".into(), lat: 31.5204, lon: 74.3587, ..Cfg::default() };
    app.cfg.layout.insert(0, (widgets::PRAYER, Size::M));
    // A settings file can be given to try any layout, theme or language: only the lines in it are changed.
    if let Ok(text) = std::fs::read_to_string(g(6)) { app.cfg.apply(&text); }
    app.cfg.mode = match g(1) { "desk" => Mode::Desktop, "window" => Mode::Window, _ => Mode::Pinned };
    let h: i32 = g(2).parse().unwrap_or(1032);
    app.fake = g(3).parse().ok().filter(|m: &f64| *m >= 0.0);
    app.settings = g(4) == "settings";
    app.clock();
    let scale: f32 = g(5).parse().unwrap_or(1.0);
    for _ in 0..g(7).parse().unwrap_or(5) {
        app.d.tick(false, true);
        for kind in app.cfg.layout.iter().map(|e| e.0).collect::<Vec<_>>() { (KINDS[kind].tick)(&mut app); }
        app.d.ip = "192.168.1.10".into();
        let width = app.lw();
        app.render((width * scale) as i32, (h as f32 * scale) as i32, scale);
        std::thread::sleep(std::time::Duration::from_secs(1));
        app.read_mail();
    }
    let width = app.lw();
    app.render((width * scale) as i32, (h as f32 * scale) as i32, scale);
    let (w, h) = (app.g.w, app.g.h);
    let n = (w * h * 4) as usize;
    let mut f = Vec::with_capacity(n + 54);
    f.extend(b"BM");
    f.extend((n as u32 + 54).to_le_bytes());
    f.extend([0; 4]);
    f.extend(54u32.to_le_bytes());
    f.extend(40u32.to_le_bytes());
    f.extend(w.to_le_bytes());
    f.extend((-h).to_le_bytes());
    f.extend([1, 0, 32, 0]);
    f.extend([0; 24]);
    for y in 0..h { for x in 0..w {
        let p = app.g.pixel(x, y);
        let k = 255 - p[3] as u32;
        for (c, b) in [(p[0], 110u32), (p[1], 52), (p[2], 22)] { f.push((c as u32 + b * k / 255).min(255) as u8); }
        f.push(255);
    } }
    std::fs::write(g(0), f).map_err(|e| e.to_string())
}

/// The last things the user did, kept so a crash report can say what led to it. Nothing here leaves the Mac.
static TRAIL: std::sync::Mutex<VecDeque<String>> = std::sync::Mutex::new(VecDeque::new());
pub fn trail(s: String) {
    if let Ok(mut t) = TRAIL.lock() { if t.len() >= 30 { t.pop_front(); } t.push_back(s); }
}
/// Writes what went wrong to `.sidebardock/crash.txt`, beside the settings, so a crash can be found and fixed.
fn crash_report(what: &str) {
    let steps = TRAIL.try_lock().map(|t| t.iter().cloned().collect::<Vec<_>>().join("\n")).unwrap_or_default();
    let text = format!("Sidebar Dock {} stopped.\n{what}\n\nThe last things done before it stopped, oldest first:\n{steps}\n", env!("CARGO_PKG_VERSION"));
    let _ = std::fs::write(sys::file().with_file_name("crash.txt"), text);
}
/// The program stopped on a fault macOS raises: note it, then let macOS end the program as it would have.
extern "C" fn crashed(sig: i32, _: *mut libc::siginfo_t, ctx: *mut std::ffi::c_void) {
    extern "C" { fn _dyld_get_image_header(i: u32) -> *const std::ffi::c_void; }
    unsafe {
        libc::signal(sig, libc::SIG_DFL);
        #[cfg(target_arch = "x86_64")]
        let at = { let u = ctx as *const libc::ucontext_t; if u.is_null() || (*u).uc_mcontext.is_null() { 0 } else { (*(*u).uc_mcontext).__ss.__rip as usize } };
        #[cfg(not(target_arch = "x86_64"))]
        let at = { let _ = ctx; 0usize };
        // The address is given from the start of the program, so it can be matched to the code of this exact build. A
        // stop the program made itself has already been written down with its reason.
        if sig != libc::SIGABRT || !REPORTED.load(Ordering::Relaxed) { crash_report(&format!("Signal {sig} at program offset {:#x}", at.wrapping_sub(_dyld_get_image_header(0) as usize))); }
        libc::raise(sig);
    }
}
static REPORTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
extern "C" fn exception(e: Id) {
    let r: Id = unsafe { msg_send![e, reason] };
    crash_report(&format!("macOS error: {}", os::string(r)));
    REPORTED.store(true, Ordering::Relaxed);
}
fn catch_crashes() {
    std::panic::set_hook(Box::new(|p| { crash_report(&format!("Internal error: {p}")); REPORTED.store(true, Ordering::Relaxed); eprintln!("{p}"); }));
    unsafe {
        os::NSSetUncaughtExceptionHandler(Some(exception));
        for s in [libc::SIGSEGV, libc::SIGBUS, libc::SIGILL, libc::SIGABRT, libc::SIGFPE, libc::SIGTRAP] {
            let mut a: libc::sigaction = std::mem::zeroed();
            a.sa_sigaction = crashed as *const () as usize;
            a.sa_flags = libc::SA_SIGINFO;
            libc::sigaction(s, &a, std::ptr::null_mut());
        }
    }
}

/// Held for as long as the program runs, so a second copy knows about the first. Holds the first one's process id.
fn only_one(name: &str) -> Option<std::fs::File> {
    use std::os::fd::AsRawFd;
    let p = sys::file().with_file_name(name);
    if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
    let f = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&p).ok()?;
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 { return None; }
    let _ = f.set_len(0);
    let _ = std::io::Write::write_all(&mut &f, std::process::id().to_string().as_bytes());
    Some(f)
}
/// Closes the copy that is running, if it is this program, and waits for it to be gone.
fn close_other(lock: &str) {
    let Some(pid) = std::fs::read_to_string(sys::file().with_file_name(lock)).ok().and_then(|s| s.trim().parse::<i32>().ok()) else { return };
    if pid as u32 == std::process::id() || !data::path_of(pid as u32).ends_with("/SidebarDock") { return; }
    unsafe { libc::kill(pid, libc::SIGTERM); }
    for _ in 0..30 { std::thread::sleep(std::time::Duration::from_millis(100)); if unsafe { libc::kill(pid, 0) } != 0 { return; } }
    unsafe { libc::kill(pid, libc::SIGKILL); }
}
/// macOS, or a newer copy of this program, ends it with a signal. It then still puts the other windows back.
fn quit_when_told() {
    // A handler and not a blocked signal: macOS has threads of its own by now, and a signal that only some threads
    // block still ends the program. All the handler may safely do is wake the thread below, through a pipe.
    static WAKE: AtomicI32 = AtomicI32::new(-1);
    extern "C" fn told(_: libc::c_int) { unsafe { let e = *libc::__error(); libc::write(WAKE.load(Ordering::Relaxed), b"q".as_ptr() as _, 1); *libc::__error() = e; } }
    unsafe {
        let mut ends = [0; 2];
        if libc::pipe(ends.as_mut_ptr()) != 0 { return; }
        for e in ends { libc::fcntl(e, libc::F_SETFD, libc::FD_CLOEXEC); }
        WAKE.store(ends[1], Ordering::Relaxed);
        libc::signal(libc::SIGTERM, told as extern "C" fn(libc::c_int) as libc::sighandler_t);
        std::thread::spawn(move || {
            let mut b = 0u8;
            // Another signal may interrupt the wait.
            while libc::read(ends[0], &mut b as *mut u8 as _, 1) < 1 { if *libc::__error() != libc::EINTR { return; } }
            if APP.load(Ordering::Relaxed).is_null() { libc::_exit(0); }
            post(Mail::Quit);
            // Should the main thread be stuck, the program ends all the same.
            std::thread::sleep(std::time::Duration::from_millis(2200));
            libc::_exit(0);
        });
    }
}
/// Starts an installed copy, which waits for this one to end.
fn relaunch(app: &std::path::Path) { let _ = os::run("/usr/bin/open", &["-n", &app.to_string_lossy(), "--args", "--wait"]); }

fn main() {
    catch_crashes();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let first = args.first().map(String::as_str).unwrap_or("");
    let test = std::env::var_os("DOCK_TEST").is_some();
    // DOCK_TEST lets a second copy run beside the installed one while a change is being tried out.
    let lock = if test { "lock-test" } else { "lock" };
    match first {
        "--shot" => { start_app(); if let Err(e) = pool(|| shot(&args[1..])) { eprintln!("{e}"); std::process::exit(1); } return; }
        "--install" => { // installs without asking, for scripts
            match sys::install() { Ok(p) => { close_other(lock); relaunch(&p); println!("installed {}", p.display()); } Err(e) => { eprintln!("{e}"); std::process::exit(1); } }
            return;
        }
        "--uninstall" => { close_other(lock); sys::uninstall(); return; }
        "--status" => { println!("installed={} autostart={}", sys::is_installed(), sys::autostart()); return; }
        "--wait" => std::thread::sleep(std::time::Duration::from_millis(800)), // started by the copy that just installed us
        _ => {}
    }
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN); }
    start_app();
    if let Some(b) = sys::bundle() { app_icon(&b.join("Contents/Resources/AppIcon.icns")); }
    let cfg = Cfg::load();
    i18n::set(&cfg.lang, cfg.numerals == 1);
    // Opened from a disk image or the Downloads folder: offer to install, once.
    if !test && sys::bundle().is_some() && !sys::is_installed() && cfg.kv.get("mac.portable").map(String::as_str) != Some(VERSION) {
        let words = t("Installs for you only and starts when you sign in.");
        match ask(t("Install on this PC"), &format!("{words}\n\nYou can also run it without installing."), &["Install", "Run without installing", t("Quit")]) {
            0 => match sys::install() {
                Ok(p) => { close_other(lock); return relaunch(&p); }
                Err(e) => { ask("Sidebar Dock", &e, &[t("OK")]); }
            },
            // An older copy that is still running makes way for this one.
            1 => { close_other(lock); let mut c = Cfg::load(); c.kv.insert("mac.portable".into(), VERSION.into()); c.save(); }
            _ => return,
        }
    }
    // While another copy closes, the lock is still its own for a moment.
    let mut one = only_one(lock);
    for _ in 0..if first == "--wait" { 40 } else { 0 } { if one.is_some() { break; } std::thread::sleep(std::time::Duration::from_millis(100)); one = only_one(lock); }
    let Some(_one) = one else { return };
    quit_when_told();
    let mut a = match App::new() { Ok(a) => Box::new(a), Err(e) => { ask("Sidebar Dock", &e, &[t("OK")]); return; } };
    // Dragged into Applications by hand: it starts at sign-in from its first run on, as an installed one does. After
    // that the entry is only kept pointing at where the app is now.
    if !test && sys::is_installed() && (sys::autostart() || a.kv("mac.seen").is_none()) { sys::set_autostart(true); a.auto = sys::autostart(); a.set_kv("mac.seen", "1"); }
    let me = target(callbacks);
    on_mouse(on_mouse_event);
    allow_cursors();
    pool(|| unsafe {
        let bounds = os::rect(0.0, 0.0, 320.0, 400.0);
        let holder = || { let h: Id = msg_send![class!(NSView), alloc]; let h: Id = msg_send![h, initWithFrame: bounds]; let _: () = msg_send![h, setWantsLayer: Bool::YES]; h };
        a.win_id = panel(false);
        let h = holder();
        let glass: Id = msg_send![class!(NSVisualEffectView), alloc];
        let glass: Id = msg_send![glass, initWithFrame: bounds];
        let _: () = msg_send![glass, setMaterial: 13isize]; // the look of macOS' own floating panels
        let _: () = msg_send![glass, setBlendingMode: 0isize];
        let _: () = msg_send![glass, setState: 1isize];
        let _: () = msg_send![glass, setAutoresizingMask: 18usize];
        let _: () = msg_send![glass, setHidden: Bool::YES];
        a.glass = glass;
        a.view_id = view();
        let _: () = msg_send![h, addSubview: glass];
        let _: () = msg_send![h, addSubview: a.view_id];
        let _: () = msg_send![a.win_id, setContentView: h];
        a.toast_win = panel(false);
        a.toast_view = view();
        let h = holder();
        let _: () = msg_send![h, addSubview: a.toast_view];
        let _: () = msg_send![a.toast_win, setContentView: h];
        let _: () = msg_send![a.toast_win, setLevel: LEVEL_NOTE];
        let _: () = msg_send![a.toast_win, setCollectionBehavior: 1usize | 1 << 4 | 1 << 8]; // over full-screen apps too
        let wav = chime();
        let data: Id = msg_send![class!(NSData), dataWithBytes: wav.as_ptr() as *const std::ffi::c_void, length: wav.len()];
        let s: Id = msg_send![class!(NSSound), alloc];
        a.sound = msg_send![s, initWithData: data];
        // The names of the pictures and texts for VoiceOver and window lists.
        let name = ns("Sidebar Dock");
        let _: () = msg_send![a.win_id, setTitle: name.id()];

        let post: Id = msg_send![class!(NSNotificationCenter), defaultCenter];
        let far: Id = msg_send![class!(NSDistributedNotificationCenter), defaultCenter];
        let w: Id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let work: Id = msg_send![w, notificationCenter];
        for (c, s, k, o) in [
            (post, sel!(screens:), "NSApplicationDidChangeScreenParametersNotification", NIL),
            (post, sel!(leaving:), "NSApplicationWillTerminateNotification", NIL),
            (post, sel!(seen:), "NSWindowDidChangeOcclusionStateNotification", a.win_id),
            (far, sel!(theme:), "AppleInterfaceThemeChangedNotification", NIL),
            (work, sel!(theme:), "NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification", NIL),
        ] { let k = ns(k); let _: () = msg_send![c, addObserver: me, selector: s, name: k.id(), object: o]; }
        // Without this macOS slows the timers of a program nobody clicks on, and a prayer reminder could come late.
        let why = ns("Reminders and live readings");
        let p: Id = msg_send![class!(NSProcessInfo), processInfo];
        let act: Id = msg_send![p, beginActivityWithOptions: 0x00EF_FFFFu64, reason: why.id()];
        let _: Id = msg_send![act, retain];
    });
    a.d.tick(false, true);
    let p = Box::into_raw(a);
    APP.store(p, Ordering::Relaxed);
    mover::start();
    with(|a| { a.asks = !test; a.add_tray(); a.place(); });
    timer(1.0, sel!(tick:));
    if first == "--test-note" { with(|a| a.act(Act::TestNote)); }
    unsafe { let _: () = msg_send![app(), run]; }
}
