//! Core Graphics and Core Text drawing into a bitmap that becomes the window's picture. It offers the same calls as the
//! Windows drawing layer (src/gfx.rs), so the widgets draw the same on both.
use crate::os::*;
use objc2::{class, msg_send};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;

pub type Argb = u32;
pub fn alpha(c: Argb, a: f32) -> Argb { (c & 0xFFFFFF) | (((c >> 24) as f32 * a.clamp(0.0, 1.0)) as u32) << 24 }
pub fn mix(a: Argb, b: Argb, t: f32) -> Argb {
    let f = |s: u32| { let (x, y) = ((a >> s & 255) as f32, (b >> s & 255) as f32); ((x + (y - x) * t).round() as u32) << s };
    f(24) | f(16) | f(8) | f(0)
}
/// How bright a colour looks, 0 to 1.
pub fn luma(c: Argb) -> f32 { ((c >> 16 & 255) as f32 * 0.299 + (c >> 8 & 255) as f32 * 0.587 + (c & 255) as f32 * 0.114) / 255.0 }
#[allow(non_snake_case)]
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Vector2 { pub X: f32, pub Y: f32 }
pub fn v(x: f32, y: f32) -> Vector2 { Vector2 { X: x, Y: y } }

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Al { L, C, R }

pub static GEIST: &[u8] = include_bytes!("../../assets/Geist.ttf");
/// How the Mac's own typeface is listed. It has no family name programs may ask for, so it is made another way.
pub const SYSTEM_FONT: &str = "San Francisco";

/// True when the text has Hebrew or Arabic-script letters (Arabic, Persian, Urdu), which read right to left.
pub fn has_rtl(s: &str) -> bool { s.chars().any(|c| matches!(c, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFC}') && !matches!(c, '\u{0660}'..='\u{0669}' | '\u{06F0}'..='\u{06F9}')) }

#[link(name = "CoreGraphics", kind = "framework")]
#[allow(non_upper_case_globals)]
extern "C" {
    static kCGColorSpaceSRGB: Ref;
    fn CGColorSpaceCreateWithName(n: Ref) -> Ref;
    fn CGBitmapContextCreate(data: *mut c_void, w: usize, h: usize, bpc: usize, row: usize, space: Ref, info: u32) -> Ref;
    fn CGBitmapContextGetData(c: Ref) -> *mut c_void;
    fn CGBitmapContextCreateImage(c: Ref) -> Ref;
    fn CGContextSaveGState(c: Ref);
    fn CGContextRestoreGState(c: Ref);
    fn CGContextScaleCTM(c: Ref, x: f64, y: f64);
    fn CGContextTranslateCTM(c: Ref, x: f64, y: f64);
    fn CGContextClearRect(c: Ref, r: Rect);
    fn CGContextSetRGBFillColor(c: Ref, r: f64, g: f64, b: f64, a: f64);
    fn CGContextSetRGBStrokeColor(c: Ref, r: f64, g: f64, b: f64, a: f64);
    fn CGContextFillRect(c: Ref, r: Rect);
    fn CGContextFillEllipseInRect(c: Ref, r: Rect);
    fn CGContextStrokeEllipseInRect(c: Ref, r: Rect);
    fn CGContextSetLineWidth(c: Ref, w: f64);
    fn CGContextSetLineCap(c: Ref, k: i32);
    fn CGContextSetLineJoin(c: Ref, k: i32);
    fn CGContextBeginPath(c: Ref);
    fn CGContextMoveToPoint(c: Ref, x: f64, y: f64);
    fn CGContextAddLineToPoint(c: Ref, x: f64, y: f64);
    fn CGContextAddArcToPoint(c: Ref, x1: f64, y1: f64, x2: f64, y2: f64, r: f64);
    fn CGContextClosePath(c: Ref);
    fn CGContextFillPath(c: Ref);
    fn CGContextStrokePath(c: Ref);
    fn CGContextClip(c: Ref);
    fn CGContextClipToRect(c: Ref, r: Rect);
    fn CGContextDrawLinearGradient(c: Ref, g: Ref, a: Point, b: Point, opt: u32);
    fn CGContextDrawRadialGradient(c: Ref, g: Ref, a: Point, ra: f64, b: Point, rb: f64, opt: u32);
    fn CGGradientCreateWithColorComponents(s: Ref, comp: *const f64, loc: *const f64, n: usize) -> Ref;
    fn CGContextDrawImage(c: Ref, r: Rect, i: Ref);
    fn CGContextSetInterpolationQuality(c: Ref, q: i32);
    fn CGContextSetBlendMode(c: Ref, m: i32);
    fn CGContextSetShouldSmoothFonts(c: Ref, on: bool);
    fn CGContextSetTextMatrix(c: Ref, m: Affine);
    fn CGContextSetTextPosition(c: Ref, x: f64, y: f64);
}
#[link(name = "CoreText", kind = "framework")]
#[allow(non_upper_case_globals)]
extern "C" {
    static kCTFontAttributeName: Ref;
    static kCTForegroundColorFromContextAttributeName: Ref;
    static kCTKernAttributeName: Ref;
    static kCTParagraphStyleAttributeName: Ref;
    static kCTFontFamilyNameAttribute: Ref;
    static kCTFontTraitsAttribute: Ref;
    static kCTFontWeightTrait: Ref;
    static kCTFontSymbolicTrait: Ref;
    fn CTFontManagerCreateFontDescriptorFromData(d: Ref) -> Ref;
    fn CTFontManagerCreateFontDescriptorsFromURL(u: Ref) -> Ref;
    fn CTFontManagerCopyAvailableFontFamilyNames() -> Ref;
    fn CTFontDescriptorCreateWithAttributes(a: Ref) -> Ref;
    fn CTFontDescriptorCreateMatchingFontDescriptors(d: Ref, must: Ref) -> Ref;
    fn CTFontDescriptorCreateCopyWithVariation(d: Ref, id: Ref, v: f64) -> Ref;
    fn CTFontDescriptorCreateCopyWithFeature(d: Ref, kind: Ref, sel: Ref) -> Ref;
    fn CTFontDescriptorCreateCopyWithAttributes(d: Ref, a: Ref) -> Ref;
    fn CTFontDescriptorCopyAttribute(d: Ref, a: Ref) -> Ref;
    fn CTFontCreateWithFontDescriptor(d: Ref, size: f64, m: *const Affine) -> Ref;
    fn CTFontCreateUIFontForLanguage(kind: u32, size: f64, lang: Ref) -> Ref;
    fn CTFontCopyFontDescriptor(f: Ref) -> Ref;
    fn CTFontGetAscent(f: Ref) -> f64;
    fn CTFontGetDescent(f: Ref) -> f64;
    fn CTFontGetLeading(f: Ref) -> f64;
    fn CTLineCreateWithAttributedString(s: Ref) -> Ref;
    fn CTLineCreateTruncatedLine(l: Ref, w: f64, kind: u32, token: Ref) -> Ref;
    fn CTLineGetTypographicBounds(l: Ref, a: *mut f64, d: *mut f64, g: *mut f64) -> f64;
    fn CTLineDraw(l: Ref, c: Ref);
    fn CTTypesetterCreateWithAttributedString(s: Ref) -> Ref;
    fn CTTypesetterSuggestLineBreak(t: Ref, at: isize, w: f64) -> isize;
    fn CTTypesetterCreateLine(t: Ref, r: Range) -> Ref;
    fn CTParagraphStyleCreate(s: *const ParaSetting, n: usize) -> Ref;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFAttributedStringCreate(a: Ref, s: Ref, attrs: Ref) -> Ref;
    fn CFAttributedStringGetLength(s: Ref) -> isize;
}
#[repr(C)] struct ParaSetting { spec: u32, size: usize, value: *const c_void }

fn comps(c: Argb) -> (f64, f64, f64, f64) { let f = |s: u32| (c >> s & 255) as f64 / 255.0; (f(16), f(8), f(0), f(24)) }
/// A bitmap that can be drawn with `image`.
pub type Bitmap = Cf;

/// One laid-out line and its measures.
#[derive(Clone)]
struct Laid { l: Cf, w: f64, up: f64, down: f64, gap: f64 }
#[derive(PartialEq, Eq, Hash)]
struct LineKey { s: String, size: u32, wt: u32, rtl: bool, plain: bool, max: u32 }
/// A typeface file the user downloaded: its family, how bold it is (400 is regular), and the face.
struct Face { family: String, weight: f64, d: Cf }

pub struct Gfx {
    ctx: Ref, space: Cf, pub w: i32, pub h: i32, pub scale: f32, pub gen: u32, on: bool,
    geist: Option<Cf>, faces: Vec<Face>, fonts: HashMap<(String, u32, u32), Option<Cf>>, lines: HashMap<LineKey, Laid>,
    icons: RefCell<HashMap<(char, u32, Argb), Option<(Cf, f64, f64)>>>,
    family: String, plain: Option<String>, tall: bool, pub shadow: bool,
    /// Right-to-left: every x is mirrored across `mw`, and text reads from the right.
    rtl: Cell<bool>, pub mw: f32, shift: Cell<(f32, f32)>,
}
/// Returned by `Gfx::ltr`; hand it back to `Gfx::unltr`.
pub struct Ltr(bool, (f32, f32));

/// The families installed on this Mac. Read once: asking takes a while and fonts are rarely added while the dock runs.
fn families() -> &'static std::collections::HashSet<String> {
    static F: std::sync::OnceLock<std::collections::HashSet<String>> = std::sync::OnceLock::new();
    F.get_or_init(|| unsafe {
        let Some(a) = Cf::own(CTFontManagerCopyAvailableFontFamilyNames()) else { return Default::default() };
        (0..CFArrayGetCount(a.0)).filter_map(|i| text_of(CFArrayGetValueAtIndex(a.0, i))).collect()
    })
}
/// Core Text's weight scale (-1 to 1, regular 0) as the 100-900 one the dock uses.
fn css_weight(t: f64) -> f64 {
    const S: [(f64, f64); 9] = [(-0.8, 100.0), (-0.6, 200.0), (-0.4, 300.0), (0.0, 400.0), (0.23, 500.0), (0.3, 600.0), (0.4, 700.0), (0.56, 800.0), (0.62, 900.0)];
    S.iter().min_by(|a, b| (a.0 - t).abs().total_cmp(&(b.0 - t).abs())).map_or(400.0, |s| s.1)
}
/// A face's weight on the 100-900 scale, and whether it is an ordinary one: upright and of normal width.
fn face_of(d: Ref) -> (f64, bool) {
    unsafe {
        let Some(tr) = Cf::own(CTFontDescriptorCopyAttribute(d, kCTFontTraitsAttribute)) else { return (400.0, true) };
        let sym = number_of(get_ref(tr.0, kCTFontSymbolicTrait)).unwrap_or(0.0) as u32;
        (css_weight(number_of(get_ref(tr.0, kCTFontWeightTrait)).unwrap_or(0.0)), sym & (1 | 1 << 5 | 1 << 6) == 0)
    }
}
fn family_of(d: Ref) -> Option<String> { unsafe { Cf::own(CTFontDescriptorCopyAttribute(d, kCTFontFamilyNameAttribute)).and_then(|n| text_of(n.0)) } }
/// The installed face of a family nearest to a weight.
fn installed(family: &str, wt: f64) -> Option<Cf> {
    unsafe {
        let name = Cf::str(family);
        let want = Cf::own(CTFontDescriptorCreateWithAttributes(Cf::dict(&[(kCTFontFamilyNameAttribute, name.0)]).0))?;
        let key = [kCTFontFamilyNameAttribute];
        let must = Cf::own(CFSetCreate(std::ptr::null(), key.as_ptr(), 1, &kCFTypeSetCallBacks))?;
        let all = Cf::own(CTFontDescriptorCreateMatchingFontDescriptors(want.0, must.0))?;
        let score = |d: Ref| { let (w, plain) = face_of(d); (w - wt).abs() + if plain { 0.0 } else { 10_000.0 } };
        (0..CFArrayGetCount(all.0)).map(|i| CFArrayGetValueAtIndex(all.0, i)).min_by(|a, b| score(*a).total_cmp(&score(*b))).and_then(Cf::keep)
    }
}

impl Gfx {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let space = Cf::own(CGColorSpaceCreateWithName(kCGColorSpaceSRGB)).ok_or("no colour space")?;
            // The typeface travels inside the program, so nothing has to be installed.
            let data = Cf(CFDataCreate(std::ptr::null(), GEIST.as_ptr(), GEIST.len() as isize));
            let geist = Cf::own(CTFontManagerCreateFontDescriptorFromData(data.0));
            Ok(Gfx { ctx: std::ptr::null(), space, w: 0, h: 0, scale: 1.0, gen: 0, on: false, geist, faces: vec![], fonts: HashMap::new(), lines: HashMap::new(), icons: Default::default(),
                family: "Geist".into(), plain: None, tall: false, shadow: false, rtl: Cell::new(false), mw: 320.0, shift: Cell::new((0.0, 0.0)) })
        }
    }
    pub fn begin(&mut self, w: i32, h: i32, scale: f32) -> Result<(), String> {
        unsafe {
            if (w, h) != (self.w, self.h) || self.ctx.is_null() {
                if w <= 0 || h <= 0 || w > 16384 || h > 16384 { return Err("bad size".into()); }
                // Premultiplied alpha first, little endian: bytes run blue, green, red, alpha, as on Windows.
                let c = CGBitmapContextCreate(std::ptr::null_mut(), w as usize, h as usize, 8, 0, self.space.0, 2 | 2 << 12);
                if c.is_null() { return Err("no drawing surface".into()); }
                if !self.ctx.is_null() { CFRelease(self.ctx); }
                self.ctx = c; self.w = w; self.h = h;
            }
            self.start(scale);
            self.wipe();
            Ok(())
        }
    }
    fn start(&mut self, scale: f32) {
        self.scale = scale;
        self.shift.set((0.0, 0.0));
        if self.lines.len() > 3000 { self.lines.clear(); }
        if self.icons.borrow().len() > 800 { self.icons.borrow_mut().clear(); }
        unsafe {
            if self.on { CGContextRestoreGState(self.ctx); }
            self.on = true;
            CGContextSaveGState(self.ctx);
            CGContextTranslateCTM(self.ctx, 0.0, self.h as f64);
            CGContextScaleCTM(self.ctx, scale as f64, -scale as f64);
            CGContextSetShouldSmoothFonts(self.ctx, false);
            CGContextSetTextMatrix(self.ctx, Affine { a: 1.0, b: 0.0, c: 0.0, d: -1.0, tx: 0.0, ty: 0.0 });
            CGContextSetInterpolationQuality(self.ctx, 3);
        }
    }
    /// Starts drawing over the last frame without wiping it, for redrawing one part. False when the size has changed
    /// since that frame, in which case the caller must draw everything with `begin`.
    pub fn begin_over(&mut self, w: i32, h: i32, scale: f32) -> bool {
        if (w, h) != (self.w, self.h) || self.ctx.is_null() || scale != self.scale { return false; }
        self.start(scale);
        true
    }
    /// Wipes the area inside the current clip back to fully transparent.
    pub fn wipe(&self) { unsafe { CGContextClearRect(self.ctx, rect(-10.0, -10.0, self.w as f64 / self.scale as f64 + 20.0, self.h as f64 / self.scale as f64 + 20.0)) } }
    pub fn end(&mut self) { if self.on { self.on = false; unsafe { CGContextRestoreGState(self.ctx) } } }
    /// The finished picture, for the window.
    pub fn picture(&self) -> Option<Cf> { if self.ctx.is_null() { None } else { unsafe { Cf::own(CGBitmapContextCreateImage(self.ctx)) } } }
    pub fn pixel(&self, x: i32, y: i32) -> [u8; 4] {
        if self.ctx.is_null() || x < 0 || y < 0 || x >= self.w || y >= self.h { return [0; 4]; }
        unsafe { let row = CGBitmapContextGetBytesPerRow(self.ctx); let p = (CGBitmapContextGetData(self.ctx) as *const u8).add(y as usize * row + x as usize * 4); [*p, *p.add(1), *p.add(2), *p.add(3)] }
    }

    fn set(&self, c: Argb) { let (r, g, b, a) = comps(c); unsafe { CGContextSetRGBFillColor(self.ctx, r, g, b, a) } }
    fn pen(&self, c: Argb, t: f32) { let (r, g, b, a) = comps(c); unsafe { CGContextSetRGBStrokeColor(self.ctx, r, g, b, a); CGContextSetLineWidth(self.ctx, t as f64) } }
    /// Where a box that starts at `x` lands: mirrored when the dock reads right to left.
    pub fn mx(&self, x: f32, w: f32) -> f32 { if self.rtl.get() { self.mw - x - w } else { x } }
    pub fn is_rtl(&self) -> bool { self.rtl.get() }
    pub fn set_rtl(&mut self, on: bool, mw: f32) { self.rtl.set(on); self.mw = mw; }
    /// Moves everything drawn from now on by (dx, dy), for the settings column and for a card being dragged.
    pub fn set_shift(&self, dx: f32, dy: f32) { self.shift.set((dx, dy)); }
    pub fn shift(&self) -> (f32, f32) { self.shift.get() }
    /// Draws the box at (x, w) un-mirrored: it moves to its mirrored place but its content keeps its left-to-right
    /// shape. For drawings that must not flip, such as the prayer curve or a weather picture.
    pub fn ltr(&self, x: f32, w: f32) -> Ltr {
        let k = Ltr(self.rtl.get(), self.shift.get());
        if k.0 { self.rtl.set(false); self.set_shift(k.1 .0 + self.mw - x - w - x, k.1 .1); }
        k
    }
    pub fn unltr(&self, k: Ltr) { if k.0 { self.rtl.set(true); self.set_shift(k.1 .0, k.1 .1); } }

    /// A box in drawing coordinates: mirrored, then shifted.
    fn at(&self, x: f32, y: f32, w: f32, h: f32) -> Rect { let s = self.shift.get(); rect((self.mx(x, w) + s.0) as f64, (y + s.1) as f64, w as f64, h as f64) }
    fn pt(&self, p: Vector2) -> Point { let s = self.shift.get(); Point { x: (self.mx(p.X, 0.0) + s.0) as f64, y: (p.Y + s.1) as f64 } }
    fn round_path(&self, r: Rect, rad: f64) {
        let (x0, y0, x1, y1) = (r.o.x, r.o.y, r.o.x + r.s.w, r.o.y + r.s.h);
        let rad = rad.min(r.s.w / 2.0).min(r.s.h / 2.0).max(0.0);
        unsafe {
            let c = self.ctx;
            CGContextBeginPath(c);
            CGContextMoveToPoint(c, x0 + rad, y0);
            for (ax, ay, bx, by) in [(x1, y0, x1, y1), (x1, y1, x0, y1), (x0, y1, x0, y0), (x0, y0, x1, y0)] { CGContextAddArcToPoint(c, ax, ay, bx, by, rad); }
            CGContextClosePath(c);
        }
    }
    pub fn fill(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Argb) {
        if w <= 0.0 || h <= 0.0 { return; }
        self.set(c);
        let b = self.at(x, y, w, h);
        unsafe { if r <= 0.0 { CGContextFillRect(self.ctx, b) } else { self.round_path(b, r as f64); CGContextFillPath(self.ctx) } }
    }
    pub fn stroke(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Argb, t: f32) {
        if w <= t || h <= t { return; }
        self.pen(c, t);
        let b = self.at(x + t / 2.0, y + t / 2.0, w - t, h - t);
        self.round_path(b, r as f64);
        unsafe { CGContextStrokePath(self.ctx) }
    }
    fn stops(&self, a: Argb, b: Argb) -> Option<Cf> {
        let (p, q) = (comps(a), comps(b));
        unsafe { Cf::own(CGGradientCreateWithColorComponents(self.space.0, [p.0, p.1, p.2, p.3, q.0, q.1, q.2, q.3].as_ptr(), [0.0, 1.0].as_ptr(), 2)) }
    }
    pub fn grad(&self, x: f32, y: f32, w: f32, h: f32, r: f32, a: Argb, b: Argb, horizontal: bool) {
        if w <= 0.0 || h <= 0.0 { return; }
        let (a, b) = if horizontal && self.rtl.get() { (b, a) } else { (a, b) };
        let Some(g) = self.stops(a, b) else { return };
        let k = self.at(x, y, w, h);
        unsafe {
            CGContextSaveGState(self.ctx);
            self.round_path(k, r as f64);
            CGContextClip(self.ctx);
            CGContextDrawLinearGradient(self.ctx, g.0, k.o, if horizontal { Point { x: k.o.x + k.s.w, y: k.o.y } } else { Point { x: k.o.x, y: k.o.y + k.s.h } }, 3);
            CGContextRestoreGState(self.ctx);
        }
    }
    pub fn dot(&self, x: f32, y: f32, r: f32, c: Argb) { self.oval(x, y, r, r, c) }
    /// An ellipse, filled.
    pub fn oval(&self, cx: f32, cy: f32, rx: f32, ry: f32, c: Argb) { self.set(c); unsafe { CGContextFillEllipseInRect(self.ctx, self.at(cx - rx, cy - ry, rx * 2.0, ry * 2.0)) } }
    fn trace(&self, p: &[Point]) { unsafe { CGContextBeginPath(self.ctx); CGContextMoveToPoint(self.ctx, p[0].x, p[0].y); for q in &p[1..] { CGContextAddLineToPoint(self.ctx, q.x, q.y); } } }
    /// Line through the points; `base` also fills down (or up) to that y with a fading tint.
    pub fn line(&self, p: &[Vector2], c: Argb, t: f32, base: Option<f32>) {
        if p.len() < 2 { return; }
        let q: Vec<Point> = p.iter().map(|&k| self.pt(k)).collect();
        unsafe {
            if let Some(b) = base {
                let b = (b + self.shift.get().1) as f64;
                self.set(alpha(c, 0.22));
                self.trace(&q);
                CGContextAddLineToPoint(self.ctx, q[q.len() - 1].x, b);
                CGContextAddLineToPoint(self.ctx, q[0].x, b);
                CGContextClosePath(self.ctx);
                CGContextFillPath(self.ctx);
            }
            self.pen(c, t);
            CGContextSetLineCap(self.ctx, 1);
            CGContextSetLineJoin(self.ctx, 1);
            self.trace(&q);
            CGContextStrokePath(self.ctx);
        }
    }
    /// Ring gauge, `pct` 0..100.
    pub fn ring(&self, cx: f32, cy: f32, r: f32, t: f32, pct: f32, track: Argb, c: Argb) {
        let (cx, was) = (self.mx(cx, 0.0), self.rtl.replace(false));
        self.pen(track, t);
        unsafe { CGContextStrokeEllipseInRect(self.ctx, self.at(cx - r, cy - r, r * 2.0, r * 2.0)) }
        let n = (pct / 100.0 * 64.0).ceil().max(1.0) as usize;
        let p: Vec<_> = (0..=n).map(|i| { let a = (pct / 100.0 * i as f32 / n as f32 * 360.0 - 90.0).to_radians(); v(cx + r * a.cos(), cy + r * a.sin()) }).collect();
        self.line(&p, c, t, None);
        self.rtl.set(was);
    }
    /// A filled shape through the points (closed for you).
    pub fn poly(&self, p: &[Vector2], c: Argb) {
        if p.len() < 3 { return; }
        let q: Vec<Point> = p.iter().map(|&k| self.pt(k)).collect();
        self.set(c);
        self.trace(&q);
        unsafe { CGContextClosePath(self.ctx); CGContextFillPath(self.ctx) }
    }
    /// A soft round glow that fades from `c` at the centre to nothing at radius `r`.
    pub fn glow(&self, cx: f32, cy: f32, r: f32, c: Argb) {
        let Some(g) = self.stops(c, c & 0xFFFFFF) else { return };
        let p = self.pt(v(cx, cy));
        unsafe { CGContextDrawRadialGradient(self.ctx, g.0, p, 0.0, p, r as f64, 0) }
    }
    pub fn clip(&self, x: f32, y: f32, w: f32, h: f32) {
        // Whole pixels, so a clip never leaves a half-drawn edge.
        let (b, s) = (self.at(x, y, w.max(0.0), h.max(0.0)), self.scale as f64);
        let px = |v: f64| (v * s).round() / s;
        let (l, t, r, d) = (px(b.o.x), px(b.o.y), px(b.o.x + b.s.w), px(b.o.y + b.s.h));
        unsafe { CGContextSaveGState(self.ctx); CGContextClipToRect(self.ctx, rect(l, t, r - l, d - t)) }
    }
    pub fn unclip(&self) { unsafe { CGContextRestoreGState(self.ctx) } }

    // ---- pictures ----
    /// A picture from premultiplied pixels (blue, green, red, alpha), `n` by `n`.
    pub fn bitmap(&self, px: &[u8], n: u32) -> Option<Bitmap> {
        let n = n as usize;
        if n == 0 || px.len() < n * n * 4 { return None; }
        unsafe {
            let c = Cf::own(CGBitmapContextCreate(std::ptr::null_mut(), n, n, 8, n * 4, self.space.0, 2 | 2 << 12))?;
            std::ptr::copy_nonoverlapping(px.as_ptr(), CGBitmapContextGetData(c.0) as *mut u8, n * n * 4);
            Cf::own(CGBitmapContextCreateImage(c.0))
        }
    }
    fn draw_upright(&self, i: Ref, r: Rect) {
        unsafe {
            CGContextSaveGState(self.ctx);
            CGContextTranslateCTM(self.ctx, r.o.x, r.o.y + r.s.h);
            CGContextScaleCTM(self.ctx, 1.0, -1.0);
            CGContextDrawImage(self.ctx, rect(0.0, 0.0, r.s.w, r.s.h), i);
            CGContextRestoreGState(self.ctx);
        }
    }
    pub fn image(&self, b: &Bitmap, x: f32, y: f32, s: f32) { self.draw_upright(b.0, self.at(x, y, s, s)) }
    /// An icon, centred in its box. The codes are those of Windows' icon font; each is drawn with the matching symbol
    /// macOS has.
    pub fn icon(&mut self, code: char, x: f32, y: f32, w: f32, h: f32, size: f32, c: Argb) {
        let k = (code, (size * self.scale * 4.0).round() as u32, c);
        let made = self.icons.borrow().get(&k).cloned();
        let made = match made { Some(m) => m, None => { let m = self.symbol(code, size, c); self.icons.borrow_mut().insert(k, m.clone()); m } };
        let Some((i, iw, ih)) = made else { return };
        let b = self.at(x, y, w, h);
        let s = self.scale as f64;
        let px = |v: f64| (v * s).round() / s;
        self.draw_upright(i.0, rect(px(b.o.x + (b.s.w - iw) / 2.0), px(b.o.y + (b.s.h - ih) / 2.0), iw, ih));
    }
    /// The symbol in one colour, with its size in dock units.
    fn symbol(&self, code: char, size: f32, c: Argb) -> Option<(Cf, f64, f64)> {
        let s = self.scale as f64;
        pool(|| unsafe {
            let name = ns(symbol_name(code));
            let i: Id = msg_send![class!(NSImage), imageWithSystemSymbolName: name.id(), accessibilityDescription: NIL];
            if i.is_null() { return None; }
            let cfg: Id = msg_send![class!(NSImageSymbolConfiguration), configurationWithPointSize: size as f64 * 0.92, weight: 0.1f64];
            let j: Id = msg_send![i, imageWithSymbolConfiguration: cfg];
            let i = if j.is_null() { i } else { j };
            let sz: Extent = msg_send![i, size];
            let (pw, ph) = ((sz.w * s).ceil(), (sz.h * s).ceil());
            if pw < 1.0 || ph < 1.0 { return None; }
            let ctx = Cf::own(CGBitmapContextCreate(std::ptr::null_mut(), pw as usize, ph as usize, 8, 0, self.space.0, 2 | 2 << 12))?;
            let g: Id = msg_send![class!(NSGraphicsContext), graphicsContextWithCGContext: ctx.0 as *mut CGContext, flipped: false];
            let _: () = msg_send![class!(NSGraphicsContext), saveGraphicsState];
            let _: () = msg_send![class!(NSGraphicsContext), setCurrentContext: g];
            let _: () = msg_send![i, drawInRect: rect(0.0, 0.0, pw, ph)];
            let _: () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];
            // Keep the shape, replace the colour.
            let (r, gr, b, a) = comps(c);
            CGContextSetBlendMode(ctx.0, 18);
            CGContextSetRGBFillColor(ctx.0, r, gr, b, a);
            CGContextFillRect(ctx.0, rect(0.0, 0.0, pw, ph));
            Some((Cf::own(CGBitmapContextCreateImage(ctx.0))?, pw / s, ph / s))
        })
    }

    // ---- text ----
    /// Typeface for all text. "Geist" is the built-in one; any other name comes from the fonts installed on the Mac.
    pub fn set_family(&mut self, f: &str) {
        if f == self.family { return; }
        self.family = f.to_string();
        self.measure();
    }
    fn measure(&mut self) {
        self.lines.clear();
        let f = self.font(&self.family.clone(), 100.0, 400);
        // Over 2 for Nastaliq, about 1.3 for most others.
        self.tall = f.is_some_and(|f| unsafe { CTFontGetAscent(f.0) + CTFontGetDescent(f.0) + CTFontGetLeading(f.0) } > 190.0);
    }
    /// The typeface for text with only Latin letters and digits. None uses the main typeface for everything.
    pub fn set_plain(&mut self, f: Option<&str>) { if f != self.plain.as_deref() { self.plain = f.map(str::to_string); self.lines.clear(); } }
    /// True when the family is one this program carries itself: Geist, or a font file loaded with `load_fonts`.
    pub fn has_own(&self, family: &str) -> bool { family == "Geist" || self.faces.iter().any(|f| f.family == family) }
    /// True when macOS has the family installed.
    pub fn has_system(&self, family: &str) -> bool { family == SYSTEM_FONT || families().contains(family) }
    /// Rebuilds the program's own font set from the given font files (.ttf or .otf), such as downloaded ones.
    pub fn load_fonts(&mut self, files: &[std::path::PathBuf]) -> Result<(), String> {
        use std::os::unix::ffi::OsStrExt;
        self.faces.clear();
        for p in files {
            let b = p.as_os_str().as_bytes();
            unsafe {
                let Some(u) = Cf::own(CFURLCreateFromFileSystemRepresentation(std::ptr::null(), b.as_ptr(), b.len() as isize, 0)) else { continue };
                let Some(a) = Cf::own(CTFontManagerCreateFontDescriptorsFromURL(u.0)) else { continue };
                for i in 0..CFArrayGetCount(a.0) {
                    let d = CFArrayGetValueAtIndex(a.0, i);
                    if let (Some(family), Some(d)) = (family_of(d), Cf::keep(d)) { self.faces.push(Face { family, weight: face_of(d.0).0, d }); }
                }
            }
        }
        self.fonts.clear();
        self.measure();
        Ok(())
    }
    fn font(&mut self, family: &str, size: f32, wt: u32) -> Option<Cf> {
        let k = (family.to_string(), (size * 10.0).round() as u32, wt);
        if let Some(f) = self.fonts.get(&k) { return f.clone(); }
        let f = self.make_font(family, size, wt);
        self.fonts.insert(k, f.clone());
        f
    }
    fn make_font(&self, family: &str, size: f32, wt: u32) -> Option<Cf> {
        unsafe {
            let own = self.faces.iter().filter(|f| f.family == family).min_by(|a, b| (a.weight - wt as f64).abs().total_cmp(&(b.weight - wt as f64).abs()));
            let d = if let Some(f) = own { f.d.clone() }
                else if family != "Geist" && family != SYSTEM_FONT && families().contains(family) { installed(family, wt as f64)? }
                else if family == SYSTEM_FONT || self.geist.is_none() {
                    let base = Cf::own(CTFontCreateUIFontForLanguage(2, size as f64, std::ptr::null()))?;
                    let d = Cf::own(CTFontCopyFontDescriptor(base.0))?;
                    let w = Cf::f64(match wt { 0..=449 => 0.0, 450..=549 => 0.23, 550..=649 => 0.3, _ => 0.4 });
                    let tr = Cf::dict(&[(kCTFontWeightTrait, w.0)]);
                    Cf::own(CTFontDescriptorCreateCopyWithAttributes(d.0, Cf::dict(&[(kCTFontTraitsAttribute, tr.0)]).0))?
                }
                // Geist is one file for every weight; 'wght' picks it.
                else { Cf::own(CTFontDescriptorCreateCopyWithVariation(self.geist.as_ref()?.0, Cf::i64(0x77676874).0, wt as f64))? };
            // Figures are always tabular so changing numbers don't jitter, except in the large clock.
            let d = if size < 40.0 { Cf::own(CTFontDescriptorCreateCopyWithFeature(d.0, Cf::i64(6).0, Cf::i64(0).0)).unwrap_or(d) } else { d };
            Cf::own(CTFontCreateWithFontDescriptor(d.0, size as f64, std::ptr::null()))
        }
    }
    fn is_plain(&self, s: &str) -> bool { self.plain.is_some() && s.chars().all(|c| (c as u32) < 0x250 || matches!(c, '\u{2000}'..='\u{22FF}')) }
    fn attributed(&mut self, s: &str, size: f32, wt: u32, rtl: bool, plain: bool) -> Option<Cf> {
        let family = if plain { self.plain.clone().unwrap_or_default() } else { self.family.clone() };
        let size = if self.tall && !plain { size * 0.86 } else { size };
        let f = self.font(&family, size, wt).or_else(|| self.font("Geist", size, wt))?;
        unsafe {
            let dir: i8 = if rtl { 1 } else { 0 };
            let set = ParaSetting { spec: 13, size: 1, value: &dir as *const i8 as _ }; // base writing direction
            let para = Cf::own(CTParagraphStyleCreate(&set, 1))?;
            let mut at = vec![(kCTFontAttributeName, f.0), (kCTForegroundColorFromContextAttributeName, kCFBooleanTrue), (kCTParagraphStyleAttributeName, para.0)];
            // Large sizes are set slightly tighter. Joined scripts are not: their letters must touch.
            let kern = Cf::f64((size * if size >= 40.0 { -0.035 } else { -0.015 }) as f64);
            if size >= 17.0 && !has_rtl(s) { at.push((kCTKernAttributeName, kern.0)); }
            Cf::own(CFAttributedStringCreate(std::ptr::null(), Cf::str(s).0, Cf::dict(&at).0))
        }
    }
    fn measured(l: Cf) -> Laid { let (mut up, mut down, mut gap) = (0.0, 0.0, 0.0); let w = unsafe { CTLineGetTypographicBounds(l.0, &mut up, &mut down, &mut gap) }; Laid { l, w, up, down, gap } }
    /// One line, cut with "…" when it is wider than `max` (0 for no limit).
    fn laid(&mut self, s: &str, size: f32, wt: u32, rtl: bool, max: f32) -> Option<Laid> {
        if s.is_empty() { return None; }
        let plain = self.is_plain(s);
        let key = |max: f32| LineKey { s: s.to_string(), size: (size * 10.0) as u32, wt, rtl, plain, max: (max * 4.0) as u32 };
        let full = match self.lines.get(&key(0.0)) { Some(l) => l.clone(), None => {
            let a = self.attributed(s, size, wt, rtl, plain)?;
            let l = Self::measured(Cf::own(unsafe { CTLineCreateWithAttributedString(a.0) })?);
            self.lines.insert(key(0.0), l.clone());
            l
        } };
        if max <= 0.0 || full.w <= max as f64 + 0.6 { return Some(full); }
        if let Some(l) = self.lines.get(&key(max)) { return Some(l.clone()); }
        let dots = self.attributed("\u{2026}", size, wt, rtl, plain)?;
        let l = unsafe { let d = Cf::own(CTLineCreateWithAttributedString(dots.0))?; Cf::own(CTLineCreateTruncatedLine(full.l.0, max as f64, 1, d.0))? };
        let l = Laid { l, ..full };
        let l = Laid { w: Self::measured(l.l.clone()).w, ..l };
        self.lines.insert(key(max), l.clone());
        Some(l)
    }
    fn put(&self, l: &Laid, x: f64, base: f64, c: Argb) {
        let (_, dy) = self.shift.get();
        let draw = |y: f64| unsafe { CGContextSetTextPosition(self.ctx, x, y + dy as f64); CTLineDraw(l.l.0, self.ctx) };
        if self.shadow { self.set(0x66000000); draw(base + 1.0); }
        self.set(c);
        draw(base);
    }
    /// Text centred vertically in the given box.
    pub fn text(&mut self, s: &str, x: f32, y: f32, w: f32, h: f32, size: f32, wt: u32, c: Argb, al: Al) {
        if w <= 0.0 { return; }
        // In a right-to-left dock, text with no right-to-left letters ("3.4 GB", "192.168.1.10") keeps its own order
        // and is only moved to the mirrored side; otherwise the unit would jump in front of the number.
        let mirrored = self.rtl.get();
        let Some(l) = self.laid(s, size, wt, mirrored && has_rtl(s), w) else { return };
        let left = (self.mx(x, w) + self.shift.get().0) as f64;
        let spare = w as f64 - l.w;
        let x = left + match (al, mirrored) { (Al::C, _) => spare / 2.0, (Al::L, false) | (Al::R, true) => 0.0, _ => spare };
        self.put(&l, x, y as f64 + (h as f64 - l.up - l.down - l.gap) / 2.0 + l.up, c);
    }
    pub fn width(&mut self, s: &str, size: f32, wt: u32) -> f32 { let rtl = self.rtl.get() && has_rtl(s); self.laid(s, size, wt, rtl, 0.0).map_or(0.0, |l| l.w.ceil() as f32) }
    /// Text that wraps onto as many lines as fit in the box, top-aligned.
    pub fn para(&mut self, s: &str, x: f32, y: f32, w: f32, h: f32, size: f32, wt: u32, c: Argb) {
        if w <= 0.0 { return; }
        let mirrored = self.rtl.get();
        let plain = self.is_plain(s);
        let Some(a) = self.attributed(s, size, wt, mirrored && has_rtl(s), plain) else { return };
        let left = (self.mx(x, w) + self.shift.get().0) as f64;
        unsafe {
            let Some(t) = Cf::own(CTTypesetterCreateWithAttributedString(a.0)) else { return };
            let (len, mut at, mut top) = (CFAttributedStringGetLength(a.0), 0, y as f64);
            let was = std::mem::replace(&mut self.shadow, false);
            while at < len {
                let n = CTTypesetterSuggestLineBreak(t.0, at, w as f64).max(1).min(len - at);
                let Some(l) = Cf::own(CTTypesetterCreateLine(t.0, Range { at, len: n })) else { break };
                let l = Self::measured(l);
                let lh = l.up + l.down + l.gap;
                if top + lh > (y + h) as f64 + 1.5 && at > 0 { break; }
                self.put(&l, if mirrored { left + w as f64 - l.w } else { left }, top + l.up, c);
                top += lh;
                at += n;
            }
            self.shadow = was;
        }
    }
}
impl Drop for Gfx { fn drop(&mut self) { if !self.ctx.is_null() { unsafe { CFRelease(self.ctx) } } } }

#[repr(C)] pub struct CGImage { _x: [u8; 0] }
unsafe impl objc2::encode::RefEncode for CGImage { const ENCODING_REF: objc2::encode::Encoding = objc2::encode::Encoding::Pointer(&objc2::encode::Encoding::Struct("CGImage", &[])); }
#[repr(C)] pub struct CGContext { _x: [u8; 0] }
unsafe impl objc2::encode::RefEncode for CGContext { const ENCODING_REF: objc2::encode::Encoding = objc2::encode::Encoding::Pointer(&objc2::encode::Encoding::Struct("CGContext", &[])); }
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" { fn CGBitmapContextGetBytesPerRow(c: Ref) -> usize; }

/// Every icon the widgets use and the macOS symbol drawn for it.
pub const SYMBOLS: [(char, &str); 31] = [
    ('\u{E706}', "sun.max"), ('\u{E707}', "mappin.and.ellipse"), ('\u{E70D}', "chevron.down"), ('\u{E70F}', "pencil"), ('\u{E710}', "plus"), ('\u{E711}', "xmark"), ('\u{E712}', "ellipsis"),
    ('\u{E713}', "gearshape"), ('\u{E718}', "pin"), ('\u{E721}', "magnifyingglass"), ('\u{E738}', "minus"), ('\u{E73E}', "checkmark"), ('\u{E74A}', "arrow.up"), ('\u{E74B}', "arrow.down"),
    ('\u{E768}', "play.fill"), ('\u{E769}', "pause.fill"), ('\u{E76B}', "chevron.left"), ('\u{E76C}', "chevron.right"), ('\u{E783}', "exclamationmark.circle"), ('\u{E787}', "calendar"),
    ('\u{E7F4}', "display"), ('\u{E8A7}', "macwindow"), ('\u{E8D6}', "music.note"), ('\u{E916}', "timer"), ('\u{E950}', "cpu"), ('\u{E9E9}', "bolt"), ('\u{EA8F}', "bell"),
    ('\u{EC48}', "leaf"), ('\u{EC49}', "gauge"), ('\u{EC4A}', "hare"), ('\u{EDA2}', "internaldrive"),
];
fn symbol_name(c: char) -> &'static str { SYMBOLS.iter().find(|s| s.0 == c).map_or("questionmark", |s| s.1) }

#[cfg(test)]
mod tests {
    use super::*;
    /// Every icon code in the shared sources has a symbol here, and macOS has every one of those symbols.
    #[test]
    fn every_icon_has_a_symbol() {
        fn walk(d: &std::path::Path, out: &mut String) {
            for e in std::fs::read_dir(d).unwrap().flatten() { let p = e.path(); if p.is_dir() { walk(&p, out) } else if p.extension().is_some_and(|x| x == "rs") { out.push_str(&std::fs::read_to_string(p).unwrap()); } }
        }
        let mut all = String::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src"), &mut all);
        for part in all.split("'\\u{").skip(1) {
            let Some(c) = part.split('}').next().and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32) else { continue };
            if !('\u{E700}'..='\u{EFFF}').contains(&c) { continue; }
            assert!(SYMBOLS.iter().any(|s| s.0 == c), "no symbol for {:x}", c as u32);
        }
        for (c, name) in SYMBOLS {
            let i: Id = unsafe { let n = ns(name); msg_send![class!(NSImage), imageWithSystemSymbolName: n.id(), accessibilityDescription: NIL] };
            assert!(!i.is_null(), "{:x} {name}", c as u32);
        }
    }
    #[test]
    fn weights_differ_and_long_text_is_cut() {
        let mut g = Gfx::new().unwrap();
        g.begin(400, 100, 1.0).unwrap();
        assert!(g.width("Sidebar Dock", 14.0, 700) > g.width("Sidebar Dock", 14.0, 400), "Geist's weight axis works");
        assert_eq!(g.width("111", 14.0, 400), g.width("888", 14.0, 400), "figures are all as wide as each other");
        assert!(g.laid("A long line that will not fit", 14.0, 400, false, 60.0).unwrap().w <= 60.5);
        g.fill(10.0, 10.0, 20.0, 20.0, 0.0, 0xFFFF0000);
        assert_eq!(g.pixel(15, 15), [0, 0, 255, 255], "y runs down, bytes run blue green red alpha");
        assert_eq!(g.pixel(15, 85), [0; 4]);
        for f in [SYSTEM_FONT, "Helvetica Neue", "Georgia"] { assert!(g.has_system(f), "{f}"); g.set_family(f); assert!(g.width("abc", 14.0, 600) > 0.0, "{f}"); }
        g.end();
    }
}

/// A stencil for the frosted glass: solid where the boxes (in pixels, from the top left) are, clear elsewhere.
pub fn stencil(w: i32, h: i32, boxes: &[(f32, f32, f32, f32)], r: f32) -> Option<Cf> {
    let mut g = Gfx::new().ok()?;
    g.begin(w, h, 1.0).ok()?;
    for b in boxes { g.fill(b.0, b.1, b.2, b.3, r, 0xFF000000); }
    g.end();
    g.picture()
}

/// The icon macOS shows for a file or app, as `px` by `px` premultiplied pixels.
pub fn file_icon(path: &str, px: i32) -> Option<Vec<u8>> {
    let n = px.clamp(1, 512) as usize;
    pool(|| unsafe {
        let w: Id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let p = ns(path);
        let i: Id = msg_send![w, iconForFile: p.id()];
        if i.is_null() { return None; }
        let space = Cf::own(CGColorSpaceCreateWithName(kCGColorSpaceSRGB))?;
        let ctx = Cf::own(CGBitmapContextCreate(std::ptr::null_mut(), n, n, 8, n * 4, space.0, 2 | 2 << 12))?;
        CGContextSetInterpolationQuality(ctx.0, 3);
        let g: Id = msg_send![class!(NSGraphicsContext), graphicsContextWithCGContext: ctx.0 as *mut CGContext, flipped: false];
        let _: () = msg_send![class!(NSGraphicsContext), saveGraphicsState];
        let _: () = msg_send![class!(NSGraphicsContext), setCurrentContext: g];
        let _: () = msg_send![i, drawInRect: rect(0.0, 0.0, n as f64, n as f64)];
        let _: () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];
        Some(std::slice::from_raw_parts(CGBitmapContextGetData(ctx.0) as *const u8, n * n * 4).to_vec())
    })
}
