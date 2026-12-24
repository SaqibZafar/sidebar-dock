//! Two small pop-up windows the dock borrows when a drop-down menu is not enough: a list you can search, and a box to
//! type text in. Both block until the user finishes and return what was chosen or typed. This is the macOS twin of
//! src/picker.rs: the same looks and rules, with macOS' own text boxes. Each runs its own event loop, like a menu does,
//! so the dock keeps redrawing underneath, and neither takes the front from the program in use.
use crate::gfx::{alpha, mix, Al, Argb, Gfx};
use crate::i18n::t;
use crate::kit::*;
use crate::os::*;
use crate::ui::{Theme, BODY, META};
use objc2::runtime::Bool;
use objc2::{class, msg_send, sel};
use std::sync::Mutex;

/// One row of a searchable list: the text, a smaller line under it (may be empty), and whether it is the current choice.
#[derive(Clone, Default)]
pub struct Choice { pub label: String, pub hint: String, pub on: bool }

/// What `pick_with` can add to a plain list.
#[derive(Default)]
pub struct Extra<'a> {
    /// Section headings: the index of the first item under each heading, and the heading.
    pub heads: &'a [(usize, String)],
    /// For a list of typefaces: per item, the family to show `sample` in ("" for none). May be shorter than the items.
    pub faces: &'a [String],
    /// The words shown in each item's own typeface.
    pub sample: &'a str,
    /// Grey text in the empty search box; "Search" when empty.
    pub search: &'a str,
}

/// The longest text `prompt` accepts, in characters.
pub const MAX_TEXT: usize = 4000;

/// Colours for the pop-ups, taken from the dock's theme by `set_style`.
#[derive(Clone)]
struct Look {
    card: Argb, edge: Argb, field: Argb, field_edge: Argb, ink: Argb, ink2: Argb, dim: Argb, accent: Argb, on_accent: Argb,
    hc: bool, round: bool, family: String,
}
impl Look {
    /// The dark theme, used until the dock calls `set_style`.
    fn dark() -> Look {
        Look { card: 0xFF1B2129, edge: 0xFF3A4450, field: 0xFF12171D, field_edge: 0xFF333C47, ink: 0xFFF3F6F9, ink2: 0xFFA9B4C1, dim: 0xFF8D99A8,
            accent: 0xFF4F9EF5, on_accent: 0xFF08121F, hc: false, round: true, family: "Geist".into() }
    }
    fn from(th: &Theme, family: &str) -> Look {
        let family = family.to_string();
        if th.hc {
            return Look { card: 0xFF000000, edge: !0, field: 0xFF000000, field_edge: !0, ink: !0, ink2: !0, dim: !0, accent: th.accent, on_accent: th.on_accent, hc: true, round: false, family };
        }
        if th.light {
            return Look { card: 0xFFFFFFFF, edge: 0xFFCDD4DC, field: 0xFFF2F4F7, field_edge: 0xFFD6DCE3, ink: th.ink, ink2: th.ink2, dim: th.dim, accent: th.accent, on_accent: th.on_accent, hc: false, round: !th.flat, family };
        }
        Look { ink: th.ink, ink2: th.ink2, dim: th.dim, accent: th.accent, on_accent: th.on_accent, round: !th.flat, family, ..Look::dark() }
    }
    /// The highlight behind the row under the pointer or the keyboard.
    fn row(&self) -> Argb { if self.hc { 0xFF3A3A3A } else { mix(self.card, self.ink, 0.09) } }
}
static STYLE: Mutex<Option<Look>> = Mutex::new(None);

/// Tells the pop-ups how the dock looks: its theme and typeface. Until this is called they use the dark theme and Geist.
/// The reading direction always follows the current language (`i18n::rtl()`, which the dock mirrors itself by), so
/// `rtl` is not kept: a style set before the user switched from Urdu to English must not leave the pop-ups mirrored.
pub fn set_style(th: &Theme, family: &str, rtl: bool) {
    let _ = rtl;
    if let Ok(mut s) = STYLE.lock() { *s = Some(Look::from(th, family)); }
}
fn look() -> Look { STYLE.lock().ok().and_then(|s| s.clone()).unwrap_or_else(Look::dark) }

/// Shows a searchable list titled `title` near the pointer and returns the index of the chosen row.
pub fn pick(owner: Id, title: &str, items: &[Choice]) -> Option<usize> { pick_with(owner, title, items, &Extra::default()) }

/// `pick` with section headings and, for typefaces, a sample of each.
pub fn pick_with(_owner: Id, title: &str, items: &[Choice], x: &Extra) -> Option<usize> {
    if items.is_empty() { return None; }
    let keys = items.iter().map(|c| (c.label.to_lowercase(), c.hint.to_lowercase())).collect();
    let list = List { items: items.to_vec(), keys, heads: x.heads.to_vec(), faces: x.faces.to_vec(), sample: x.sample.to_string(), rows: vec![], tops: vec![], scroll: 0.0, sel: None, empty: true };
    let search = if x.search.is_empty() { t("Search").to_string() } else { x.search.to_string() };
    match run(Kind::Pick(list), title, &search, "") { Done::Pick(i) => Some(i), _ => None }
}
/// Asks for a line of text (or several lines when `multiline`), starting from `text`. None when cancelled.
pub fn prompt(_owner: Id, title: &str, text: &str, multiline: bool) -> Option<String> {
    match run(Kind::Prompt { multiline, hot: 0 }, title, "", text) { Done::Text(s) => Some(s), _ => None }
}

// ---- what is pure arithmetic, kept apart so it can be tested ----

/// A visible line of the list: a heading (its index in `heads`) or an item (its index in the caller's items).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Row { Head(usize), Item(usize) }
const HEAD_H: f32 = 28.0;
fn item_h(c: &Choice) -> f32 { if c.hint.is_empty() { 32.0 } else { 44.0 } }

/// The rows that match `query` (case-insensitive, in the label or the hint), with each heading kept only when
/// something under it matches.
fn filter(keys: &[(String, String)], heads: &[(usize, String)], query: &str) -> Vec<Row> {
    let q = query.trim().to_lowercase();
    let mut out = vec![];
    let mut head: Option<usize> = None;
    let mut hi = 0;
    for (i, (l, h)) in keys.iter().enumerate() {
        while hi < heads.len() && heads[hi].0 <= i { head = Some(hi); hi += 1; }
        if !q.is_empty() && !l.contains(&q) && !h.contains(&q) { continue; }
        if let Some(k) = head.take() { out.push(Row::Head(k)); }
        out.push(Row::Item(i));
    }
    out
}
/// The next item row from `from` in direction `step` (+1 or -1, or a page as ±n), skipping headings.
fn step(rows: &[Row], from: Option<usize>, step: i32) -> Option<usize> {
    let items: Vec<usize> = rows.iter().enumerate().filter(|r| matches!(r.1, Row::Item(_))).map(|r| r.0).collect();
    if items.is_empty() { return None; }
    let at = from.and_then(|f| items.iter().position(|&r| r == f));
    let k = match at { None => if step >= 0 { 0 } else { items.len() - 1 }, Some(p) => (p as i64 + step as i64).clamp(0, items.len() as i64 - 1) as usize };
    Some(items[k])
}
/// Where a pop-up of size (w, h) goes for a pointer at (x, y): beside the pointer (to its left when reading right to
/// left), below it unless there is no room, and always inside the work area `wa` with a small margin.
fn place(x: f64, y: f64, w: f64, h: f64, wa: Area, rtl: bool, m: f64) -> (f64, f64) {
    let px = if rtl { x - w + m * 2.0 } else { x - m * 2.0 };
    let mut py = y + m;
    if py + h > wa.bottom - m { py = y - h - m; }
    (px.min(wa.right - w - m).max(wa.left + m), py.min(wa.bottom - h - m).max(wa.top + m))
}
/// What goes in the text box, and what comes out: at most `MAX_TEXT` characters, "\n" line ends, one line when asked.
fn tidy(s: &str, multiline: bool) -> String {
    let s: String = s.replace("\r\n", "\n").replace(['\r', '\u{2028}', '\u{2029}'], "\n").chars().take(MAX_TEXT).collect();
    if multiline { s } else { s.replace('\n', " ") }
}

// ---- the window ----

struct List {
    items: Vec<Choice>, keys: Vec<(String, String)>, heads: Vec<(usize, String)>, faces: Vec<String>, sample: String,
    rows: Vec<Row>, tops: Vec<f32>, scroll: f32, sel: Option<usize>, empty: bool,
}
enum Kind {
    Pick(List),
    /// `hot`: 1 OK, 2 Cancel under the pointer.
    Prompt { multiline: bool, hot: u8 },
}
enum Done { No, Cancel, Pick(usize), Text(String) }

struct Pop {
    kind: Kind, win: Id, view: Id, edit: Id, g: Gfx, lk: Look, rtl: bool, s: f32, w: f32, h: f32,
    title: String, search: String, query: String, done: Done, had: bool,
}
const PICK_W: f32 = 300.0;
const PROMPT_W: f32 = 340.0;
const LIST_MAX: f32 = 420.0;
const MULTI_H: f32 = 150.0;

impl Pop {
    fn title_h(&self) -> f32 { if self.title.is_empty() { 8.0 } else { 38.0 } }
    /// The search box (pick) or the text box's frame (prompt), in dock units.
    fn field(&self) -> (f32, f32, f32, f32) {
        match &self.kind {
            Kind::Pick(_) => (8.0, self.title_h(), self.w - 16.0, 34.0),
            Kind::Prompt { multiline, .. } => (12.0, self.title_h(), self.w - 24.0, if *multiline { MULTI_H } else { 36.0 }),
        }
    }
    fn list_top(&self) -> f32 { let f = self.field(); f.1 + f.3 + 6.0 }
    fn list_h(&self) -> f32 { self.h - 6.0 - self.list_top() }
    fn buttons(&self) -> (f32, f32, f32) { let f = self.field(); (self.w - 12.0 - 84.0, self.w - 12.0 - 84.0 - 8.0 - 84.0, f.1 + f.3 + 12.0) }
    /// An event's position in dock units read left to right.
    fn unit(&self, e: Id) -> (f32, f32) { let (x, y) = at(self.win, e); (if self.rtl { self.w - x as f32 } else { x as f32 }, y as f32) }
    /// What has been typed so far.
    fn typed(&self) -> String {
        pool(|| unsafe {
            if let Kind::Prompt { multiline: true, .. } = self.kind { let s: Id = msg_send![self.edit, string]; return string(s); }
            let ed: Id = msg_send![self.edit, currentEditor];
            let s: Id = if ed.is_null() { msg_send![self.edit, stringValue] } else { msg_send![ed, string] };
            string(s)
        })
    }
    /// True while an input method (Chinese, Japanese and others) is still composing a word: its keys are its own.
    fn composing(&self) -> bool {
        unsafe {
            let ed: Id = if let Kind::Prompt { multiline: true, .. } = self.kind { self.edit } else { msg_send![self.edit, currentEditor] };
            if ed.is_null() { return false; }
            let b: Bool = msg_send![ed, hasMarkedText];
            b.as_bool()
        }
    }
    fn refilter(&mut self) {
        let q = self.query.clone();
        let Kind::Pick(l) = &mut self.kind else { return };
        l.empty = q.is_empty();
        l.rows = filter(&l.keys, &l.heads, &q);
        l.tops = tops(&l.rows, &l.items);
        l.scroll = 0.0;
        l.sel = step(&l.rows, None, 1);
        if q.is_empty() { if let Some(i) = l.rows.iter().position(|r| matches!(r, Row::Item(k) if l.items[*k].on)) { l.sel = Some(i); } }
        self.show_sel(true);
        self.redraw();
    }
    /// Scrolls so the selected row is in view; `centre` puts it in the middle (for the current choice on opening).
    fn show_sel(&mut self, centre: bool) {
        let view = self.list_h();
        let Kind::Pick(l) = &mut self.kind else { return };
        let Some(i) = l.sel else { return };
        let (top, h) = (l.tops[i], l.tops[i + 1] - l.tops[i]);
        // Keep the heading above the first item of a section in view too.
        let top = if i > 0 && matches!(l.rows[i - 1], Row::Head(_)) { l.tops[i - 1] } else { top };
        if centre { l.scroll = top - (view - h) / 2.0; }
        else if top < l.scroll { l.scroll = top; }
        else if l.tops[i + 1] > l.scroll + view { l.scroll = l.tops[i + 1] - view; }
        let max = (l.tops.last().copied().unwrap_or(0.0) - view).max(0.0);
        l.scroll = l.scroll.clamp(0.0, max);
    }
    fn scroll_by(&mut self, dy: f32) {
        let view = self.list_h();
        if let Kind::Pick(l) = &mut self.kind {
            let max = (l.tops.last().copied().unwrap_or(0.0) - view).max(0.0);
            l.scroll = (l.scroll + dy).clamp(0.0, max);
        }
        self.redraw();
    }
    fn row_at(&self, y: f32) -> Option<usize> {
        let Kind::Pick(l) = &self.kind else { return None };
        let top = self.list_top();
        if y < top || y >= top + self.list_h() { return None; }
        let y = y - top + l.scroll;
        let i = l.tops.partition_point(|&t| t <= y).checked_sub(1)?;
        matches!(l.rows.get(i), Some(Row::Item(_))).then_some(i)
    }
    fn redraw(&mut self) { self.paint(); }

    fn paint(&mut self) {
        let (pw, ph) = ((self.w * self.s).round() as i32, (self.h * self.s).round() as i32);
        if self.g.begin(pw, ph, self.s).is_err() { return; }
        self.g.set_rtl(self.rtl, self.w);
        let lk = self.lk.clone();
        let (w, h) = (self.w, self.h);
        let corner = if lk.round { 10.0 } else { 0.0 };
        self.g.fill(0.0, 0.0, w, h, corner, lk.card);
        self.g.stroke(0.0, 0.0, w, h, corner, lk.edge, 1.0);
        if !self.title.is_empty() { let s = self.title.clone(); self.g.text(&s, 14.0, 8.0, w - 28.0, 24.0, BODY, 600, lk.ink, Al::L); }
        let (fx, fy, fw, fh) = self.field();
        let r = if lk.round { 7.0 } else { 0.0 };
        self.g.fill(fx, fy, fw, fh, r, lk.field);
        self.g.stroke(fx, fy, fw, fh, r, lk.field_edge, 1.0);
        match &self.kind {
            Kind::Pick(_) => self.paint_list(),
            Kind::Prompt { .. } => self.paint_prompt(),
        }
        self.g.end();
        show_picture(self.view, &self.g, self.s as f64);
    }
    fn paint_list(&mut self) {
        let lk = self.lk.clone();
        let (fx, fy, _, fh) = self.field();
        let (w, top, view) = (self.w, self.list_top(), self.list_h());
        self.g.icon('\u{E721}', fx + 8.0, fy, 18.0, fh, 13.0, lk.dim);
        let Kind::Pick(l) = &self.kind else { return };
        if l.empty { let s = self.search.clone(); self.g.text(&s, fx + 36.0, fy, w - 2.0 * fx - 46.0, fh, BODY, 400, lk.dim, Al::L); }
        let Kind::Pick(l) = &self.kind else { return };
        let (scroll, sel, total) = (l.scroll, l.sel, l.tops.last().copied().unwrap_or(0.0));
        if l.rows.is_empty() { let s = t("Nothing matches"); self.g.text(s, 14.0, top + 10.0, w - 28.0, 28.0, BODY, 400, lk.dim, Al::C); return; }
        // Only the rows in view are drawn, so a list of two thousand typefaces costs no more than one of ten.
        let first = l.tops.partition_point(|&t| t <= scroll).saturating_sub(1);
        let mut shown = vec![];
        for i in first..l.rows.len() {
            let y = top + l.tops[i] - scroll;
            if y >= top + view { break; }
            shown.push((i, y, l.tops[i + 1] - l.tops[i], l.rows[i]));
        }
        let home = self.lk.family.clone();
        self.g.clip(0.0, top, w, view);
        for (i, y, rh, row) in shown {
            let Kind::Pick(l) = &self.kind else { break };
            match row {
                Row::Head(k) => {
                    let s = l.heads.get(k).map(|h| h.1.to_uppercase()).unwrap_or_default();
                    self.g.text(&s, 14.0, y + 10.0, w - 28.0, rh - 12.0, 10.5, 600, lk.dim, Al::L);
                }
                Row::Item(k) => {
                    let Some(c) = l.items.get(k).cloned() else { continue };
                    let face = l.faces.get(k).cloned().unwrap_or_default();
                    let sample = l.sample.clone();
                    if sel == Some(i) {
                        self.g.fill(6.0, y + 1.0, w - 12.0, rh - 2.0, if lk.round { 6.0 } else { 0.0 }, lk.row());
                        if lk.hc { self.g.stroke(6.0, y + 1.0, w - 12.0, rh - 2.0, 0.0, lk.accent, 1.0); }
                    }
                    let mut right = 14.0;
                    if c.on { self.g.icon('\u{E73E}', w - 14.0 - 16.0, y, 16.0, rh, 12.0, lk.accent); right += 22.0; }
                    let mut lw = w - 14.0 - right;
                    let wt = if c.on { 600 } else { 400 };
                    if !face.is_empty() && !sample.is_empty() {
                        // The sample gets what the name and hint leave free, so they are not cut for it.
                        let need = self.g.width(&c.label, BODY, wt).max(self.g.width(&c.hint, META, 400));
                        self.g.set_family(&face);
                        let sw = self.g.width(&sample, 15.0, 400);
                        // A sample that would be cut is left out rather than shown half.
                        if sw <= lw - need - 12.0 {
                            self.g.text(&sample, w - right - sw, y, sw, rh, 15.0, 400, lk.ink, Al::R);
                            lw -= sw + 8.0;
                        }
                        self.g.set_family(&home);
                    }
                    if c.hint.is_empty() { self.g.text(&c.label, 14.0, y, lw, rh, BODY, wt, lk.ink, Al::L); }
                    else {
                        self.g.text(&c.label, 14.0, y + 5.0, lw, 18.0, BODY, wt, lk.ink, Al::L);
                        self.g.text(&c.hint, 14.0, y + 23.0, lw, 15.0, META, 400, lk.ink2, Al::L);
                    }
                }
            }
        }
        self.g.unclip();
        if total > view {
            let th = (view * view / total).max(24.0);
            let ty = top + (view - th) * (scroll / (total - view));
            self.g.fill(w - 5.0, ty, 3.0, th, 1.5, alpha(lk.ink, 0.28));
        }
    }
    fn paint_prompt(&mut self) {
        let lk = self.lk.clone();
        let Kind::Prompt { multiline, hot } = self.kind else { return };
        let (ok, cancel, by) = self.buttons();
        if multiline { self.g.text(t("Ctrl+Enter to finish"), 14.0, by, cancel - 22.0, 30.0, META, 400, lk.dim, Al::L); }
        let r = if lk.round { 7.0 } else { 0.0 };
        self.g.fill(cancel, by, 84.0, 30.0, r, if hot == 2 { lk.row() } else { mix(lk.card, lk.ink, 0.05) });
        self.g.stroke(cancel, by, 84.0, 30.0, r, lk.field_edge, 1.0);
        self.g.text(t("Cancel"), cancel, by, 84.0, 30.0, BODY, 600, lk.ink, Al::C);
        self.g.fill(ok, by, 84.0, 30.0, r, if hot == 1 { mix(lk.accent, lk.ink, 0.15) } else { lk.accent });
        self.g.text(t("OK"), ok, by, 84.0, 30.0, BODY, 600, lk.on_accent, Al::C);
    }
    fn finish(&mut self, ok: bool) {
        self.done = match (&self.kind, ok) {
            (_, false) => Done::Cancel,
            (Kind::Pick(l), true) => match l.sel.and_then(|i| l.rows.get(i)) { Some(Row::Item(k)) => Done::Pick(*k), _ => return },
            (Kind::Prompt { multiline, .. }, true) => Done::Text(tidy(&self.typed(), *multiline)),
        };
    }
    fn focus(&self) { unsafe { let _: Bool = msg_send![self.win, makeFirstResponder: self.edit]; } }

    /// Looks at each event before it is delivered. True when it was handled here and must not be delivered.
    fn event(&mut self, e: Id) -> bool {
        let (kind, win): (usize, Id) = unsafe { (msg_send![e, type], msg_send![e, window]) };
        let ours = win == self.win;
        match kind {
            // A click anywhere else in this program (on the dock) closes the pop-up, as a menu would.
            1 | 3 | 25 if !ours => { self.finish(false); true }
            1 => {
                let (x, y) = self.unit(e);
                let (fx, fy, fw, fh) = self.field();
                if x >= fx && x < fx + fw && y >= fy && y < fy + fh { return false; }
                let (ok_x, cancel_x, by) = self.buttons();
                match &mut self.kind {
                    Kind::Pick(_) => if let Some(i) = self.row_at(y) { if let Kind::Pick(l) = &mut self.kind { l.sel = Some(i); } self.finish(true); },
                    Kind::Prompt { .. } => { let on = |bx: f32| x >= bx && x < bx + 84.0 && y >= by && y < by + 30.0; if on(ok_x) { self.finish(true); } else if on(cancel_x) { self.finish(false); } }
                }
                true
            }
            5 if ours => {
                let (x, y) = self.unit(e);
                let (ok, cancel, by) = self.buttons();
                let inside = x >= 0.0 && x < self.w;
                match &mut self.kind {
                    Kind::Pick(_) => if let Some(i) = self.row_at(y).filter(|_| inside) { if let Kind::Pick(l) = &mut self.kind { if l.sel != Some(i) { l.sel = Some(i); self.redraw(); } } },
                    Kind::Prompt { hot, .. } => {
                        let now = if y >= by && y < by + 30.0 { if x >= ok && x < ok + 84.0 { 1 } else if x >= cancel && x < cancel + 84.0 { 2 } else { 0 } } else { 0 };
                        if now != *hot { *hot = now; self.redraw(); }
                    }
                }
                false
            }
            22 if ours && matches!(self.kind, Kind::Pick(_)) => { self.scroll_by(-wheel(e, 24.0)); true }
            10 if ours || win.is_null() => self.key(e),
            _ => false,
        }
    }
    fn key(&mut self, e: Id) -> bool {
        let (code, flags): (u16, usize) = unsafe { (msg_send![e, keyCode], msg_send![e, modifierFlags]) };
        let (ctrl, cmd) = (flags & 1 << 18 != 0, flags & 1 << 20 != 0);
        if self.composing() { return false; }
        let multiline = matches!(self.kind, Kind::Prompt { multiline: true, .. });
        match code {
            53 => { self.finish(false); true }
            // No other control to move to, and a one-line box would only beep.
            48 if !multiline => true,
            36 | 76 if !multiline || ctrl || cmd => { self.finish(true); true }
            125 | 126 | 116 | 121 if matches!(self.kind, Kind::Pick(_)) => {
                let page = (self.list_h() / 36.0).max(1.0) as i32;
                let d = match code { 126 => -1, 125 => 1, 116 => -page, _ => page };
                if let Kind::Pick(l) = &mut self.kind { l.sel = step(&l.rows, l.sel, d); }
                self.show_sel(false);
                self.redraw();
                true
            }
            // The dock has no menu bar of its own, which is where these would otherwise come from.
            _ if cmd => {
                let s: Id = unsafe { msg_send![e, characters] };
                let shift = flags & 1 << 17 != 0;
                let what = match string(s).to_lowercase().as_str() { "a" => sel!(selectAll:), "c" => sel!(copy:), "v" => sel!(paste:), "x" => sel!(cut:), "z" if shift => sel!(redo:), "z" => sel!(undo:), "w" => { self.finish(false); return true } _ => return false };
                unsafe { let _: Bool = msg_send![app(), sendAction: what, to: NIL, from: NIL]; }
                true
            }
            _ => false,
        }
    }
}
/// How far an event scrolls, in points, up positive. A mouse wheel's notch counts as `line` at least.
pub fn wheel(e: Id, line: f32) -> f32 {
    let (d, fine): (f64, Bool) = unsafe { (msg_send![e, scrollingDeltaY], msg_send![e, hasPreciseScrollingDeltas]) };
    if fine.as_bool() { d as f32 } else if d == 0.0 { 0.0 } else { (d.signum() * (d.abs() * line as f64 * 0.7).clamp(line as f64, line as f64 * 8.0)) as f32 }
}
/// Where each row starts, with one more entry for where the last one ends.
fn tops(rows: &[Row], items: &[Choice]) -> Vec<f32> {
    let mut y = 0.0;
    let mut out = Vec::with_capacity(rows.len() + 1);
    for r in rows {
        out.push(y);
        y += match r { Row::Head(_) => HEAD_H, Row::Item(k) => items.get(*k).map_or(32.0, item_h) };
    }
    out.push(y);
    out
}
fn colour(c: Argb) -> Id { let f = |s: u32| (c >> s & 255) as f64 / 255.0; unsafe { msg_send![class!(NSColor), colorWithSRGBRed: f(16), green: f(8), blue: f(0), alpha: f(24)] } }

fn run(kind: Kind, title: &str, search: &str, text: &str) -> Done {
    let lk = look();
    let rtl = crate::i18n::rtl();
    let Ok(mut g) = Gfx::new() else { return Done::Cancel };
    g.set_family(&lk.family);
    let needs_own = lk.family != "Geist" || matches!(&kind, Kind::Pick(l) if l.faces.iter().any(|f| !f.is_empty()));
    if needs_own { let _ = g.load_fonts(&crate::sys::font_files()); }
    let (px, py) = pointer();
    let all = screens();
    let Some(wa) = all.iter().find(|s| s.all.has(px, py)).or(all.first()).map(|s| s.work) else { return Done::Cancel };
    let multiline = matches!(kind, Kind::Prompt { multiline: true, .. });
    let w = match kind { Kind::Pick(_) => PICK_W, _ => PROMPT_W };
    let win = panel(true);
    let view = view();
    let mut p = Pop { kind, win, view, edit: NIL, g, lk: lk.clone(), rtl, s: 2.0, w, h: 100.0, title: title.to_string(), search: search.to_string(), query: String::new(), done: Done::No, had: false };
    // Height: the whole list up to a limit (it never changes while typing, so the window doesn't jump), or the prompt.
    let (room, title_h) = (wa.h() as f32 - 16.0, p.title_h());
    p.h = match &mut p.kind {
        Kind::Pick(l) => {
            l.rows = filter(&l.keys, &l.heads, "");
            l.tops = tops(&l.rows, &l.items);
            let content = l.tops.last().copied().unwrap_or(0.0).clamp(64.0, LIST_MAX);
            (title_h + 34.0 + 6.0 + content + 6.0).min(room)
        }
        Kind::Prompt { .. } => { let f = p.field(); f.1 + f.3 + 12.0 + 30.0 + 12.0 }
    };
    p.h = p.h.round();
    if let Kind::Pick(l) = &mut p.kind { l.sel = l.rows.iter().position(|r| matches!(r, Row::Item(k) if l.items[*k].on)).or_else(|| step(&l.rows, None, 1)); }
    p.show_sel(true);
    let (x, y) = place(px, py, p.w as f64, p.h as f64, wa, rtl, 8.0);
    pool(|| unsafe {
        let _: () = msg_send![win, setLevel: LEVEL_POPUP];
        let _: () = msg_send![win, setCollectionBehavior: 1usize << 8 | 1]; // on every Space, full-screen ones too
        let _: () = msg_send![win, setHasShadow: Bool::YES];
        set_frame(win, Area { left: x, top: y, right: x + p.w as f64, bottom: y + p.h as f64 });
        // Light or dark, so the caret and the selection suit the colours.
        appearance(win, crate::gfx::luma(lk.card) < 0.5);
        let bounds = rect(0.0, 0.0, p.w as f64, p.h as f64);
        let holder: Id = msg_send![class!(NSView), alloc];
        let holder: Id = msg_send![holder, initWithFrame: bounds];
        let _: () = msg_send![holder, setWantsLayer: Bool::YES];
        let _: () = msg_send![win, setContentView: holder];
        let _: Id = msg_send![holder, autorelease];
        let _: () = msg_send![view, setFrame: bounds];
        let _: () = msg_send![holder, addSubview: view];
        let (fx, fy, fw, fh) = p.field();
        // Where the text box goes, mirrored when reading right to left. AppKit's y runs up.
        let spot = |x: f32, y: f32, w: f32, h: f32| rect((if rtl { p.w - x - w } else { x }) as f64, (p.h - y - h) as f64, w as f64, h as f64);
        let font: Id = msg_send![class!(NSFont), systemFontOfSize: 13.0f64];
        // "Right" is 1 on an Intel Mac and 2 on Apple silicon.
        let align = match (rtl, cfg!(target_arch = "x86_64")) { (false, _) => 0isize, (_, true) => 1, _ => 2 };
        let dir = if rtl { 1isize } else { 0 };
        let start = ns(&tidy(text, multiline));
        if multiline {
            let s: Id = msg_send![class!(NSScrollView), alloc];
            let s: Id = msg_send![s, initWithFrame: spot(fx + 6.0, fy + 6.0, fw - 12.0, fh - 12.0)];
            let _: () = msg_send![s, setDrawsBackground: Bool::NO];
            let _: () = msg_send![s, setHasVerticalScroller: Bool::YES];
            let _: () = msg_send![s, setAutohidesScrollers: Bool::YES];
            let size: Extent = msg_send![s, contentSize];
            let t: Id = msg_send![class!(NSTextView), alloc];
            let t: Id = msg_send![t, initWithFrame: rect(0.0, 0.0, size.w, size.h)];
            let _: () = msg_send![t, setMinSize: Extent { w: 0.0, h: size.h }];
            let _: () = msg_send![t, setMaxSize: Extent { w: 1e7, h: 1e7 }];
            let _: () = msg_send![t, setVerticallyResizable: Bool::YES];
            let _: () = msg_send![t, setHorizontallyResizable: Bool::NO];
            let _: () = msg_send![t, setAutoresizingMask: 2usize];
            let _: () = msg_send![t, setRichText: Bool::NO];
            let _: () = msg_send![t, setDrawsBackground: Bool::NO];
            let _: () = msg_send![t, setAllowsUndo: Bool::YES];
            let _: () = msg_send![t, setAutomaticQuoteSubstitutionEnabled: Bool::NO];
            let _: () = msg_send![t, setAutomaticDashSubstitutionEnabled: Bool::NO];
            let _: () = msg_send![t, setFont: font];
            let _: () = msg_send![t, setTextColor: colour(lk.ink)];
            let _: () = msg_send![t, setInsertionPointColor: colour(lk.ink)];
            let _: () = msg_send![t, setBaseWritingDirection: dir];
            let _: () = msg_send![t, setString: start.id()];
            let _: () = msg_send![s, setDocumentView: t];
            let _: () = msg_send![holder, addSubview: s];
            let _: Id = msg_send![s, autorelease];
            let _: Id = msg_send![t, autorelease];
            p.edit = t;
        } else {
            let (x, w) = if matches!(p.kind, Kind::Pick(_)) { (fx + 34.0, fw - 34.0 - 10.0) } else { (fx + 8.0, fw - 16.0) };
            let t: Id = msg_send![class!(NSTextField), alloc];
            let t: Id = msg_send![t, initWithFrame: spot(x, fy + (fh - 17.0) / 2.0, w, 17.0)];
            let _: () = msg_send![t, setBezeled: Bool::NO];
            let _: () = msg_send![t, setBordered: Bool::NO];
            let _: () = msg_send![t, setDrawsBackground: Bool::NO];
            let _: () = msg_send![t, setFocusRingType: 1usize];
            let _: () = msg_send![t, setFont: font];
            let _: () = msg_send![t, setTextColor: colour(lk.ink)];
            let _: () = msg_send![t, setAlignment: align];
            let _: () = msg_send![t, setBaseWritingDirection: dir];
            let cell: Id = msg_send![t, cell];
            let _: () = msg_send![cell, setUsesSingleLineMode: Bool::YES];
            let _: () = msg_send![cell, setScrollable: Bool::YES];
            let _: () = msg_send![t, setStringValue: start.id()];
            let _: () = msg_send![holder, addSubview: t];
            let _: Id = msg_send![t, autorelease];
            p.edit = t;
        }
        p.s = backing(win) as f32;
        p.paint();
        let _: () = msg_send![win, makeKeyAndOrderFront: NIL];
        let _: () = msg_send![win, invalidateShadow];
        p.focus();
        if !text.is_empty() { let _: () = msg_send![p.edit, selectAll: NIL]; }
    });
    p.query = p.typed();
    let first = p.query.clone();
    let began = std::time::Instant::now();
    while matches!(p.done, Done::No) {
        pool(|| unsafe {
            let until: Id = msg_send![class!(NSDate), dateWithTimeIntervalSinceNow: 0.15f64];
            let mode = ns("kCFRunLoopDefaultMode");
            let e: Id = msg_send![app(), nextEventMatchingMask: usize::MAX, untilDate: until, inMode: mode.id(), dequeue: Bool::YES];
            if !e.is_null() && !p.event(e) { let _: () = msg_send![app(), sendEvent: e]; }
            if !matches!(p.done, Done::No) { return; }
            // Switching to another program closes the pop-up, as it would a menu, unless something has been typed in it:
            // that waits for its button, so a program that comes to the front by itself does not lose a note.
            let key: Bool = msg_send![win, isKeyWindow];
            if key.as_bool() { p.had = true; }
            else if matches!(p.kind, Kind::Prompt { .. }) && p.typed() != first {}
            // A change of front that was already on its way when the pop-up opened: take the keyboard back.
            else if p.had && began.elapsed().as_millis() < 1000 { let _: () = msg_send![win, makeKeyAndOrderFront: NIL]; }
            else if p.had { p.finish(false); return; }
            else if !p.had && began.elapsed().as_secs() > 20 { p.finish(false); return; } // never got the keyboard
            let q = p.typed();
            if q != p.query { p.query = q; if matches!(p.kind, Kind::Pick(_)) { p.refilter(); } }
        });
    }
    unsafe {
        let _: () = msg_send![win, orderOut: NIL];
        let _: () = msg_send![win, close];
        let _: () = msg_send![view, release];
        let _: () = msg_send![win, release];
    }
    std::mem::replace(&mut p.done, Done::Cancel)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn keys(v: &[(&str, &str)]) -> Vec<(String, String)> { v.iter().map(|(a, b)| (a.to_lowercase(), b.to_lowercase())).collect() }

    #[test]
    fn filters_in_label_and_hint_case_insensitively() {
        let k = keys(&[("Noto Nastaliq Urdu", "Nastaliq"), ("Gulzar", "Nastaliq, lighter"), ("Segoe UI", "Windows default"), ("Inter", "")]);
        let heads = vec![(0, "Recommended".to_string()), (2, "On this PC".to_string())];
        assert_eq!(filter(&k, &heads, ""), vec![Row::Head(0), Row::Item(0), Row::Item(1), Row::Head(1), Row::Item(2), Row::Item(3)]);
        assert_eq!(filter(&k, &heads, "NASTA"), vec![Row::Head(0), Row::Item(0), Row::Item(1)]);
        assert_eq!(filter(&k, &heads, "windows"), vec![Row::Head(1), Row::Item(2)]);
        assert_eq!(filter(&k, &heads, "  inter "), vec![Row::Head(1), Row::Item(3)]);
        assert!(filter(&k, &heads, "zzz").is_empty());
        // Non-Latin text matches too, and a heading past the end of the items is ignored.
        let k = keys(&[("Ελληνικά", ""), ("ÉCOLE", "")]);
        assert_eq!(filter(&k, &[(5, "x".into())], "école"), vec![Row::Item(1)]);
        assert_eq!(filter(&k, &[], "λλη"), vec![Row::Item(0)]);
    }
    #[test]
    fn keys_step_over_headings() {
        let rows = vec![Row::Head(0), Row::Item(0), Row::Item(1), Row::Head(1), Row::Item(2)];
        assert_eq!(step(&rows, None, 1), Some(1));
        assert_eq!(step(&rows, None, -1), Some(4));
        assert_eq!(step(&rows, Some(2), 1), Some(4));
        assert_eq!(step(&rows, Some(4), 1), Some(4));
        assert_eq!(step(&rows, Some(1), -1), Some(1));
        assert_eq!(step(&rows, Some(1), 50), Some(4));
        assert_eq!(step(&rows, Some(4), -50), Some(1));
        assert_eq!(step(&[Row::Head(0)], None, 1), None);
        assert_eq!(step(&[], Some(3), 1), None);
    }
    #[test]
    fn row_heights() {
        let items = vec![Choice { label: "a".into(), ..Default::default() }, Choice { label: "b".into(), hint: "h".into(), on: true }];
        assert_eq!(tops(&[Row::Head(0), Row::Item(0), Row::Item(1), Row::Item(9)], &items), vec![0.0, 28.0, 60.0, 104.0, 136.0]);
        assert_eq!(tops(&[], &items), vec![0.0]);
    }
    #[test]
    fn stays_inside_the_work_area() {
        let wa = Area { left: 0.0, top: 0.0, right: 1920.0, bottom: 1040.0 };
        assert_eq!(place(500.0, 300.0, 300.0, 400.0, wa, false, 8.0), (484.0, 308.0));
        assert_eq!(place(500.0, 300.0, 300.0, 400.0, wa, true, 8.0), (216.0, 308.0));
        assert_eq!(place(1910.0, 900.0, 300.0, 400.0, wa, false, 8.0), (1612.0, 492.0));
        assert_eq!(place(100.0, 100.0, 300.0, 2000.0, wa, false, 8.0).1, 8.0);
    }
    #[test]
    fn typed_text_is_tidied() {
        assert_eq!(tidy("a\nb\r\nc", true), "a\nb\nc");
        assert_eq!(tidy("a\nb", false), "a b");
        assert_eq!(tidy(&"é".repeat(MAX_TEXT + 50), true).chars().count(), MAX_TEXT);
    }
}
