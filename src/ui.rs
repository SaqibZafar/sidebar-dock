//! The dock's frame: theme, header, the grid that places widgets, arrange mode, the settings page and the
//! clickable zones everything leaves behind. The widgets themselves are in `src/widgets`.
use crate::data::Hist;
use crate::gfx::*;
use crate::i18n::{self, n, t, tf};
use crate::prayer;
use crate::sys::{Look, Mode, ACCENTS, COLORS};
use crate::widgets::{self, Size, KINDS, R};
use crate::{App, Note};

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    Menu, Settings, Sort(bool), Ask(String), Kill(String), Cancel, PublicIp, Mode(Mode), Look(Look), Tint(i32), Edge(bool), Monitor, Cols,
    /// Shows or hides a widget.
    Widget(usize),
    /// Arrange mode on or off; then dragging, resizing (by CORNER, WIDTH or HEIGHT) or renumbering the widget at that place in the layout.
    Arrange, Drag(usize), Resize(usize, u8), Order(usize),
    /// A click inside a widget: its kind and a code of its own choosing.
    W(usize, u32),
    Theme(usize), Style(usize), Zoom(usize), Lang, Numerals, Anim,
    City, Country, Locate(bool), Relocate, LocSettings, Method, School, Adjust(usize, i32), ResetAdjust, Hijri(i32), Font, ClockCol(usize), DateCol(usize), Accent(usize),
    H24, Secs, ResetSettings, Azan, Alert(usize), Sound, TestNote, Low, Auto, Install, Uninstall, Quit, Profile(usize), Repo,
    /// Whether other programs' windows make room for the dock. Windows does that by itself.
    #[cfg(target_os = "macos")]
    Room,
}

/// One column of the grid, the gap between cards, and the margin at the bar's edges.
pub const COLW: f32 = 149.0;
pub const GAP: f32 = 6.0;
pub const X: f32 = 8.0;
/// The bar's width for a number of columns: 165, 320, 475 or 630.
pub fn bar_w(cols: usize) -> f32 { 2.0 * X + cols as f32 * COLW + (cols as f32 - 1.0) * GAP }
/// The settings page is always this wide; a one-column bar widens to it while settings are open.
pub const SET_W: f32 = 320.0;
/// Content left edge and width inside a settings card.
pub const IX: f32 = X + 12.0;
pub const IW: f32 = SET_W - 2.0 * X - 24.0;
const SW: f32 = SET_W - 2.0 * X;
// Type roles: one family, six sizes.
pub const META: f32 = 11.5;
pub const BODY: f32 = 12.5;
pub const VALUE: f32 = 14.0;
pub const TITLE: f32 = 18.0;
pub const FIGURE: f32 = 29.0;
const CLOCK: f32 = 52.0;

/// The colours and shapes of the current theme and style. Widgets take every colour from here.
#[derive(Clone, Copy, Default)]
pub struct Theme {
    /// Main text, secondary text, and the faintest text.
    pub ink: Argb, pub ink2: Argb, pub dim: Argb,
    /// The empty part of a bar or ring.
    pub track: Argb,
    /// The user's accent, a lighter or darker version for links, and text drawn on the accent.
    pub accent: Argb, pub link: Argb, pub on_accent: Argb,
    /// Amber means hot or nearly full. Teal, violet and red are the other data colours.
    pub amber: Argb, pub teal: Argb, pub violet: Argb, pub red: Argb,
    /// A card's fill and outline.
    pub card: Argb, pub line: Argb,
    /// A small control at rest and under the pointer; the trough of a segmented control and its selected part.
    pub field: Argb, pub hover: Argb, pub well: Argb, pub sel: Argb,
    /// The highlight on a sky-coloured card, such as the next prayer, and the text on it.
    pub pill: Argb, pub pill_ink: Argb,
    pub radius: f32, pub light: bool, pub hc: bool, pub flat: bool, pub minimal: bool,
    bg0: Argb, bg1: Argb, edge: Argb,
}

pub fn rate(b: f32) -> String {
    let k = b / 1024.0;
    if k < 10.0 { format!("{k:.1} KB/s") } else if k < 1000.0 { format!("{k:.0} KB/s") } else if k < 10240.0 { format!("{:.1} MB/s", k / 1024.0) } else { format!("{:.0} MB/s", k / 1024.0) }
}
pub fn bytes(b: u64) -> String {
    let m = b as f64 / 1048576.0;
    if m < 1000.0 { format!("{m:.0} MB") } else if m < 102400.0 { format!("{:.1} GB", m / 1024.0) } else if m < 1024000.0 { format!("{:.0} GB", m / 1024.0) } else { format!("{:.1} TB", m / 1048576.0) }
}

/// How a card is resized: by a corner, by a side edge (its width), or by its bottom edge (its height).
pub const CORNER: u8 = 1;
pub const WIDTH: u8 = 2;
pub const HEIGHT: u8 = 3;
/// The size a card takes while an edge is dragged: `how` is CORNER, WIDTH or HEIGHT, `w` and `h` the outline the
/// pointer has made, and `height(size, width)` the widget's height at each size. Small is one column wide; medium and
/// large are two columns wide, large being taller. A side edge only chooses narrow or wide, keeping medium or large as
/// it was; the bottom edge picks the nearest height; a corner weighs both.
pub fn fit(now: Size, how: u8, w: f32, h: f32, height: impl Fn(Size, f32) -> f32) -> Size {
    let wide = 2.0 * COLW + GAP;
    let narrow = w < (COLW + wide) / 2.0;
    let near = |sizes: &[Size], score: &dyn Fn(Size) -> f32| sizes.iter().copied().fold((f32::MAX, now), |b, s| { let v = score(s); if v < b.0 - 0.01 { (v, s) } else { b } }).1;
    let width_of = |s: Size| if s == Size::S { COLW } else { wide };
    match how {
        WIDTH => if narrow { Size::S } else if now == Size::S { Size::M } else { now },
        HEIGHT => near(&[Size::S, Size::M, Size::L], &|s| (height(s, width_of(s)) - h).abs()),
        _ => near(&[Size::S, Size::M, Size::L], &|s| (width_of(s) - w).abs() / COLW + (height(s, width_of(s)) - h).abs() / 70.0),
    }
}
/// A widget being moved (resize 0) or resized. `side` is 1 when the edge held is on the right of the screen, -1 on the left.
#[derive(Clone, Copy)]
pub struct Drag { pub i: usize, pub resize: u8, pub side: f32, pub from: (f32, f32), pub grab: (f32, f32), pub was: R, pub moved: bool,
    /// The kind of the widget the dragged one last changed places with, so it does not swap back and forth while the pointer stays on it.
    pub over: Option<usize> }

impl App {
    /// A time of day in the chosen clock style, without AM/PM: "3:25" or "15:25", in the language's digits.
    pub fn hm(&self, m: f64) -> String {
        n(&if self.cfg.h24 { let m = (m as i64).rem_euclid(1440); format!("{:02}:{:02}", m / 60, m % 60) } else { prayer::clock(m) })
    }
    /// The same with AM/PM where the clock uses it: "3:25 PM" or "15:25".
    pub fn hm_full(&self, m: f64) -> String {
        if self.cfg.h24 { self.hm(m) } else { format!("{} {}", self.hm(m), if (m as i64).rem_euclid(1440) < 720 { t("AM") } else { t("PM") }) }
    }
    /// The Hijri date in the current language, such as "9 Rajab 1448".
    pub fn hijri_text(&self) -> String {
        let s = prayer::hijri(self.date, self.cfg.hijri);
        let mut p: Vec<&str> = s.split(' ').collect();
        if p.len() < 3 { return s; }
        let (y, d) = (p.pop().unwrap(), p.remove(0));
        tf("{0} {1} {2}", &[&n(d), t(&p.join(" ")), &n(y)])
    }
    /// Makes a box clickable and says whether the pointer is on it. Coordinates are the ones used for drawing.
    pub fn zone(&mut self, x: f32, y: f32, w: f32, h: f32, a: Act) -> bool {
        let hot = self.hover.as_ref() == Some(&a);
        let (dx, dy) = self.g.shift();
        self.zones.push((self.g.mx(x, w) + dx, y + dy, w, h, a));
        hot
    }
    /// A clickable box inside a widget: a click calls the widget's `click` with `code`.
    pub fn wz(&mut self, kind: usize, code: u32, x: f32, y: f32, w: f32, h: f32) -> bool { self.zone(x, y, w, h, Act::W(kind, code)) }
    /// The theme for the current settings. Called once at the start of every paint.
    pub fn theme(&self) -> Theme {
        let c = &self.cfg;
        let hc = c.theme == 3 || (c.theme == 2 && self.win.1);
        let light = !hc && (c.theme == 1 || (c.theme == 2 && self.win.0));
        let (flat, minimal) = (c.style == 1 || hc, c.style == 2 && !hc);
        let (solid, desk) = (c.look == Look::Solid || hc, c.mode == Mode::Desktop);
        // How dark the glass is. The middle step keeps text readable even over a white wallpaper.
        let a: f32 = if solid { 1.0 } else { [0.50, 0.64, 0.80][c.tint as usize] + if c.look == Look::Clear && c.mode == Mode::Window { 0.18 } else { 0.0 } };
        let acc = ACCENTS[c.accent].1;
        let radius = if flat { 0.0 } else { 10.0 };
        if hc {
            return Theme { ink: !0, ink2: !0, dim: !0, track: 0xFF5A5A5A, accent: 0xFFFFE600, link: 0xFFFFE600, on_accent: 0xFF000000, amber: 0xFFFFE600, teal: 0xFF3FF23F, violet: 0xFFFFE600, red: 0xFFFF6B6B,
                card: 0xFF000000, line: !0, field: 0xFF2A2A2A, hover: 0xFF505050, well: 0xFF2A2A2A, sel: 0xFF6A6A6A, pill: 0xFFFFE600, pill_ink: 0xFF000000, radius, light: false, hc, flat, minimal, bg0: 0xFF000000, bg1: 0xFF000000, edge: !0 };
        }
        if light {
            let card = if flat { 0xFFFFFFFF } else { alpha(0xFFFFFFFF, if solid { 1.0 } else { 0.80 }) };
            return Theme { ink: 0xFF141A22, ink2: 0xFF4A5766, dim: 0xFF667383, track: 0x1C101822, accent: mix(acc, 0xFF000000, 0.22), link: mix(acc, 0xFF000000, 0.36), on_accent: 0xFFFFFFFF,
                amber: 0xFFC77E00, teal: 0xFF178A5B, violet: 0xFF7C5CD6, red: 0xFFC8443B, card: if desk && !solid { alpha(0xFFF4F6F9, a.max(0.7)) } else { card }, line: if flat { 0 } else { 0x1C101822 },
                field: 0x14101822, hover: 0x26101822, well: 0x16101822, sel: 0xFFFFFFFF, pill: 0xFFFFFFFF, pill_ink: 0xFF151B3D, radius, light, hc, flat, minimal,
                bg0: alpha(0xFFEEF1F5, a.max(0.62)), bg1: alpha(0xFFE6EAF0, a.max(0.62)), edge: 0x24101822 };
        }
        let card = match (desk, solid, flat) { (true, true, _) => 0xF5171D25, (true, false, _) => alpha(0xFF0F141B, a), (_, true, true) => 0xFF1A2029, (_, true, _) => 0xFF1B2129, (_, _, true) => 0x16FFFFFF, _ => 0x10FFFFFF };
        let (ink2, dim) = if solid { (0xFFA9B4C1, 0xFF8D99A8) } else { (0xFFC6D0DB, 0xFF9DA9B7) };
        Theme { ink: 0xFFF3F6F9, ink2, dim, track: 0x1CFFFFFF, accent: acc, link: mix(acc, 0xFFFFFFFF, 0.45), on_accent: 0xFF08121F, amber: 0xFFF0B429, teal: 0xFF35B88F, violet: 0xFFA78BFA, red: 0xFFE5534B,
            card, line: if flat { 0 } else if solid { 0x10FFFFFF } else { 0x1EFFFFFF }, field: 0x1CFFFFFF, hover: 0x34FFFFFF, well: 0x50000000, sel: 0x2BFFFFFF, pill: 0xFFFFFFFF, pill_ink: 0xFF151B3D,
            radius, light, hc, flat, minimal, bg0: alpha(if flat { 0xFF0F1318 } else { 0xFF12171E }, a), bg1: alpha(if flat { 0xFF0F1318 } else { 0xFF0D1116 }, a), edge: if solid { 0xFF36404C } else { 0x38FFFFFF } }
    }
    /// A card's background in the current theme and style. Call it first in a widget's `paint`.
    pub fn card(&mut self, r: R) {
        self.cards.push(r);
        let th = self.th;
        if th.minimal && self.cfg.mode != Mode::Desktop { self.g.fill(r.x + 4.0, r.y - GAP / 2.0, r.w - 8.0, 1.0, 0.0, alpha(th.ink2, 0.22)); return; }
        self.g.fill(r.x, r.y, r.w, r.h, th.radius, th.card);
        if th.line != 0 && !th.minimal { self.g.stroke(r.x, r.y, r.w, r.h, th.radius, th.line, 1.0); }
    }
    /// A card filled with a colour that runs from `top` to `bottom`, for the prayer and weather cards. Text on it is white.
    pub fn sky_card(&mut self, r: R, top: Argb, bottom: Argb) {
        self.cards.push(r);
        if self.th.hc { self.g.fill(r.x, r.y, r.w, r.h, 0.0, 0xFF000000); self.g.stroke(r.x, r.y, r.w, r.h, 0.0, !0, 1.0); return; }
        let o = if self.cfg.look == Look::Solid { 1.0 } else { 0.86 };
        let rad = if self.th.flat { 0.0 } else { 10.0 };
        self.g.grad(r.x, r.y, r.w, r.h, rad, alpha(top, o), alpha(bottom, o), false);
        if !self.th.flat { self.g.stroke(r.x, r.y, r.w, r.h, rad, 0x1CFFFFFF, 1.0); }
    }
    /// A small history chart. `up` draws above the baseline, `!up` mirrors below it.
    pub fn spark(&self, h: &Hist, x: f32, base: f32, w: f32, ht: f32, max: f32, c: Argb, up: bool) {
        let k = (h.len() - 1) as f32;
        let p: Vec<_> = h.iter().enumerate().map(|(i, q)| { let d = (q / max).min(1.0) * ht; v(x + i as f32 / k * w, if up { base - d } else { base + d }) }).collect();
        self.g.line(&p, c, 1.4, Some(base));
    }
    /// A small label above a point, kept inside the card `r`.
    pub fn tip(&mut self, s: &str, cx: f32, bottom: f32, r: R) {
        let w = self.g.width(s, META, 600) + 14.0;
        let x = (cx - w / 2.0).clamp(r.x + 2.0, (r.x + r.w - w - 2.0).max(r.x + 2.0));
        self.g.fill(x, bottom - 21.0, w, 20.0, 5.0, 0xFF080B0F);
        self.g.stroke(x, bottom - 21.0, w, 20.0, 5.0, 0xFF3A4552, 1.0);
        self.g.text(s, x, bottom - 21.0, w, 20.0, META, 600, 0xFFF3F6F9, Al::C);
    }
    /// Columns the bar has, and its width in dock units. Settings need two columns' width.
    pub fn cols(&self) -> usize { self.cfg.cols.clamp(1, 4) }
    pub fn lw(&self) -> f32 { let w = bar_w(self.cols()); if self.settings { w.max(SET_W) } else { w } }
    fn slim(&self) -> bool { self.lw() < 250.0 }
    /// The header's height: taller on a one-column bar, where the date goes under the clock.
    pub fn head(&self) -> f32 { if self.slim() { 96.0 } else { 80.0 } }

    pub fn paint(&mut self, h: f32) {
        self.zones.clear();
        self.cards.clear();
        i18n::set(&self.cfg.lang, self.cfg.numerals == 1);
        self.th = self.theme();
        let (th, w, head) = (self.th, self.lw(), self.head());
        self.view = (head, h);
        self.g.set_family(&self.cfg.font());
        let plain = (!i18n::latin(&self.cfg.lang)).then(|| self.cfg.kv.get("font.en").cloned().unwrap_or_else(|| "Geist".into()));
        self.g.set_plain(plain.as_deref());
        self.g.set_rtl(i18n::rtl(), w);
        self.g.shadow = !th.light && !th.hc && self.cfg.look != Look::Solid && (self.cfg.look == Look::Clear || self.cfg.tint == 0);
        if self.cfg.mode != Mode::Desktop {
            let r = if self.cfg.mode == Mode::Window { 8.0 } else { 0.0 };
            self.g.grad(0.0, 0.0, w, h, r, th.bg0, th.bg1, false);
            if r > 0.0 { self.g.stroke(0.0, 0.0, w, h, r, th.edge, 1.0); }
            else { let k = self.g.ltr(0.0, w); self.g.fill(if self.cfg.right { 0.0 } else { w - 1.0 }, 0.0, 1.0, h, 0.0, alpha(th.ink, 0.11)); self.g.unltr(k); }
        } else { let was = self.th.minimal; self.th.minimal = false; self.card(R { x: X, y: 4.0, w: w - 2.0 * X, h: head - 10.0 }); self.th.minimal = was; }
        self.header();
        self.g.clip(0.0, head, w, h - head);
        // Content scrolled under the header must not be clickable there.
        let keep = self.zones.len();
        if self.settings { self.settings_page(h) } else { self.page(h) }
        for z in &mut self.zones[keep..] { if z.1 < head { z.3 -= head - z.1; z.1 = head; } }
        self.g.unclip();
        if self.snap {
            self.g.fill(0.0, 0.0, w, h, 12.0, alpha(th.accent, 0.2));
            self.g.stroke(0.0, 0.0, w, h, 12.0, th.accent, 2.0);
            let bw = (w - 24.0).min(180.0);
            self.g.fill((w - bw) / 2.0, h / 2.0 - 18.0, bw, 36.0, 18.0, th.accent);
            self.g.text(t("Release to pin here"), (w - bw) / 2.0, h / 2.0 - 18.0, bw, 36.0, if bw < 170.0 { META } else { VALUE }, 600, th.on_accent, Al::C);
        }
    }

    /// Redraws only the cards that have something moving, over the last full frame. Everything else on the dock is
    /// left exactly as it was, which is what keeps animation cheap.
    pub fn paint_moving(&mut self, h: f32) {
        let (th, w, head) = (self.th, self.lw(), self.head());
        let (zones, cards) = (self.zones.len(), self.cards.len());
        for (i, r, size) in self.placed.clone() {
            let Some(&(kind, _)) = self.cfg.layout.get(i) else { continue };
            let (top, bottom) = (r.y.max(head), (r.y + r.h).min(h));
            if bottom <= top || !(KINDS[kind].animated)(self) { continue; }
            self.g.clip(r.x, top, r.w, bottom - top);
            self.g.wipe();
            // The bar's own background shows at a card's rounded corners, so it goes back first.
            if self.cfg.mode != Mode::Desktop { self.g.grad(0.0, 0.0, w, h, if self.cfg.mode == Mode::Window { 8.0 } else { 0.0 }, th.bg0, th.bg1, false); }
            (KINDS[kind].paint)(self, r, size);
            self.g.unclip();
        }
        // The click zones and card outlines of the full frame still stand.
        self.zones.truncate(zones);
        self.cards.truncate(cards);
    }

    fn header(&mut self) {
        let (th, w, slim) = (self.th, self.lw(), self.slim());
        let tm = self.hm(self.now);
        let col = if th.light || th.hc { th.ink } else { COLORS[self.cfg.clock_col].1 };
        let date_col = if th.light || th.hc { th.ink } else { COLORS[self.cfg.date_col].1 };
        let size = if slim { 36.0 } else { CLOCK };
        let tw = self.g.width(&tm, size, 500);
        let (d, hj) = (self.date_text.clone(), self.hijri_text());
        let ampm = if self.now < 720.0 { t("AM") } else { t("PM") };
        // The clock keeps its digits in order in every language, so it is drawn left to right and placed at the start edge.
        let cx = if slim { 12.0 } else { 16.0 };
        let k = self.g.ltr(cx, tw + 34.0);
        if slim {
            self.g.text(&tm, cx, 4.0, tw + 6.0, 44.0, size, 500, col, Al::L);
            if !self.cfg.h24 { self.g.text(ampm, cx + tw + 4.0, 26.0, 30.0, 16.0, META, 500, th.ink2, Al::L); }
        } else {
            self.g.text(&tm, cx, 6.0, tw + 6.0, 64.0, size, 500, col, Al::L);
            if self.cfg.secs { let s = ((self.now * 60.0).floor() as i64).rem_euclid(60); self.g.text(&n(&format!("{s:02}")), cx + tw + 4.0, 23.0, 30.0, 18.0, BODY, 600, alpha(col, 0.8), Al::L); }
            if !self.cfg.h24 { self.g.text(ampm, cx + tw + 4.0, 43.0, 30.0, 18.0, BODY, 500, th.ink2, Al::L); }
        }
        self.g.unltr(k);
        if slim {
            self.g.text(&d, 12.0, 50.0, w - 24.0, 17.0, BODY, 600, date_col, Al::L);
            self.g.text(&hj, 12.0, 67.0, w - 24.0, 16.0, META, 400, th.ink2, Al::L);
        } else {
            let (dx, dw) = (w - 164.0, 146.0);
            self.g.text(&d, dx, 37.0, dw, 17.0, BODY, 600, date_col, Al::R);
            self.g.text(&hj, dx, 53.0, dw, 16.0, META, 400, th.ink2, Al::R);
        }
        let m = match self.cfg.mode { Mode::Pinned => '\u{E718}', Mode::Desktop => '\u{E7F4}', Mode::Window => '\u{E8A7}' };
        let second = if self.arrange { ('\u{E73E}', Act::Arrange) } else { (if self.settings { '\u{E711}' } else { '\u{E713}' }, Act::Settings) };
        let (bs, by) = if slim { (24.0, 4.0) } else { (28.0, 7.0) };
        for (i, (c, a)) in [(m, Act::Menu), second].into_iter().enumerate() {
            let bx = w - (if slim { 54.0 } else { 72.0 }) + i as f32 * (bs + 2.0);
            let done = a == Act::Arrange;
            let hot = self.zone(bx, by, bs, bs, a);
            if done { self.g.fill(bx, by, bs, bs, 6.0, th.accent); } else if hot { self.g.fill(bx, by, bs, bs, 6.0, th.hover); }
            self.g.icon(c, bx, by, bs, bs, if slim { 12.0 } else { 14.0 }, if done { th.on_accent } else if hot { th.ink } else { th.ink2 });
        }
    }

    /// Where every widget goes: its place in the layout list, its box (y measured from the top of the content) and the
    /// size it is drawn at. Cards are placed in order, each as high up as it fits, like bricks dropped into columns.
    pub fn layout(&self, room: f32) -> (Vec<(usize, R, Size)>, f32) {
        let cols = self.cols();
        let place = |extra: f32| -> (Vec<(usize, R, Size)>, f32) {
            let mut bottom = vec![0.0f32; cols];
            let mut out = vec![];
            for (i, &(kind, size)) in self.cfg.layout.iter().enumerate() {
                let size = if cols == 1 { Size::S } else { size };
                let span = if size == Size::S { 1 } else { 2 };
                let w = span as f32 * COLW + (span as f32 - 1.0) * GAP;
                let mut h = (KINDS[kind].height)(self, size, w);
                if kind == widgets::APPS && size != Size::S { h += extra; }
                let (mut best, mut at) = (0, f32::MAX);
                for c in 0..=cols - span { let y = bottom[c..c + span].iter().cloned().fold(0.0, f32::max); if y < at - 0.5 { best = c; at = y; } }
                for b in &mut bottom[best..best + span] { *b = at + h + GAP; }
                out.push((i, R { x: X + best as f32 * (COLW + GAP), y: at, w, h }, size));
            }
            (out, bottom.into_iter().fold(0.0, f32::max))
        };
        let (out, total) = place(0.0);
        // The app list takes whatever height is left, so no space goes unused. On the desktop it stays compact.
        let spare = room - total;
        let grows = spare > 1.0 && self.cfg.mode != Mode::Desktop && self.cfg.layout.iter().any(|e| e.0 == widgets::APPS && e.1 != Size::S) && cols > 1;
        if grows { place(spare) } else { (out, total) }
    }

    fn page(&mut self, h: f32) {
        let (th, head) = (self.th, self.head());
        let (placed, total) = self.layout(h - head - 2.0);
        self.page_max = (total + 2.0 - (h - head)).max(0.0);
        self.page_scroll = self.page_scroll.clamp(0.0, self.page_max);
        let top = head - self.page_scroll;
        self.placed = placed.iter().map(|&(i, r, s)| (i, R { y: r.y + top, ..r }, s)).collect();
        if self.cfg.layout.is_empty() {
            let w = self.lw();
            self.g.para(t("No widgets are on the dock. Open settings to add some."), X + 8.0, head + 20.0, w - 2.0 * X - 16.0, 80.0, BODY, 400, th.ink2);
            return;
        }
        let dragging = self.drag.filter(|d| d.moved && d.resize == 0);
        let free = !self.arrange && self.drag.is_none_or(|d| !d.moved);
        let cols = self.cols();
        for (i, r, size) in self.placed.clone() {
            if r.y + r.h < head || r.y > h { continue; }
            let kind = self.cfg.layout[i].0;
            let keep = self.zones.len();
            // Outside arrange mode a card can still be picked up by any part that is not a button: this zone goes
            // in first, so the widget's own zones, added after it, win.
            if free { self.zone(r.x, r.y, r.w, r.h, Act::Drag(i)); }
            if dragging.is_some_and(|d| d.i == i) {
                // The card being dragged leaves an outline where it will land.
                self.g.fill(r.x, r.y, r.w, r.h, 10.0, alpha(th.accent, 0.12));
                self.g.stroke(r.x, r.y, r.w, r.h, 10.0, th.accent, 1.5);
            } else { (KINDS[kind].paint)(self, r, size); }
            if self.arrange {
                self.zones.truncate(keep);
                self.zone(r.x, r.y, r.w, r.h, Act::Drag(i));
                if dragging.is_some_and(|d| d.i == i) { continue; }
                self.g.stroke(r.x, r.y, r.w, r.h, th.radius, alpha(th.ink, 0.45), 1.0);
                // The order number, and a corner to resize by.
                let label = n(&(i + 1).to_string());
                let bw = (self.g.width(&label, 10.5, 700) + 9.0).max(17.0);
                // The number sits on the card's corner, clear of its title.
                let hot = self.zone(r.x - 6.0, r.y - 6.0, bw + 4.0, 21.0, Act::Order(i));
                self.g.fill(r.x - 5.0, r.y - 5.0, bw, 17.0, 8.5, if hot { mix(th.accent, !0, 0.2) } else { th.accent });
                self.g.text(&label, r.x - 5.0, r.y - 5.0, bw, 16.0, 10.5, 700, th.on_accent, Al::C);
                if cols > 1 { for k in 0..2 { let o = 4.0 + k as f32 * 4.0; self.g.line(&[v(r.x + r.w - o, r.y + r.h - 3.0), v(r.x + r.w - 3.0, r.y + r.h - o)], alpha(th.ink, 0.8), 1.5, None); } }
            }
            if cols > 1 && (free || self.arrange) && !dragging.is_some_and(|d| d.i == i) { self.edges(i, r); }
        }
        if let Some(d) = dragging {
            // The dragged card follows the pointer, drawn last so it is on top.
            if let Some(&(i, r, size)) = self.placed.iter().find(|p| p.0 == d.i) {
                let (mx, my) = self.mouse;
                // The pointer is in window coordinates; `at` is where the card's left edge is on screen.
                let at = mx - d.grab.0;
                let to = R { x: self.g.mx(at, r.w), y: my - d.grab.1, ..r };
                let keep = self.zones.len();
                self.g.fill(to.x + 2.0, to.y + 5.0, to.w, to.h, 10.0, 0x55000000);
                self.g.fill(to.x, to.y, to.w, to.h, th.radius, if th.light { 0xFFFFFFFF } else { 0xFF232B36 });
                (KINDS[self.cfg.layout[i].0].paint)(self, to, size);
                self.g.stroke(to.x, to.y, to.w, to.h, th.radius, th.accent, 1.5);
                self.zones.truncate(keep);
            }
        }
        if self.arrange {
            // The handle on the bar's inner edge: drag it to make the bar slimmer or wider.
            let w = self.lw();
            let k = self.g.ltr(0.0, w);
            self.g.fill(if self.cfg.right { 0.0 } else { w - 5.0 }, h / 2.0 - 26.0, 5.0, 52.0, 2.5, th.accent);
            self.g.unltr(k);
        }
    }

    /// The edges a card is resized by, like a window's: either side for its width, the bottom for its height, and the
    /// bottom corners for both. Each reaches a little into the gap beside the card. The edge under the pointer lights up.
    fn edges(&mut self, i: usize, r: R) {
        let (a, o) = (4.0, 3.0); // how far an edge reaches into the card, and out of it
        let zones = [
            (r.x - o, r.y + 10.0, a + o, r.h - 20.0, WIDTH), (r.x + r.w - a, r.y + 10.0, a + o, r.h - 20.0, WIDTH),
            (r.x + 10.0, r.y + r.h - a, r.w - 20.0, a + o, HEIGHT),
            (r.x - o, r.y + r.h - 10.0, 10.0 + o, 10.0 + o, CORNER), (r.x + r.w - 10.0, r.y + r.h - 10.0, 10.0 + o, 10.0 + o, CORNER),
        ];
        for (x, y, w, h, k) in zones {
            // Both sides share one action, so only the side under the pointer, or the one being dragged, lights up.
            let sx = self.g.mx(x, w);
            let side = if sx + w / 2.0 > self.g.mx(r.x, r.w) + r.w / 2.0 { 1.0 } else { -1.0 };
            let (mx, my) = self.mouse;
            let under = self.zone(x, y, w, h, Act::Resize(i, k)) && mx >= sx && mx < sx + w && my >= y && my < y + h;
            if under || self.drag.is_some_and(|d| d.i == i && d.resize == k && (k == HEIGHT || d.side == side)) {
                let c = self.th.accent;
                match k {
                    WIDTH => self.g.fill(if x < r.x { r.x - 1.0 } else { r.x + r.w - 1.0 }, r.y + 12.0, 2.0, r.h - 24.0, 1.0, c),
                    HEIGHT => self.g.fill(r.x + 12.0, r.y + r.h - 1.0, r.w - 24.0, 2.0, 1.0, c),
                    _ => { self.g.fill(r.x + 12.0, r.y + r.h - 1.0, r.w - 24.0, 2.0, 1.0, c); self.g.fill(if x < r.x { r.x - 1.0 } else { r.x + r.w - 1.0 }, r.y + 12.0, 2.0, r.h - 24.0, 1.0, c); }
                }
            }
        }
    }

    // ---- settings ----
    /// A settings card at `y`, `h` tall. Widgets call this from their `settings` function.
    pub fn s_card(&mut self, y: f32, h: f32) { self.card(R { x: X, y, w: SW, h }); }
    pub fn s_title(&mut self, s: &str, y: f32) { let ink = self.th.ink; self.g.text(s, IX, y + 8.0, IW, 18.0, BODY, 600, ink, Al::L); }
    /// A button; `primary` fills it with the accent colour.
    pub fn s_button(&mut self, s: &str, x: f32, y: f32, w: f32, a: Act, primary: bool) {
        let th = self.th;
        let hot = self.zone(x, y, w, 28.0, a);
        let c = if primary { th.accent } else { th.field };
        self.g.fill(x, y, w, 28.0, 6.0, if hot { if primary { mix(c, !0, 0.14) } else { th.hover } } else { c });
        self.g.text(s, x, y, w, 27.0, BODY, 600, if primary { th.on_accent } else { th.ink }, Al::C);
    }
    /// A row of choices where one is selected: (label, action, selected).
    pub fn s_seg(&mut self, y: f32, o: &[(&str, Act, bool)]) {
        let th = self.th;
        self.g.fill(IX, y, IW, 28.0, 7.0, th.well);
        let bw = (IW - 4.0) / o.len() as f32;
        for (i, (l, a, on)) in o.iter().enumerate() {
            let bx = IX + 2.0 + i as f32 * bw;
            let hot = self.zone(bx, y, bw, 28.0, a.clone());
            if *on { self.g.fill(bx, y + 2.0, bw, 24.0, 5.0, th.sel); }
            self.g.text(l, bx + 2.0, y, bw - 4.0, 27.0, if o.len() > 3 { META } else { BODY }, if *on { 600 } else { 400 }, if *on || hot { th.ink } else { th.ink2 }, Al::C);
        }
    }
    /// A label with its current value, which opens a list or a box to change it.
    pub fn s_pick(&mut self, l: &str, val: &str, y: f32, a: Act) {
        let th = self.th;
        let hot = self.zone(IX + 90.0, y, IW - 90.0, 28.0, a);
        self.g.text(l, IX, y, 90.0, 28.0, BODY, 400, th.ink, Al::L);
        self.g.text(val, IX + 90.0, y, IW - 90.0 - 18.0, 28.0, BODY, 600, if hot { th.ink } else { th.link }, Al::R);
        self.g.icon('\u{E70D}', IX + IW - 14.0, y + 1.0, 14.0, 28.0, 9.0, th.ink2);
    }
    /// A label with an on/off switch.
    pub fn s_toggle(&mut self, l: &str, on: bool, y: f32, a: Act) {
        let th = self.th;
        self.zone(IX, y, IW, 28.0, a);
        self.g.text(l, IX, y, IW - 44.0, 28.0, BODY, 400, th.ink, Al::L);
        let x = IX + IW - 36.0;
        if on { self.g.fill(x, y + 5.0, 36.0, 18.0, 9.0, th.accent); self.g.dot(x + 27.0, y + 14.0, 6.0, th.on_accent); }
        else { self.g.stroke(x, y + 5.0, 36.0, 18.0, 9.0, th.dim, 1.0); self.g.dot(x + 9.0, y + 14.0, 5.0, th.ink2); }
    }
    /// An on/off chip, used in grids of choices such as the widget list. `live` is false when a master switch is off.
    pub fn s_chip(&mut self, l: &str, on: bool, live: bool, x: f32, y: f32, w: f32, a: Act) {
        let th = self.th;
        let hot = self.zone(x, y, w, 26.0, a);
        self.g.fill(x, y, w, 26.0, 6.0, if on && live { alpha(th.accent, if th.light { 0.2 } else { 0.33 }) } else if on { alpha(th.accent, 0.14) } else if hot { th.hover } else { th.field });
        self.g.icon(if on { '\u{E73E}' } else { '\u{E710}' }, x + 5.0, y, 16.0, 26.0, 10.5, if on && live { th.link } else { th.ink2 });
        self.g.text(l, x + 25.0, y, w - 28.0, 25.0, if w < 100.0 { META } else { BODY }, if on { 600 } else { 400 }, if on && live { th.ink } else { th.ink2 }, Al::L);
    }

    fn settings_page(&mut self, h: f32) {
        let head = self.head();
        let top = head - self.page_scroll;
        let mut y = top;
        let c = self.cfg.clone();
        let th = self.th;
        let inst = crate::sys::is_installed();
        // Position
        #[cfg(target_os = "macos")]
        let ph = 163.0 + self.room_rows();
        #[cfg(windows)]
        let ph = 163.0;
        self.s_card(y, ph);
        self.s_title(t("Position"), y);
        self.s_seg(y + 30.0, &[(t("Pinned"), Act::Mode(Mode::Pinned), c.mode == Mode::Pinned), (t("On desktop"), Act::Mode(Mode::Desktop), c.mode == Mode::Desktop), (t("Window"), Act::Mode(Mode::Window), c.mode == Mode::Window)]);
        self.s_seg(y + 64.0, &[(t("Left edge"), Act::Edge(false), !c.right), (t("Right edge"), Act::Edge(true), c.right)]);
        let mon = self.monitor_name();
        self.s_pick(t("Screen"), &mon, y + 97.0, Act::Monitor);
        let cols = n(&self.cols().to_string());
        self.s_pick(t("Width"), &if self.cols() == 1 { tf("{0} column", &[&cols]) } else { tf("{0} columns", &[&cols]) }, y + 128.0, Act::Cols);
        #[cfg(target_os = "macos")]
        self.draw_room(y + 159.0);
        y += ph + GAP;
        // Appearance
        let glass = c.look != Look::Solid;
        let ah = 204.0 + if glass { 34.0 } else { 0.0 };
        self.s_card(y, ah);
        self.s_title(t("Appearance"), y);
        self.s_seg(y + 30.0, &[(t("Dark"), Act::Theme(0), c.theme == 0), (t("Light"), Act::Theme(1), c.theme == 1), (t("Windows"), Act::Theme(2), c.theme == 2), (t("Contrast"), Act::Theme(3), c.theme == 3)]);
        self.s_seg(y + 64.0, &[(t("Cards"), Act::Style(0), c.style == 0), (t("Flat"), Act::Style(1), c.style == 1), (t("Minimal"), Act::Style(2), c.style == 2)]);
        self.s_seg(y + 98.0, &[(&n("100%"), Act::Zoom(0), c.zoom == 0), (&n("115%"), Act::Zoom(1), c.zoom == 1), (&n("130%"), Act::Zoom(2), c.zoom == 2)]);
        self.s_seg(y + 132.0, &[(t("Solid"), Act::Look(Look::Solid), !glass), (t("Frosted"), Act::Look(Look::Frosted), c.look == Look::Frosted), (t("Clear"), Act::Look(Look::Clear), c.look == Look::Clear)]);
        if glass { self.s_seg(y + 166.0, &[(t("Light tint"), Act::Tint(0), c.tint == 0), (t("Medium"), Act::Tint(1), c.tint == 1), (t("Dark tint"), Act::Tint(2), c.tint == 2)]); }
        self.s_toggle(t("Animation"), c.anim, y + ah - 36.0, Act::Anim);
        y += ah + GAP;
        // Language
        let lang = i18n::LANGS.iter().find(|l| l.0 == c.lang).unwrap_or(&i18n::LANGS[0]);
        let lh = if lang.3 != 0 { 131.0 } else { 100.0 };
        self.s_card(y, lh);
        self.s_title(t("Language"), y);
        self.s_pick(t("Language"), lang.1, y + 29.0, Act::Lang);
        self.s_pick(t("Font"), &c.font(), y + 60.0, Act::Font);
        if lang.3 != 0 { self.s_pick(t("Numerals"), if c.numerals == 1 { "0123456789" } else { t("Follow language") }, y + 91.0, Act::Numerals); }
        y += lh + GAP;
        // Clock and text: colours and clock style.
        let ch = 190.0;
        self.s_card(y, ch);
        self.s_title(t("Clock and text"), y);
        for (k, (label, cur)) in [(t("Time colour"), c.clock_col), (t("Date colour"), c.date_col), (t("Accent"), c.accent)].into_iter().enumerate() {
            let ry = y + 31.0 + k as f32 * 30.0;
            self.g.text(label, IX, ry, 100.0, 26.0, BODY, 400, th.ink, Al::L);
            let colors: Vec<Argb> = if k == 2 { ACCENTS.iter().map(|a| a.1).collect() } else { COLORS.iter().map(|a| a.1).collect() };
            let count = colors.len();
            for (i, col) in colors.into_iter().enumerate() {
                let cx = IX + IW - 11.0 - (count - 1 - i) as f32 * 26.0;
                let act = match k { 0 => Act::ClockCol(i), 1 => Act::DateCol(i), _ => Act::Accent(i) };
                let hot = self.zone(cx - 12.0, ry, 24.0, 26.0, act);
                if i == cur { self.g.dot(cx, ry + 13.0, 11.0, th.ink); self.g.dot(cx, ry + 13.0, 9.0, if th.light { 0xFFFFFFFF } else { 0xFF0E1218 }); }
                else if hot { self.g.dot(cx, ry + 13.0, 10.5, alpha(th.ink, 0.33)); }
                self.g.dot(cx, ry + 13.0, 7.5, col);
            }
        }
        self.s_toggle(t("24-hour clock"), c.h24, y + 123.0, Act::H24);
        self.s_toggle(t("Show seconds"), c.secs, y + 153.0, Act::Secs);
        y += ch + GAP;
        // Widgets: what is on the dock.
        let rows = KINDS.len().div_ceil(2) as f32;
        let wh = 30.0 + rows * 30.0 + 40.0;
        self.s_card(y, wh);
        self.s_title(t("Widgets"), y);
        for (i, k) in KINDS.iter().enumerate() {
            let (bx, by, bw) = (IX + (i % 2) as f32 * (IW / 2.0 + 3.0), y + 30.0 + (i / 2) as f32 * 30.0, IW / 2.0 - 3.0);
            self.s_chip(t(k.name), c.has(i), true, bx, by, bw, Act::Widget(i));
        }
        self.s_button(t("Arrange widgets"), IX, y + wh - 38.0, IW, Act::Arrange, false);
        y += wh + GAP;
        // Each widget on the dock adds its own settings.
        let mut seen = vec![];
        for (kind, _) in c.layout.iter() { if !seen.contains(kind) { seen.push(*kind); y += (KINDS[*kind].settings)(self, y); } }
        // Notifications
        let nh = 226.0;
        self.s_card(y, nh);
        self.s_title(t("Notifications"), y);
        self.s_toggle(t("5 minutes before and at azan"), c.azan, y + 29.0, Act::Azan);
        let cw = (IW - 8.0) / 3.0;
        for i in 0..6 {
            let (bx, by) = (IX + (i % 3) as f32 * (cw + 4.0), y + 61.0 + (i / 3) as f32 * 30.0);
            self.s_chip(t(prayer::NAMES[i]), c.alert[i], c.azan, bx, by, cw, Act::Alert(i));
        }
        self.s_toggle(t("Play a sound"), c.sound, y + 123.0, Act::Sound);
        self.s_toggle(t("When a drive has under 10% free"), c.low, y + 153.0, Act::Low);
        self.s_button(t("Show a test notification"), IX, y + 189.0, IW, Act::TestNote, false);
        y += nh + GAP;
        // App
        let ih = if inst { 134.0 } else { 154.0 };
        self.s_card(y, ih);
        self.s_title(t("App"), y);
        if inst {
            self.s_toggle(t("Start when I sign in to Windows"), self.auto, y + 29.0, Act::Auto);
            if crate::sys::packaged() { self.s_button(t("Quit"), IX, y + 62.0, IW, Act::Quit, false); }
            else {
                self.s_button(t("Uninstall"), IX, y + 62.0, IW / 2.0 - 3.0, Act::Uninstall, false);
                self.s_button(t("Quit"), IX + IW / 2.0 + 3.0, y + 62.0, IW / 2.0 - 3.0, Act::Quit, false);
            }
        } else {
            self.g.text(t("Installs for you only and starts when you sign in."), IX, y + 26.0, IW, 18.0, META, 400, th.ink2, Al::L);
            self.s_button(t("Install on this PC"), IX, y + 49.0, IW, Act::Install, true);
            self.s_button(t("Quit"), IX, y + 82.0, IW, Act::Quit, false);
        }
        self.s_button(t("Reset settings"), IX, y + ih - 38.0, IW, Act::ResetSettings, false);
        y += ih + GAP;
        // About: copyright, source, contributors, version.
        let names = contributors();
        let mut tags = Vec::new();
        let (mut tx, mut ty) = (IX, 0.0f32);
        for (i, name) in names.iter().enumerate() {
            let tw = (self.g.width(name, META, 600) + 22.0).min(IW);
            if tx > IX && tx + tw > IX + IW { tx = IX; ty += 28.0; }
            tags.push((i, tx, ty, tw));
            tx += tw + 6.0;
        }
        let rows = if names.is_empty() { 0.0 } else { ty + 24.0 };
        let kh = 122.0 + rows + 34.0;
        self.s_card(y, kh);
        self.s_title(t("About"), y);
        self.g.text("\u{A9} 2026 M Saqib Zafar", IX, y + 29.0, IW, 18.0, META, 400, th.ink2, Al::L);
        self.g.text(t("Released under the MIT License."), IX, y + 45.0, IW, 18.0, META, 400, th.ink2, Al::L);
        let src = t("Source code on GitHub");
        let sw = self.g.width(src, META, 600) + 4.0;
        let hot = self.zone(IX, y + 67.0, sw, 20.0, Act::Repo);
        self.g.text(src, IX, y + 65.0, sw, 22.0, META, 600, if hot { th.ink } else { th.link }, Al::L);
        self.g.fill(IX, y + 92.0, IW, 1.0, 0.0, th.track);
        self.g.text(t("Contributors"), IX, y + 98.0, IW, 18.0, BODY, 600, th.ink, Al::L);
        for (i, bx, by, bw) in tags {
            let by = y + 122.0 + by;
            let hot = self.zone(bx, by, bw, 24.0, Act::Profile(i));
            self.g.fill(bx, by, bw, 24.0, 12.0, alpha(th.accent, if hot { 0.33 } else { 0.16 }));
            self.g.text(names[i], bx, by, bw, 23.0, META, 600, if hot { th.ink } else { th.link }, Al::C);
        }
        self.g.text(&n(concat!("Sidebar Dock ", env!("CARGO_PKG_VERSION"))), IX, y + kh - 26.0, IW, 18.0, META, 400, th.dim, Al::C);
        y += kh + GAP + 2.0;
        self.page_max = (y - top - (h - head)).max(0.0);
        self.page_scroll = self.page_scroll.min(self.page_max);
    }
    /// The notification card, `w` wide. `shown` 0..1 is how far it has slid up; `left` 0..1 is the time bar.
    pub fn paint_toast(&mut self, note: &Note, w: f32, h: f32, shown: f32, left: f32) {
        let ch = h - GAP;
        let y = GAP * 0.5 + (1.0 - shown) * h;
        let (cw, ix, iw) = (w - 2.0 * X, X + 12.0, w - 2.0 * X - 24.0);
        self.g.shadow = false;
        self.g.set_family(&self.cfg.font());
        let plain = (!i18n::latin(&self.cfg.lang)).then(|| self.cfg.kv.get("font.en").cloned().unwrap_or_else(|| "Geist".into()));
        self.g.set_plain(plain.as_deref());
        self.g.set_rtl(i18n::rtl(), w);
        self.g.fill(X, y, cw, ch, 12.0, 0xFA171C24);
        self.g.grad(X, y, cw, ch, 12.0, alpha(note.accent, 0.16), 0x00000000, true);
        self.g.stroke(X, y, cw, ch, 12.0, 0x2EFFFFFF, 1.0);
        let slim = w < 250.0;
        let tx = if slim { ix } else { self.g.dot(ix + 19.0, y + ch / 2.0, 19.0, alpha(note.accent, 0.22)); self.g.icon(note.icon, ix, y + ch / 2.0 - 19.0, 38.0, 38.0, 17.0, note.accent); ix + 50.0 };
        self.g.text(&note.title, tx, y + 15.0, iw - (tx - ix) - 20.0, 22.0, if slim { BODY } else { 15.5 }, 600, 0xFFF3F6F9, Al::L);
        self.g.text(&note.body, tx, y + 38.0, iw - (tx - ix) - 2.0, 18.0, META, 400, 0xFFC6D0DB, Al::L);
        self.g.icon('\u{E711}', X + cw - 30.0, y + 8.0, 22.0, 22.0, 9.0, 0xFF9DA9B7);
        if left > 0.0 { self.g.fill(tx, y + ch - 11.0, (iw - (tx - ix) - 2.0) * left, 2.0, 1.0, alpha(note.accent, 0.8)); }
    }
}

/// GitHub accounts that have contributed to the project, from assets/contributors.txt.
/// The release workflow refreshes that file from GitHub's public contributors list, so the
/// app itself never goes online for it. Only valid GitHub user names are kept.
pub fn contributors() -> Vec<&'static str> {
    include_str!("../assets/contributors.txt").lines().map(str::trim)
        .filter(|n| !n.is_empty() && n.len() <= 39 && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A widget 62 tall when small, 100 medium and 200 large.
    fn hh(s: Size, _: f32) -> f32 { match s { Size::S => 62.0, Size::M => 100.0, Size::L => 200.0 } }
    const WIDE: f32 = 2.0 * COLW + GAP;
    #[test]
    fn side_edge_only_changes_width() {
        assert_eq!(fit(Size::M, WIDTH, 160.0, 100.0, hh), Size::S);
        assert_eq!(fit(Size::L, WIDTH, 200.0, 200.0, hh), Size::S);
        assert_eq!(fit(Size::S, WIDTH, 280.0, 62.0, hh), Size::M);
        assert_eq!(fit(Size::L, WIDTH, WIDE + 40.0, 200.0, hh), Size::L, "widening a large card keeps it large");
        assert_eq!(fit(Size::M, WIDTH, 240.0, 100.0, hh), Size::M, "short of half way it stays");
    }
    #[test]
    fn bottom_edge_picks_the_nearest_height() {
        assert_eq!(fit(Size::M, HEIGHT, WIDE, 180.0, hh), Size::L);
        assert_eq!(fit(Size::L, HEIGHT, WIDE, 110.0, hh), Size::M);
        assert_eq!(fit(Size::M, HEIGHT, WIDE, 40.0, hh), Size::S, "pushed up past medium it becomes small");
        assert_eq!(fit(Size::S, HEIGHT, COLW, 90.0, hh), Size::M);
    }
    #[test]
    fn corner_weighs_both() {
        assert_eq!(fit(Size::M, CORNER, COLW, 62.0, hh), Size::S);
        assert_eq!(fit(Size::S, CORNER, WIDE, 210.0, hh), Size::L);
        assert_eq!(fit(Size::S, CORNER, WIDE, 100.0, hh), Size::M);
    }
    #[test]
    fn contributors_are_listed() {
        let c = super::contributors();
        assert!(c.contains(&"SaqibZafar"));
        assert!(c.iter().all(|n| !n.contains('/')));
    }
    #[test]
    fn bar_widths() { assert_eq!(super::bar_w(1), 165.0); assert_eq!(super::bar_w(2), 320.0); assert_eq!(super::bar_w(4), 630.0); }
}
