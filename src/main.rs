#![windows_subsystem = "windows"]
mod data;
mod fonts;
mod gfx;
mod i18n;
mod json;
mod lang;
mod net;
mod picker;
mod places;
mod prayer;
mod sys;
mod ui;
mod widgets;
use data::Data;
use gfx::Gfx;
use std::collections::{HashMap, VecDeque};
use std::time::Instant;
use sys::{Cfg, Look, Mode};
use i18n::{n, t, tf};
use ui::{bar_w, Act, Drag, Theme, SET_W};
use widgets::{Size, KINDS, R};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_BAR: u32 = WM_APP + 1;
const WM_TRAY: u32 = WM_APP + 2;
const WM_IP: u32 = WM_APP + 3;
const WM_TEST: u32 = WM_APP + 4;
const WM_LOC: u32 = WM_APP + 5;
const WM_DATA: u32 = WM_APP + 6;
const KEEP: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(SWP_NOMOVE.0 | SWP_NOSIZE.0 | SWP_NOACTIVATE.0);

pub struct App {
    hwnd: HWND, pub cfg: Cfg, pub d: Data, pub g: Gfx,
    pub zones: Vec<(f32, f32, f32, f32, Act)>, pub hover: Option<Act>, pub mouse: (f32, f32),
    pub settings: bool, pub scroll: f32, pub page_scroll: f32, pub page_max: f32, pub list: (f32, f32, f32, f32),
    pub confirm: Option<String>, pub note: Option<(String, Instant)>, pub names: HashMap<String, (String, Option<ID2D1Bitmap>)>,
    pub public_ip: Option<String>, pub ip_busy: bool, pub auto: bool, pub snap: bool,
    pub now: f64, pub date: (i32, i32, i32), pub date_text: String, pub prayers: [f64; 6], pub fajr_next: f64, fake: Option<f64>, last_min: i64,
    bar: bool, covered: bool, snap_to: Option<(i32, bool)>, gen: u32, taskbar_msg: u32, warned: Vec<char>, tracking: bool,
    pub cards: Vec<R>, shape: Option<Vec<(i32, i32, i32, i32)>>,
    toast_hwnd: HWND, queue: VecDeque<Note>, toast: Option<Toast>, tg: Option<Gfx>,
    pub loc_busy: bool, loc_at: Option<Instant>, pub loc_err: Option<String>, loc_first: bool,
    /// The colours of the current theme; set at the start of every paint.
    pub th: Theme,
    /// What each widget remembers.
    pub ws: widgets::States,
    /// Arrange mode, the widget being dragged in it, and where each widget was last drawn.
    pub arrange: bool, pub drag: Option<Drag>, pub placed: Vec<(usize, R, Size)>,
    /// The visible band below the header: its top and bottom, in dock units.
    pub view: (f32, f32),
    /// Windows' own theme: light apps, and a contrast theme.
    pub win: (bool, bool),
    /// Seconds since the dock started, for animation.
    pub anim: f32, t0: Instant, anim_ms: u32, sizing: bool, away: bool,
    /// True for screenshots: widgets show sample data and nothing goes online.
    pub demo: bool,
}
/// Delivers a background thread's result to a widget on the main thread. Cheap to copy and safe to move to a thread.
#[derive(Clone, Copy)]
pub struct Poster(isize);
impl Poster {
    /// Sends `r` to the `data` function of widget `kind`, with a `tag` of the widget's choosing.
    pub fn send(&self, kind: usize, tag: u32, r: std::result::Result<Vec<u8>, String>) {
        if self.0 == 0 { return; }
        let b = Box::into_raw(Box::new((kind, tag, r)));
        unsafe { if PostMessageW(Some(HWND(self.0 as _)), WM_DATA, WPARAM(0), LPARAM(b as isize)).is_err() { drop(Box::from_raw(b)); } }
    }
}
/// A drop-down entry: a choice with its id, a dividing line, or a submenu.
pub enum Item { Pick(String, usize, bool), Line, Sub(String, Vec<Item>) }
/// A notification: title, one line of detail, icon, accent colour.
#[derive(Clone)]
pub struct Note { pub title: String, pub body: String, pub icon: char, pub accent: u32 }
/// The notification on screen. It slides up from the bottom edge of its own window, waits, then slides back down.
struct Toast { note: Note, phase: u8, t: Instant, hover: bool, rect: RECT, s: f32 }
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

fn monitors() -> Vec<RECT> {
    unsafe extern "system" fn cb(_: HMONITOR, _: HDC, r: *mut RECT, l: LPARAM) -> BOOL { (*(l.0 as *mut Vec<RECT>)).push(*r); TRUE }
    let mut v: Vec<RECT> = vec![];
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut v as *mut _ as isize)); }
    v.sort_by_key(|r| (r.left, r.top));
    v
}
fn scale_at(r: &RECT) -> f32 {
    unsafe {
        let m = MonitorFromPoint(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }, MONITOR_DEFAULTTONEAREST);
        let (mut x, mut y) = (96, 96);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        x as f32 / 96.0
    }
}

impl App {
    fn new() -> Result<Self> {
        let cfg = Cfg::load();
        let mut d = Data::new(cfg.has(widgets::GPU));
        d.by_mem = cfg.by_mem;
        let mut a = App {
            hwnd: HWND::default(), d, g: Gfx::new()?, zones: vec![], hover: None, mouse: (-1.0, -1.0), settings: false, scroll: 0.0, page_scroll: 0.0, page_max: 0.0, list: (0.0, 0.0, 0.0, 0.0),
            confirm: None, note: None, names: HashMap::new(), public_ip: None, ip_busy: false, auto: sys::autostart(), snap: false, now: 0.0, date: (0, 0, 0), date_text: String::new(), th: Theme::default(), ws: Default::default(), arrange: false, drag: None, placed: vec![], view: (0.0, 0.0), win: (sys::windows_light(), sys::windows_contrast()), anim: 0.0, t0: Instant::now(), anim_ms: 0, sizing: false, away: false, demo: false,
            prayers: [0.0; 6], fajr_next: 0.0, fake: None, last_min: -1, bar: false, covered: false, snap_to: None, gen: 0, taskbar_msg: 0, warned: vec![], tracking: false, cards: vec![], shape: None, toast_hwnd: HWND::default(), queue: VecDeque::new(), toast: None, tg: None, loc_busy: false, loc_at: None, loc_err: None, loc_first: false, cfg,
        };
        i18n::set(&a.cfg.lang, a.cfg.numerals == 1);
        // A PC whose graphics card can't be read shows no graphics tile, as before, rather than an empty one.
        if a.d.gpu.is_none() { a.cfg.layout.retain(|e| e.0 != widgets::GPU); }
        let _ = a.g.load_fonts(&sys::font_files());
        a.clock();
        Ok(a)
    }
    fn monitor_index(&self, n: usize) -> usize {
        if self.cfg.monitor < 0 || self.cfg.monitor as usize >= n { if self.cfg.right { n.saturating_sub(1) } else { 0 } } else { self.cfg.monitor as usize }
    }
    pub fn monitor_name(&self) -> String {
        let n = monitors().len();
        let i = self.monitor_index(n);
        if n <= 1 { t("Only screen").into() } else if i == 0 { t("Left screen").into() } else if i == n - 1 { t("Right screen").into() } else { tf("Screen {0} of {1}", &[&i18n::n(&(i + 1).to_string()), &i18n::n(&n.to_string())]) }
    }
    fn clock(&mut self) {
        i18n::set(&self.cfg.lang, self.cfg.numerals == 1); // the date below is worded in the current language
        let (l, u) = unsafe { (GetLocalTime(), GetSystemTime()) };
        let day = |s: &SYSTEMTIME| prayer::julian(s.wYear as i32, s.wMonth as i32, s.wDay as i32) * 1440.0 + s.wHour as f64 * 60.0 + s.wMinute as f64;
        let tz = (day(&l) - day(&u)).round();
        self.now = self.fake.unwrap_or(l.wHour as f64 * 60.0 + l.wMinute as f64 + l.wSecond as f64 / 60.0);
        self.date = (l.wYear as i32, l.wMonth as i32, l.wDay as i32);
        const D: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
        self.date_text = tf("{0} {1} {2}", &[t(D[l.wDayOfWeek as usize % 7]), &n(&l.wDay.to_string()), t(M[(l.wMonth as usize).clamp(1, 12) - 1])]);
        if self.cfg.lang == "fa" {
            // Persian uses the Solar Hijri calendar for everyday dates.
            const JM: [&str; 12] = ["Farvardin", "Ordibehesht", "Khordad", "Tir", "Mordad", "Shahrivar", "Mehr", "Aban", "Azar", "Dey", "Bahman", "Esfand"];
            let (jy, jm, jd) = widgets::calendar::jalali(l.wYear as i32, l.wMonth as i32, l.wDay as i32);
            self.date_text = tf("{0} {1} {2} {3}", &[t(D[l.wDayOfWeek as usize % 7]), &n(&jd.to_string()), t(JM[(jm as usize).clamp(1, 12) - 1]), &n(&jy.to_string())]);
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
                if d.total > 0 && (d.free as f64) < d.total as f64 * 0.10 && !self.warned.contains(&d.letter) {
                    let (l, f) = (d.letter, ui::bytes(d.free));
                    self.warned.push(l);
                    self.notify(Note { title: tf("Drive {0}: is nearly full", &[&l.to_string()]), body: tf("{0} left. Free some space to keep Windows running well.", &[&n(&f)]), icon: '\u{EDA2}', accent: 0xFFF0B429 });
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
        let (rect, s) = unsafe {
            if self.cfg.mode == Mode::Desktop {
                let ms = monitors();
                let m = ms.get(self.monitor_index(ms.len())).copied().unwrap_or_default();
                let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromRect(&m, MONITOR_DEFAULTTONEAREST), &mut i);
                let (k, s) = (i.rcWork, scale_at(&m));
                let s = s * self.zoom();
                let (w, h) = ((SET_W * s).round() as i32, (TOAST_H * s).round() as i32);
                (RECT { left: k.right - w, top: k.bottom - h, right: k.right, bottom: k.bottom }, s)
            } else {
                let mut r = RECT::default();
                let _ = GetWindowRect(self.hwnd, &mut r);
                let s = (r.right - r.left) as f32 / self.lw();
                (RECT { top: r.bottom - (TOAST_H * s).round() as i32, ..r }, s)
            }
        };
        if self.tg.is_none() { self.tg = Gfx::new().ok(); if let Some(g) = self.tg.as_mut() { let _ = g.load_fonts(&sys::font_files()); } }
        self.toast = Some(Toast { note, phase: 0, t: Instant::now(), hover: false, rect, s });
        if self.cfg.sound { unsafe { let _ = PlaySoundW(PCWSTR(chime().as_ptr() as _), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT); } }
        unsafe {
            let _ = SetWindowPos(self.toast_hwnd, Some(HWND_TOPMOST), rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            SetTimer(Some(self.toast_hwnd), 2, 15, None);
        }
        self.toast_frame();
    }
    fn toast_frame(&mut self) {
        let Some(t) = self.toast.as_mut() else { return };
        let e = t.t.elapsed().as_secs_f32();
        let ease = |x: f32| 1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(3);
        let (shown, left) = match t.phase {
            0 if e >= SLIDE_IN => { t.phase = 1; t.t = Instant::now(); unsafe { SetTimer(Some(self.toast_hwnd), 2, 50, None); } (1.0, 1.0) }
            0 => (ease(e / SLIDE_IN), 1.0),
            1 if t.hover => { t.t = Instant::now(); (1.0, 1.0) }
            1 if e >= SHOW_FOR => { t.phase = 2; t.t = Instant::now(); unsafe { SetTimer(Some(self.toast_hwnd), 2, 15, None); } (1.0, 0.0) }
            1 => (1.0, 1.0 - e / SHOW_FOR),
            _ if e >= SLIDE_OUT => {
                self.toast = None;
                unsafe { let _ = KillTimer(Some(self.toast_hwnd), 2); let _ = ShowWindow(self.toast_hwnd, SW_HIDE); }
                return self.next_toast();
            }
            _ => (1.0 - ease(e / SLIDE_OUT).powf(0.6), 0.0),
        };
        let (r, s, note) = (t.rect, t.s, t.note.clone());
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let Some(mut g) = self.tg.take() else { return };
        std::mem::swap(&mut self.g, &mut g);
        if self.g.begin(w, h, s).is_ok() { self.paint_toast(&note, w as f32 / s, h as f32 / s, shown, left); self.g.end(); }
        std::mem::swap(&mut self.g, &mut g);
        unsafe {
            let b = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let _ = UpdateLayeredWindow(self.toast_hwnd, None, None, Some(&SIZE { cx: w, cy: h }), Some(g.dc), Some(&POINT::default()), COLORREF(0), Some(&b), ULW_ALPHA);
        }
        self.tg = Some(g);
    }
    fn dismiss_toast(&mut self) {
        if let Some(t) = self.toast.as_mut() { if t.phase < 2 { t.phase = 2; t.t = Instant::now(); unsafe { SetTimer(Some(self.toast_hwnd), 2, 15, None); } } }
    }
    fn tray(&self) -> NOTIFYICONDATAW { NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.hwnd, uID: 1, ..Default::default() } }
    fn add_tray(&self) {
        let mut n = self.tray();
        n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        n.uCallbackMessage = WM_TRAY;
        copy(&mut n.szTip, "Sidebar Dock");
        unsafe {
            let h = GetModuleHandleW(None).unwrap_or_default();
            n.hIcon = LoadIconW(Some(h.into()), PCWSTR(1 as _)).unwrap_or_default();
            let _ = Shell_NotifyIconW(NIM_ADD, &n);
        }
    }

    // ---- window ----
    fn appbar(&self) -> APPBARDATA { APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: self.hwnd, uCallbackMessage: WM_BAR, ..Default::default() } }
    fn release_edge(&mut self) {
        if self.bar { self.bar = false; unsafe { SHAppBarMessage(ABM_REMOVE, &mut self.appbar()); } }
    }
    /// Puts the window where the current mode wants it. Pinned mode reserves the edge the same way the taskbar does.
    fn place(&mut self) {
        let ms = monitors();
        if ms.is_empty() { return; }
        let m = ms[self.monitor_index(ms.len())];
        let s = scale_at(&m) * self.zoom();
        let w = (self.lw() * s).round() as i32;
        unsafe {
            match self.cfg.mode {
                Mode::Pinned => {
                    SetWindowLongPtrW(self.hwnd, GWLP_HWNDPARENT, 0);
                    let mut b = self.appbar();
                    if !self.bar { SHAppBarMessage(ABM_NEW, &mut b); self.bar = true; }
                    b.uEdge = if self.cfg.right { ABE_RIGHT } else { ABE_LEFT };
                    b.rc = m;
                    if self.cfg.right { b.rc.left = m.right - w } else { b.rc.right = m.left + w }
                    SHAppBarMessage(ABM_QUERYPOS, &mut b);
                    if self.cfg.right { b.rc.left = b.rc.right - w } else { b.rc.right = b.rc.left + w }
                    SHAppBarMessage(ABM_SETPOS, &mut b);
                    let r = b.rc;
                    let _ = SetWindowPos(self.hwnd, Some(if self.covered { HWND_BOTTOM } else { HWND_TOPMOST }), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                }
                Mode::Desktop => {
                    self.release_edge();
                    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                    let _ = GetMonitorInfoW(MonitorFromRect(&m, MONITOR_DEFAULTTONEAREST), &mut i);
                    let k = i.rcWork;
                    // Owned by the desktop, so Win+D leaves it visible.
                    if let Ok(p) = FindWindowW(w!("Progman"), None) { SetWindowLongPtrW(self.hwnd, GWLP_HWNDPARENT, p.0 as isize); }
                    let _ = SetWindowPos(self.hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, KEEP);
                    let _ = SetWindowPos(self.hwnd, Some(HWND_BOTTOM), if self.cfg.right { k.right - w } else { k.left }, k.top, w, k.bottom - k.top, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                }
                Mode::Window => {
                    self.release_edge();
                    SetWindowLongPtrW(self.hwnd, GWLP_HWNDPARENT, 0);
                    let h = (self.cfg.h as f32 * s) as i32;
                    let on = ms.iter().any(|r| self.cfg.x.saturating_add(w) > r.left && self.cfg.x < r.right && self.cfg.y >= r.top && self.cfg.y < r.bottom - 40);
                    if !on { self.cfg.x = if self.cfg.right { m.right - w - 60 } else { m.left + 60 }; self.cfg.y = m.top + 80; }
                    let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), self.cfg.x, self.cfg.y, w, h.min(m.bottom - m.top - 60), SWP_NOACTIVATE | SWP_SHOWWINDOW);
                }
            }
        }
        self.backdrop();
        self.draw();
    }
    /// Frosted glass is blurred live by the Windows compositor, so it costs this program nothing per frame.
    fn backdrop(&mut self) {
        #[repr(C)] struct Accent { state: u32, flags: u32, color: u32, anim: u32 }
        #[repr(C)] struct Attr { id: u32, data: *mut Accent, size: usize }
        unsafe {
            let round = if self.cfg.mode == Mode::Window { DWMWCP_ROUND } else { DWMWCP_DONOTROUND };
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
            let Ok(u) = GetModuleHandleW(w!("user32.dll")) else { return };
            let Some(f) = GetProcAddress(u, s!("SetWindowCompositionAttribute")) else { return };
            let f: unsafe extern "system" fn(HWND, *mut Attr) -> BOOL = std::mem::transmute(f);
            let on = self.cfg.look == Look::Frosted;
            let mut a = Accent { state: if on { 4 } else { 0 }, flags: 0, color: 0x01000000, anim: 0 };
            let _ = f(self.hwnd, &mut Attr { id: 19, data: &mut a, size: size_of::<Accent>() });
        }
    }
    /// On the desktop only the cards are glass, so the window is cut to their shape.
    fn cut(&mut self, s: f32) {
        let px = |v: f32| (v * s).round() as i32;
        let want = (self.cfg.mode == Mode::Desktop && self.cfg.look == Look::Frosted && !self.th.hc).then(|| self.cards.iter().map(|c| { let x = self.g.mx(c.x, c.w); (px(x), px(c.y), px(x + c.w), px(c.y + c.h)) }).collect::<Vec<_>>());
        if want == self.shape { return; }
        unsafe {
            if let Some(v) = &want {
                let all = CreateRectRgn(0, 0, 0, 0);
                let d = (2.0 * self.th.radius * s) as i32;
                for (l, t, r, b) in v { let c = CreateRoundRectRgn(*l, *t, r + 1, b + 1, d, d); CombineRgn(Some(all), Some(all), Some(c), RGN_OR); let _ = DeleteObject(c.into()); }
                SetWindowRgn(self.hwnd, Some(all), false);
            } else { SetWindowRgn(self.hwnd, None, false); }
        }
        self.shape = want;
    }
    fn render(&mut self, w: i32, h: i32, s: f32) {
        if self.g.begin(w, h, s).is_err() { return; }
        self.paint(h as f32 / s);
        self.g.end();
        if self.g.gen != self.gen { self.gen = self.g.gen; self.names.clear(); }
    }
    fn draw(&mut self) {
        unsafe {
            let mut r = RECT::default();
            let _ = GetWindowRect(self.hwnd, &mut r);
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            if w <= 0 || h <= 0 { return; }
            self.anim = self.t0.elapsed().as_secs_f32();
            let s = w as f32 / self.lw();
            self.render(w, h, s);
            self.cut(s);
            let b = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let _ = UpdateLayeredWindow(self.hwnd, None, None, Some(&SIZE { cx: w, cy: h }), Some(self.g.dc), Some(&POINT::default()), COLORREF(0), Some(&b), ULW_ALPHA);
            // Moving pictures get their own timer, which runs only while one is on screen.
            let want = self.should_animate();
            // Slow drifts and fades need five frames a second; only falling rain and snow get twelve.
            let ms = if !want { 0 } else if self.cfg.has(widgets::WEATHER) && widgets::weather::quick(self) { 80 } else { 200 };
            if ms != self.anim_ms { self.anim_ms = ms; if ms > 0 { SetTimer(Some(self.hwnd), 3, ms, None); } else { let _ = KillTimer(Some(self.hwnd), 3); } }
        }
    }
    /// Animation runs only while somebody can see it and nothing else is going on.
    fn should_animate(&self) -> bool {
        self.cfg.anim && !self.covered && !self.away && !self.settings && !self.arrange && !self.snap && !self.sizing && !power_saving()
            && self.cfg.layout.iter().any(|e| (KINDS[e.0].animated)(self))
    }
    /// True when nobody can see the dock: the PC is locked or its screen saver is on, a full-screen app or a
    /// presentation has the screen, or (for a dock on the desktop) a maximised window covers it.
    fn unseen(&self) -> bool {
        unsafe {
            if let Ok(s) = SHQueryUserNotificationState() { if s == QUNS_NOT_PRESENT || s == QUNS_BUSY || s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_PRESENTATION_MODE { return true; } }
            if self.cfg.mode == Mode::Desktop {
                let f = GetForegroundWindow();
                if !f.is_invalid() && f != self.hwnd && IsZoomed(f).as_bool() && MonitorFromWindow(f, MONITOR_DEFAULTTONEAREST) == MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST) { return true; }
            }
        }
        false
    }
    /// An animation frame: only the cards with something moving are redrawn, over the last full frame.
    fn draw_moving(&mut self) {
        if !self.should_animate() {
            // Nothing should be moving any more (a full-screen app came up, the PC was locked): stop the timer.
            self.anim_ms = 0;
            unsafe { let _ = KillTimer(Some(self.hwnd), 3); }
            return;
        }
        unsafe {
            let mut r = RECT::default();
            let _ = GetWindowRect(self.hwnd, &mut r);
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            if w <= 0 || h <= 0 { return; }
            let s = w as f32 / self.lw();
            if self.settings || self.arrange || self.drag.is_some() || !self.g.begin_over(w, h, s) { return self.draw(); }
            self.anim = self.t0.elapsed().as_secs_f32();
            self.paint_moving(h as f32 / s);
            self.g.end();
            if self.g.gen != self.gen { return self.draw(); } // the drawing surface was lost: start again from a full frame
            let b = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let _ = UpdateLayeredWindow(self.hwnd, None, None, Some(&SIZE { cx: w, cy: h }), Some(self.g.dc), Some(&POINT::default()), COLORREF(0), Some(&b), ULW_ALPHA);
        }
    }
    /// 1.0, 1.15 or 1.3: the "Size" setting, which scales everything.
    fn zoom(&self) -> f32 { [1.0, 1.15, 1.3][self.cfg.zoom.min(2)] }
    pub fn hwnd(&self) -> HWND { self.hwnd }
    /// A widget's own setting, kept as text in the settings file. Use keys that start with the widget's id.
    pub fn kv(&self, key: &str) -> Option<&str> { self.cfg.kv.get(key).map(String::as_str) }
    pub fn set_kv(&mut self, key: &str, val: &str) { self.cfg.kv.insert(key.to_string(), val.to_string()); self.cfg.save(); }
    pub fn del_kv(&mut self, key: &str) { self.cfg.kv.remove(key); self.cfg.save(); }
    /// Fetches a web address in the background. The widget's `data` function gets `tag` and the reply, on the main thread.
    pub fn fetch(&self, kind: usize, tag: u32, url: &str) { self.fetch_with(kind, tag, url, &[], net::AGENT) }
    /// The same with extra request headers and the name the program gives the server.
    pub fn fetch_with(&self, kind: usize, tag: u32, url: &str, headers: &[(&str, &str)], agent: &str) {
        if self.demo || self.hwnd.is_invalid() { return; }
        let (h, url, agent) = (self.hwnd.0 as isize, url.to_string(), agent.to_string());
        let headers: Vec<(String, String)> = headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        std::thread::spawn(move || {
            let hs: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            Poster(h).send(kind, tag, net::get_as(&url, &hs, &agent));
        });
    }
    /// For a widget's own background work: hand `poster()` to a thread, and what it sends arrives in the widget's `data`.
    pub fn poster(&self) -> Poster { Poster(if self.demo { 0 } else { self.hwnd.0 as isize }) }
    /// A searchable list near the pointer; returns the chosen row.
    pub fn pick(&mut self, title: &str, items: &[picker::Choice]) -> Option<usize> { picker::set_style(&self.th, &self.cfg.font(), i18n::rtl()); let r = picker::pick(self.hwnd, title, items); self.mouse = (-1.0, -1.0); self.hover = None; r }
    /// A box to type text in; None when cancelled.
    pub fn prompt(&mut self, title: &str, text: &str, multiline: bool) -> Option<String> { picker::set_style(&self.th, &self.cfg.font(), i18n::rtl()); let r = picker::prompt(self.hwnd, title, text, multiline); self.mouse = (-1.0, -1.0); self.hover = None; r }
    /// Redraws the dock now. Widgets call it after something they show has changed.
    pub fn redraw(&mut self) { self.draw() }
    fn tick(&mut self) {
        self.clock();
        self.alerts();
        if self.note.as_ref().is_some_and(|n| n.1.elapsed().as_secs() >= 5) { self.note = None; }
        // A detected location is refreshed every few hours, in case the PC has travelled.
        if self.cfg.locate && !self.loc_busy && self.loc_at.is_none_or(|t| t.elapsed().as_secs() > 3 * 3600) { self.locate(); }
        // Widgets keep time even under a full-screen app, so a timer still rings; only sampling and drawing stop.
        for kind in self.cfg.layout.iter().map(|e| e.0).collect::<Vec<_>>() { (KINDS[kind].tick)(self); }
        self.away = self.unseen();
        if self.covered { return; }
        let hold = self.over_list() || self.confirm.is_some();
        self.d.tick(hold, self.cfg.has(widgets::APPS));
        self.draw();
    }
    fn over_list(&self) -> bool {
        let (x, y) = self.mouse;
        let l = self.list;
        !self.settings && !self.arrange && self.cfg.layout.iter().any(|e| e.0 == widgets::APPS && (e.1 != Size::S && self.cols() > 1)) && x >= self.g.mx(l.0, l.2) && x < self.g.mx(l.0, l.2) + l.2 && y >= l.1 && y < l.1 + l.3
    }
    fn hit(&self, x: f32, y: f32) -> Option<Act> { self.zones.iter().rev().find(|z| x >= z.0 && x < z.0 + z.2 && y >= z.1 && y < z.1 + z.3).map(|z| z.4.clone()) }
    fn set_mode(&mut self, m: Mode) {
        if m == Mode::Window && self.cfg.mode != m {
            let mut r = RECT::default();
            unsafe { let _ = GetWindowRect(self.hwnd, &mut r); }
            let w = r.right - r.left;
            self.cfg.x = if self.cfg.right { r.left - w / 4 } else { r.left + w / 4 };
            self.cfg.y = r.top + 80;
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
                unsafe { Sleep(120); }
                self.d.read_procs(true);
            }
            Act::PublicIp => if !self.ip_busy && self.public_ip.take().is_none() {
                self.ip_busy = true;
                let h = self.hwnd.0 as isize;
                std::thread::spawn(move || {
                    let s = Box::new(sys::public_ip());
                    unsafe { let _ = PostMessageW(Some(HWND(h as _)), WM_IP, WPARAM(0), LPARAM(Box::into_raw(s) as isize)); }
                });
            },
            Act::Mode(m) => return self.set_mode(m),
            Act::Look(l) => { self.cfg.look = l; self.backdrop(); }
            Act::Tint(t) => self.cfg.tint = t,
            Act::Edge(r) => { self.cfg.right = r; place = true; }
            Act::Monitor => { let n = monitors().len(); self.cfg.monitor = ((self.monitor_index(n) + 1) % n.max(1)) as i32; self.cfg.x = i32::MIN; place = true; }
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
            Act::ResetSettings => unsafe {
                let ask = format!("{}\n\n{}", t("Reset every Sidebar Dock setting, including your location, to how it was on first install?"), t("Your notes and to-do list are kept."));
                if MessageBoxW(Some(self.hwnd), &HSTRING::from(ask), &HSTRING::from(t("Reset settings")), MB_OKCANCEL | MB_ICONQUESTION) == IDOK {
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
            Act::LocSettings => unsafe { let _ = ShellExecuteW(None, w!("open"), w!("ms-settings:privacy-location"), None, None, SW_SHOWNORMAL); },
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
                Ok(p) => {
                    self.cfg.save();
                    unsafe { let _ = DestroyWindow(self.hwnd); }
                    let _ = std::process::Command::new(p).arg("--wait").spawn();
                    return;
                }
                Err(e) => unsafe { MessageBoxW(Some(self.hwnd), &HSTRING::from(e), w!("Sidebar Dock"), MB_ICONWARNING); },
            },
            Act::Uninstall => unsafe {
                if MessageBoxW(Some(self.hwnd), &HSTRING::from(t("Remove Sidebar Dock from this PC?\n\nYour settings are kept, so reinstalling brings them back. To delete them too, click Reset settings first.")), &HSTRING::from(t("Uninstall Sidebar Dock")), MB_OKCANCEL | MB_ICONQUESTION) == IDOK {
                    let _ = DestroyWindow(self.hwnd);
                    sys::uninstall();
                    return;
                }
            },
            Act::Profile(i) => if let Some(n) = crate::ui::contributors().get(i) { open_url(&format!("https://github.com/{n}")) },
            Act::Repo => open_url("https://github.com/SaqibZafar/sidebar-dock"),
            Act::Quit => { unsafe { let _ = DestroyWindow(self.hwnd); } return; }
        }
        self.cfg.save();
        if place { self.place() } else { self.draw() }
    }
    /// A plain drop-down menu at the pointer: (label, ticked) rows, an empty label for a dividing line. Returns the row number from 1, or 0.
    pub fn popup(&self, items: &[(String, bool)]) -> usize {
        unsafe {
            let Ok(m) = CreatePopupMenu() else { return 0 };
            for (i, (s, on)) in items.iter().enumerate() {
                if s.is_empty() { let _ = AppendMenuW(m, MF_SEPARATOR, 0, None); }
                else { let _ = AppendMenuW(m, if *on { MF_CHECKED } else { MF_STRING }, i + 1, &HSTRING::from(s.as_str())); }
            }
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let _ = SetForegroundWindow(self.hwnd);
            let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, None, self.hwnd, None);
            let _ = DestroyMenu(m);
            r.0 as usize
        }
    }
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
    pub fn tree(&self, items: &[Item]) -> usize {
        unsafe fn build(items: &[Item]) -> HMENU {
            let m = CreatePopupMenu().unwrap_or_default();
            for (k, it) in items.iter().enumerate() {
                let brk = if k > 0 && k % 32 == 0 { MF_MENUBARBREAK } else { MENU_ITEM_FLAGS(0) };
                let _ = match it {
                    Item::Pick(s, id, on) => AppendMenuW(m, brk | if *on { MF_CHECKED } else { MF_STRING }, *id, &HSTRING::from(s.as_str())),
                    Item::Line => AppendMenuW(m, MF_SEPARATOR, 0, None),
                    Item::Sub(s, v) => AppendMenuW(m, brk | MF_POPUP, build(v).0 as usize, &HSTRING::from(s.as_str())),
                };
            }
            m
        }
        unsafe {
            let m = build(items);
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let _ = SetForegroundWindow(self.hwnd);
            let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, None, self.hwnd, None);
            let _ = DestroyMenu(m);
            r.0 as usize
        }
    }
    fn choose_country(&mut self) {
        let cur = places::country_index(&self.cfg.cc);
        let home = places::country_index(&sys::country());
        // The current country and the one Windows is set to come first; then every country by name.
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
    /// Asks Windows where the PC is, on a worker thread. The position stays on this PC.
    fn locate(&mut self) {
        if self.loc_busy { return; }
        self.loc_busy = true;
        self.loc_at = Some(Instant::now());
        let h = self.hwnd.0 as isize;
        std::thread::spawn(move || {
            let r = Box::new(sys::locate());
            unsafe { let _ = PostMessageW(Some(HWND(h as _)), WM_LOC, WPARAM(0), LPARAM(Box::into_raw(r) as isize)); }
        });
    }
    fn menu(&mut self) {
        let m = self.cfg.mode;
        match self.popup(&[(t("Pinned to screen edge").into(), m == Mode::Pinned), (t("On desktop").into(), m == Mode::Desktop), (t("Floating window").into(), m == Mode::Window), (String::new(), false),
            (t("Arrange widgets").into(), self.arrange), (t("Settings").into(), false), (t("Quit Sidebar Dock").into(), false)]) {
            1 => self.set_mode(Mode::Pinned),
            2 => self.set_mode(Mode::Desktop),
            3 => self.set_mode(Mode::Window),
            5 => self.act(Act::Arrange),
            6 => if !self.settings { self.act(Act::Settings) },
            7 => self.act(Act::Quit),
            _ => {}
        }
    }
    /// While dragging: is the pointer at an outer edge of the desktop?
    fn edge_at(&self) -> Option<(i32, bool)> {
        let mut p = POINT::default();
        unsafe { let _ = GetCursorPos(&mut p); }
        let ms = monitors();
        let inside = |r: &RECT, x: i32| x >= r.left && x < r.right && p.y >= r.top && p.y < r.bottom;
        let i = ms.iter().position(|r| inside(r, p.x))?;
        let r = ms[i];
        let free = |x: i32| !ms.iter().any(|q| inside(q, x));
        if p.x - r.left < 40 && free(r.left - 1) { Some((i as i32, false)) } else if r.right - p.x < 40 && free(r.right) { Some((i as i32, true)) } else { None }
    }
}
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
/// True while Windows is saving power, when animation should rest.
fn power_saving() -> bool {
    let mut p = windows::Win32::System::Power::SYSTEM_POWER_STATUS::default();
    unsafe { windows::Win32::System::Power::GetSystemPowerStatus(&mut p).is_ok() && p.SystemStatusFlag == 1 }
}
fn copy<const N: usize>(to: &mut [u16; N], s: &str) { for (a, b) in to[..N - 1].iter_mut().zip(s.encode_utf16()) { *a = b; } }

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut App;
    if p.is_null() { return DefWindowProcW(h, m, wp, lp); }
    let a = &mut *p;
    let xy = |l: LPARAM| ((l.0 & 0xFFFF) as i16 as i32, (l.0 >> 16 & 0xFFFF) as i16 as i32);
    let s = a.g.scale;
    match m {
        WM_TIMER if wp.0 == 3 => a.draw_moving(),
        WM_TIMER => a.tick(),
        WM_NCHITTEST => {
            let (x, y) = xy(lp);
            let mut r = RECT::default();
            let _ = GetWindowRect(h, &mut r);
            if a.cfg.mode == Mode::Window && (r.bottom - y) as f32 / s < 7.0 { return LRESULT(HTBOTTOM as isize); }
            let (x, y) = ((x - r.left) as f32 / s, (y - r.top) as f32 / s);
            // The bar's inner edge resizes it; a floating window resizes from either side.
            if !a.settings && a.drag.is_none() {
                let (l, rt, free) = (x < 6.0, x > a.lw() - 6.0, a.cfg.mode == Mode::Window);
                if l && (free || a.cfg.right) { return LRESULT(HTLEFT as isize); }
                if rt && (free || !a.cfg.right) { return LRESULT(HTRIGHT as isize); }
            }
            return LRESULT(if y < a.head() && a.hit(x, y).is_none() { HTCAPTION } else { HTCLIENT } as isize);
        }
        WM_MOUSEMOVE => {
            let (x, y) = xy(lp);
            let new = (x as f32 / s, y as f32 / s);
            if new == a.mouse { return LRESULT(0); }
            a.mouse = new;
            if a.drag.is_some() { a.dragging(); return LRESULT(0); }
            if !a.tracking {
                a.tracking = true;
                let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
            }
            a.hover = a.hit(a.mouse.0, a.mouse.1);
            a.draw();
        }
        WM_MOUSELEAVE => { a.tracking = false; a.mouse = (-1.0, -1.0); a.hover = None; a.draw(); }
        WM_SETCURSOR if (lp.0 & 0xFFFF) as u32 == HTCLIENT => {
            // Edges show the arrows a window's edges show. A card's empty part is grabbed with the plain arrow.
            let c = match a.hover {
                Some(Act::Resize(_, ui::WIDTH)) => IDC_SIZEWE,
                Some(Act::Resize(_, ui::HEIGHT)) => IDC_SIZENS,
                Some(Act::Resize(i, _)) => {
                    // The bottom-right corner (on screen) drags along one diagonal, the bottom-left along the other.
                    let right = a.placed.iter().find(|p| p.0 == i).is_some_and(|p| a.mouse.0 > a.g.mx(p.1.x, p.1.w) + p.1.w / 2.0);
                    if right { IDC_SIZENWSE } else { IDC_SIZENESW }
                }
                Some(Act::Drag(_)) => if a.arrange { IDC_SIZEALL } else { IDC_ARROW },
                Some(_) => IDC_HAND,
                None => IDC_ARROW,
            };
            SetCursor(LoadCursorW(None, c).ok());
            return LRESULT(1);
        }
        WM_LBUTTONDOWN => {
            let (x, y) = xy(lp);
            let (fx, fy) = (x as f32 / s, y as f32 / s);
            match a.hit(fx, fy) {
                Some(Act::Drag(i)) | Some(Act::Resize(i, _)) => if let Some(&(_, r, _)) = a.placed.iter().find(|p| p.0 == i) {
                    let resize = match a.hit(fx, fy) { Some(Act::Resize(_, k)) => k, _ => 0 };
                    let left = a.g.mx(r.x, r.w);
                    let side = if fx > left + r.w / 2.0 { 1.0 } else { -1.0 };
                    trail(format!("pick up widget {i} ({}), resize {resize}", a.cfg.layout.get(i).map_or("?", |e| KINDS[e.0].id)));
                    a.drag = Some(Drag { i, resize, side, from: (fx, fy), grab: (fx - left, fy - r.y), was: r, moved: false, over: None });
                    SetCapture(h);
                },
                Some(z) => a.act(z),
                None => if a.confirm.take().is_some() { a.draw(); },
            }
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => if let Some(d) = a.drag.take() {
            // A click on a card's empty part, without moving, is not a drag: it closes an open question, as elsewhere.
            if !d.moved { a.confirm = None; }
            trail(format!("let go: {}", a.cfg.layout.iter().map(|e| format!("{}:{:?}", KINDS[e.0].id, e.1)).collect::<Vec<_>>().join(","))); if m == WM_LBUTTONUP { let _ = ReleaseCapture(); } a.cfg.save(); a.hover = a.hit(a.mouse.0, a.mouse.1); a.draw(); },
        WM_SIZING => {
            // Dragging the bar's side edge snaps it to one, two, three or four columns.
            let r = &mut *(lp.0 as *mut RECT);
            let edge = wp.0 as u32;
            if edge == WMSZ_LEFT || edge == WMSZ_RIGHT {
                let w = (r.right - r.left) as f32 / s;
                let cols = (1..=4usize).min_by(|x, y| (bar_w(*x) - w).abs().total_cmp(&(bar_w(*y) - w).abs())).unwrap_or(2);
                let pw = (bar_w(cols) * s).round() as i32;
                if edge == WMSZ_LEFT { r.left = r.right - pw } else { r.right = r.left + pw }
                if a.cfg.cols != cols { trail(format!("bar width: {cols} columns")); }
                a.cfg.cols = cols;
                a.sizing = true;
                return LRESULT(1);
            }
        }
        WM_RBUTTONUP if !a.settings => {
            // A right-click on a widget offers its sizes, moving it to the top and hiding it; elsewhere, the dock's menu.
            let (x, y) = xy(lp);
            match a.hit(x as f32 / s, y as f32 / s) { Some(Act::Drag(i)) | Some(Act::Resize(i, _)) | Some(Act::Order(i)) => a.card_menu(i), _ => a.menu() }
        }
        WM_RBUTTONUP | WM_NCRBUTTONUP => a.menu(),
        WM_MOUSEWHEEL => {
            let d = (wp.0 >> 16) as i16 as f32 / 120.0;
            if a.over_list() { a.scroll -= d * 75.0 } else { a.page_scroll = (a.page_scroll - d * 60.0).clamp(0.0, a.page_max) }
            a.hover = a.hit(a.mouse.0, a.mouse.1);
            a.draw();
        }
        WM_MOVING => {
            let r = &mut *(lp.0 as *mut RECT);
            if a.cfg.mode != Mode::Window {
                a.release_edge();
                a.cfg.mode = Mode::Window;
                SetWindowLongPtrW(h, GWLP_HWNDPARENT, 0);
                let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, KEEP);
            }
            r.bottom = r.top + (a.cfg.h as f32 * s) as i32;
            let was = a.snap;
            a.snap_to = a.edge_at();
            a.snap = a.snap_to.is_some();
            if was != a.snap { a.draw(); }
            return LRESULT(1);
        }
        WM_SIZE => a.draw(),
        WM_EXITSIZEMOVE => {
            let mut r = RECT::default();
            let _ = GetWindowRect(h, &mut r);
            a.snap = false;
            if let Some((i, right)) = a.snap_to.take() { a.cfg.monitor = i; a.cfg.right = right; a.set_mode(Mode::Pinned); }
            else if a.cfg.mode == Mode::Window { a.cfg.x = r.left; a.cfg.y = r.top; a.cfg.h = ((r.bottom - r.top) as f32 / s) as i32; a.cfg.save(); a.draw(); }
            if a.sizing { a.sizing = false; a.cfg.save(); a.place(); }
        }
        WM_GETMINMAXINFO => { let i = &mut *(lp.0 as *mut MINMAXINFO); i.ptMinTrackSize.y = (300.0 * s) as i32; i.ptMinTrackSize.x = (bar_w(1) * s) as i32; }
        WM_WINDOWPOSCHANGING if a.cfg.mode == Mode::Desktop => {
            let w = &mut *(lp.0 as *mut WINDOWPOS);
            if !w.flags.contains(SWP_NOZORDER) { w.hwndInsertAfter = HWND_BOTTOM; }
        }
        WM_DPICHANGED => {
            let r = *(lp.0 as *const RECT);
            a.names.clear();
            if a.cfg.mode == Mode::Window { let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE); a.draw(); } else { a.place(); }
        }
        WM_DISPLAYCHANGE => a.place(),
        WM_SETTINGCHANGE => {
            // Windows' own light/dark or contrast theme may have changed.
            let win = (sys::windows_light(), sys::windows_contrast());
            let changed = win != a.win;
            a.win = win;
            if a.cfg.mode == Mode::Desktop && wp.0 as u32 == SPI_SETWORKAREA.0 { a.place() } else if changed { a.draw() }
        }
        WM_BAR => match wp.0 as u32 {
            ABN_POSCHANGED => a.place(),
            ABN_FULLSCREENAPP => { a.covered = lp.0 != 0; let _ = SetWindowPos(h, Some(if a.covered { HWND_BOTTOM } else { HWND_TOPMOST }), 0, 0, 0, 0, KEEP); }
            _ => {}
        },
        WM_TRAY => match lp.0 as u32 {
            WM_RBUTTONUP => a.menu(),
            WM_LBUTTONUP => { let _ = SetWindowPos(h, Some(HWND_TOP), 0, 0, 0, 0, KEEP); }
            _ => {}
        },
        WM_IP => {
            a.public_ip = *Box::from_raw(lp.0 as *mut Option<String>);
            a.ip_busy = false;
            if a.public_ip.is_none() { a.note = Some((t("Could not look up the public IP.").into(), Instant::now())); }
            a.draw();
        }
        WM_TEST => a.act(Act::TestNote),
        WM_DATA => {
            let (kind, tag, r) = *Box::from_raw(lp.0 as *mut (usize, u32, std::result::Result<Vec<u8>, String>));
            if kind == fonts::KIND { fonts::arrived(a, r); a.tg = None; a.cfg.save(); a.draw(); }
            else if kind < KINDS.len() { (KINDS[kind].data)(a, tag, r); a.draw(); }
        }
        WM_LOC => {
            let r = *Box::from_raw(lp.0 as *mut std::result::Result<(f64, f64), String>);
            a.loc_busy = false;
            match r {
                Ok((lat, lon)) => {
                    a.loc_err = None;
                    if let Some(c) = places::nearest(lat, lon) { a.cfg.place = c.name.into(); a.cfg.cc = places::country(c.country).0.into(); }
                    (a.cfg.lat, a.cfg.lon) = (lat, lon);
                    a.cfg.save();
                    a.clock();
                }
                Err(e) if a.loc_first => {
                    // Location refused the first time: fall back to New York City and say how to change it.
                    a.cfg.locate = false;
                    let f = sys::FALLBACK;
                    (a.cfg.place, a.cfg.cc, a.cfg.lat, a.cfg.lon) = (f.0.into(), f.1.into(), f.2, f.3);
                    a.cfg.save();
                    a.clock();
                    let _ = e;
                    a.notify(Note { title: t("Showing New York City").into(), body: t("Location is off. Pick your city in settings.").into(), icon: '\u{E707}', accent: sys::ACCENTS[a.cfg.accent].1 });
                }
                Err(e) => a.loc_err = Some(e),
            }
            a.loc_first = false;
            a.draw();
        }
        WM_DESTROY => { a.release_edge(); let _ = Shell_NotifyIconW(NIM_DELETE, &a.tray()); PostQuitMessage(0); }
        _ if m == a.taskbar_msg && m != 0 => { a.add_tray(); a.bar = false; a.covered = false; a.place(); } // Explorer restarted
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

unsafe extern "system" fn toast_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut App;
    if p.is_null() { return DefWindowProcW(h, m, wp, lp); }
    let a = &mut *p;
    match m {
        WM_TIMER => a.toast_frame(),
        WM_MOUSEMOVE => if let Some(t) = a.toast.as_mut() {
            if !t.hover { t.hover = true; let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }); }
        },
        WM_MOUSELEAVE => if let Some(t) = a.toast.as_mut() { t.hover = false; },
        WM_LBUTTONUP | WM_RBUTTONUP => a.dismiss_toast(),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => { SetCursor(LoadCursorW(None, IDC_HAND).ok()); return LRESULT(1); }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

/// `--shot out.bmp [pin|desk|window] [height] [minutes] [settings|-] [scale]` renders the dock to a file without showing a window.
/// Used for the README, so it starts from default settings and hides private details: only well-known apps and a placeholder address.
fn shot(a: &[String]) -> Result<()> {
    let mut app = App::new()?;
    let g = |i: usize| a.get(i).map(String::as_str).unwrap_or("");
    app.demo = true;
    app.cfg = Cfg { look: if g(1) == "desk" { Look::Frosted } else { Look::Solid }, lang: "en".into(), place: "Lahore".into(), cc: "PK".into(), lat: 31.5204, lon: 74.3587, ..Cfg::default() };
    app.cfg.layout.insert(0, (widgets::PRAYER, Size::M));
    // A settings file can be given to try any layout, theme or language: only the lines in it are changed.
    if let Ok(text) = std::fs::read_to_string(g(6)) { app.cfg.apply(&text); }
    let ticks: usize = g(7).parse().unwrap_or(20);
    app.d.by_mem = true;
    app.cfg.mode = match g(1) { "desk" => Mode::Desktop, "window" => Mode::Window, _ => Mode::Pinned };
    let h: i32 = g(2).parse().unwrap_or(1032);
    app.fake = g(3).parse().ok().filter(|m: &f64| *m >= 0.0);
    app.settings = g(4) == "settings";
    app.clock();
    let scale: f32 = g(5).parse().unwrap_or(1.0);
    for k in 0..ticks {
        app.d.tick(false, true);
        for kind in app.cfg.layout.iter().map(|e| e.0).collect::<Vec<_>>() { (KINDS[kind].tick)(&mut app); }
        const KNOWN: [&str; 13] = ["chrome.exe", "msedge.exe", "msedgewebview2.exe", "firefox.exe", "explorer.exe", "svchost.exe", "dwm.exe", "memory compression", "system", "searchhost.exe", "startmenuexperiencehost.exe", "taskmgr.exe", "textinputhost.exe"];
        app.d.groups.retain(|g| KNOWN.contains(&g.name.to_lowercase().as_str()));
        app.d.ip = "192.168.1.10".into();
        let width = app.lw();
        app.render((width * scale) as i32, (h as f32 * scale) as i32, scale);
        if g(4) == "note" && app.g.begin((width * scale) as i32, (h as f32 * scale) as i32, scale).is_ok() {
            // Store screenshot: the dock with a prayer reminder sliding over its bottom.
            app.paint(h as f32);
            let note = Note { title: "Asr in 5 minutes".into(), body: format!("Azan at {} PM, Lahore.", prayer::clock(app.prayers[3])), icon: '\u{EA8F}', accent: 0xFF4F9EF5 };
            app.g.set_shift(0.0, h as f32 - TOAST_H);
            app.paint_toast(&note, width, TOAST_H, 1.0, 0.62);
            app.g.set_shift(0.0, 0.0);
            app.g.end();
        }
        if k + 1 < ticks { unsafe { Sleep(1000); } }
    }
    let (w, h) = (app.g.w, app.g.h);
    let n = (w * h * 4) as usize;
    let px = unsafe { std::slice::from_raw_parts(app.g.bits, n) };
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
    for p in px.chunks(4) {
        let k = 255 - p[3] as u32;
        for (c, b) in [(p[0], 110u32), (p[1], 52), (p[2], 22)] { f.push((c as u32 + b * k / 255).min(255) as u8); }
        f.push(255);
    }
    std::fs::write(g(0), f).map_err(|e| Error::new(E_FAIL, e.to_string()))
}

/// The last things the user did, kept so a crash report can say what led to it. Nothing here leaves the PC.
static TRAIL: std::sync::Mutex<VecDeque<String>> = std::sync::Mutex::new(VecDeque::new());
pub fn trail(s: String) {
    if let Ok(mut t) = TRAIL.lock() { if t.len() >= 30 { t.pop_front(); } t.push_back(s); }
}
/// Writes what went wrong to `.sidebardock\crash.txt`, beside the settings, so a crash can be found and fixed.
fn crash_report(what: &str) {
    let steps = TRAIL.try_lock().map(|t| t.iter().cloned().collect::<Vec<_>>().join("\n")).unwrap_or_default();
    let text = format!("Sidebar Dock {} stopped.\n{what}\n\nThe last things done before it stopped, oldest first:\n{steps}\n", env!("CARGO_PKG_VERSION"));
    let _ = std::fs::write(sys::file().with_file_name("crash.txt"), text);
}
unsafe extern "system" fn crashed(e: *const windows::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS) -> i32 {
    // The address is given from the start of the program, so it can be matched to the code of this exact build.
    let base = GetModuleHandleW(None).map(|h| h.0 as usize).unwrap_or(0);
    let (code, at) = e.as_ref().and_then(|e| e.ExceptionRecord.as_ref()).map_or((0, 0), |r| (r.ExceptionCode.0 as u32, r.ExceptionAddress as usize));
    crash_report(&format!("Exception {code:#010x} at program offset {:#x}", at.wrapping_sub(base)));
    0 // let Windows end the program as it would have
}

fn main() -> Result<()> {
    std::panic::set_hook(Box::new(|p| crash_report(&format!("Internal error: {p}"))));
    unsafe {
        windows::Win32::System::Diagnostics::Debug::SetUnhandledExceptionFilter(Some(crashed));
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let args: Vec<String> = std::env::args().skip(1).collect();
        match args.first().map(String::as_str) {
            Some("--shot") => return shot(&args[1..]),
            Some("--uninstall") => {
                if MessageBoxW(None, w!("Remove Sidebar Dock from this PC?\n\nYour settings are kept, so reinstalling brings them back. To delete them too, click Reset settings first."), w!("Uninstall Sidebar Dock"), MB_OKCANCEL | MB_ICONQUESTION) == IDOK {
                    if let Ok(h) = FindWindowW(w!("SidebarDock"), None) { let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); Sleep(800); }
                    sys::uninstall();
                }
                return Ok(());
            }
            Some("--test-note") => { // shows a sample notification in the running dock
                if let Ok(h) = FindWindowW(w!("SidebarDock"), None) { let _ = PostMessageW(Some(h), WM_TEST, WPARAM(0), LPARAM(0)); }
                return Ok(());
            }
            Some("--status") => { // for checks: writes whether this copy is the Store package and starts at sign-in
                let _ = std::fs::write(args.get(1).map(String::as_str).unwrap_or("status.txt"), format!("packaged={} installed={} autostart={}\n", sys::packaged(), sys::is_installed(), sys::autostart()));
                return Ok(());
            }
            Some("--locate") => { // for checks: writes what Windows location returns
                let r = sys::locate().map(|(la, lo)| format!("{la:.3},{lo:.3} near {:?}", places::nearest(la, lo).map(|c| c.name)));
                let _ = std::fs::write(args.get(1).map(String::as_str).unwrap_or("locate.txt"), format!("{r:?}\n"));
                return Ok(());
            }
            Some("--wait") => Sleep(800), // started by the copy that just installed us
            _ => {}
        }
        // DOCK_TEST lets a second copy run beside the installed one while a change is being tried out.
        let _one = CreateMutexW(None, true, if std::env::var_os("DOCK_TEST").is_some() { w!("Local\\SidebarDockTest") } else { w!("Local\\SidebarDock") })?;
        if GetLastError() == ERROR_ALREADY_EXISTS { return Ok(()); }
        // Upgrading from Gads, the old name: close it, and move its install over to the new name.
        if let Ok(h) = FindWindowW(w!("GadsDock"), None) { let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); Sleep(800); }
        if sys::had_old() {
            if !sys::packaged() && !sys::is_installed() {
                if let Ok(p) = sys::install() { let _ = CloseHandle(_one); let _ = std::process::Command::new(p).arg("--wait").spawn(); return Ok(()); }
            }
            sys::remove_old();
        }
        let inst = GetModuleHandleW(None)?;
        let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: w!("SidebarDock"), hIcon: LoadIconW(Some(inst.into()), PCWSTR(1 as _)).unwrap_or_default(), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("SidebarDock"), w!("Sidebar Dock"), WS_POPUP, 0, 0, 320, 400, None, None, Some(inst.into()), None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(toast_proc), hInstance: inst.into(), lpszClassName: w!("SidebarDockToast"), ..Default::default() });
        let toast = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST, w!("SidebarDockToast"), w!("Sidebar Dock notification"), WS_POPUP, 0, 0, 320, 84, None, None, Some(inst.into()), None)?;
        let mut app = Box::new(App::new()?);
        app.hwnd = hwnd;
        sys::refresh_version();
        app.toast_hwnd = toast;
        app.taskbar_msg = RegisterWindowMessageW(w!("TaskbarCreated"));
        app.d.tick(false, true);
        let p = Box::into_raw(app);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, p as isize);
        SetWindowLongPtrW(toast, GWLP_USERDATA, p as isize);
        (*p).add_tray();
        (*p).place();
        SetTimer(Some(hwnd), 1, 1000, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
        Ok(())
    }
}

/// Opens a web page in the default browser.
pub fn open_url(url: &str) {
    let u: Vec<u16> = url.encode_utf16().chain([0]).collect();
    unsafe { let _ = ShellExecuteW(None, w!("open"), PCWSTR(u.as_ptr()), None, None, SW_SHOWNORMAL); }
}
