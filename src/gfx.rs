//! Direct2D software rendering into a small memory bitmap that Windows composites. No GPU device, no swap chain.
use std::cell::Cell;
use std::collections::HashMap;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Gdi::*;
pub use windows_numerics::Vector2;

pub type Argb = u32;
pub fn alpha(c: Argb, a: f32) -> Argb { (c & 0xFFFFFF) | (((c >> 24) as f32 * a.clamp(0.0, 1.0)) as u32) << 24 }
pub fn mix(a: Argb, b: Argb, t: f32) -> Argb {
    let f = |s: u32| { let (x, y) = ((a >> s & 255) as f32, (b >> s & 255) as f32); ((x + (y - x) * t).round() as u32) << s };
    f(24) | f(16) | f(8) | f(0)
}
fn cf(c: Argb) -> D2D1_COLOR_F { let f = |s: u32| (c >> s & 255) as f32 / 255.0; D2D1_COLOR_F { r: f(16), g: f(8), b: f(0), a: f(24) } }
pub fn v(x: f32, y: f32) -> Vector2 { Vector2 { X: x, Y: y } }
fn rc(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F { D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h } }

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Al { L, C, R }
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face { Text, Icon }

pub static GEIST: &[u8] = include_bytes!("../assets/Geist.ttf");

/// True when the text has Hebrew or Arabic-script letters (Arabic, Persian, Urdu), which read right to left.
pub fn has_rtl(s: &str) -> bool { s.chars().any(|c| matches!(c, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFC}') && !matches!(c, '\u{0660}'..='\u{0669}' | '\u{06F0}'..='\u{06F9}')) }

pub struct Gfx {
    f: ID2D1Factory, dw: IDWriteFactory, pub rt: ID2D1DCRenderTarget, brush: ID2D1SolidColorBrush, round: ID2D1StrokeStyle, icon_font: PCWSTR,
    pub dc: HDC, bmp: HBITMAP, pub bits: *mut u8, pub w: i32, pub h: i32, pub scale: f32,
    fmts: HashMap<(u32, u32, Al, Face, bool, bool), IDWriteTextFormat>, pub gen: u32, family: String, own: bool,
    /// The typeface for text that is plain Latin letters and digits, when the main one is for another script.
    plain: Option<String>,
    /// The main typeface has very tall lines (Nastaliq), so its text is set a little smaller and never cut off above or below.
    tall: bool,
    font: IDWriteFontCollection1, tnum: IDWriteTypography, smooth: IDWriteRenderingParams, pub shadow: bool,
    /// Right-to-left: every x is mirrored across `mw`, and text reads from the right.
    rtl: Cell<bool>, pub mw: f32, shift: Cell<(f32, f32)>, mem: IDWriteInMemoryFontFileLoader,
}
/// Returned by `Gfx::ltr`; hand it back to `Gfx::unltr`.
pub struct Ltr(bool, (f32, f32));
impl Gfx {
    pub fn new() -> Result<Self> {
        unsafe {
            let f: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let rt = Self::target(&f)?;
            let brush = rt.CreateSolidColorBrush(&cf(!0), None)?;
            let round = f.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 1.0, dashStyle: D2D1_DASH_STYLE_SOLID, dashOffset: 0.0 }, None)?;
            // The typeface travels inside the program, so nothing has to be installed.
            let f5: IDWriteFactory5 = dw.cast()?;
            let mem = f5.CreateInMemoryFontFileLoader()?;
            dw.RegisterFontFileLoader(&mem)?;
            let file = mem.CreateInMemoryFontFileReference(&dw, GEIST.as_ptr() as _, GEIST.len() as u32, None)?;
            let set = f5.CreateFontSetBuilder()?;
            set.AddFontFile(&file)?;
            let font = f5.CreateFontCollectionFromFontSet(&set.CreateFontSet()?)?;
            let tnum = dw.CreateTypography()?;
            tnum.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
            // Smooth edges in both directions; the default only smooths sideways, which looks dated at small sizes.
            let smooth = dw.CreateCustomRenderingParams(1.8, 0.35, 0.0, DWRITE_PIXEL_GEOMETRY_FLAT, DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC)?;
            let mut fonts = None; dw.GetSystemFontCollection(&mut fonts, false)?;
            let (mut i, mut ok) = (0, BOOL(0));
            if let Some(c) = fonts { c.FindFamilyName(w!("Segoe Fluent Icons"), &mut i, &mut ok)?; }
            Ok(Gfx { f, dw, rt, brush, round, icon_font: if ok.as_bool() { w!("Segoe Fluent Icons") } else { w!("Segoe MDL2 Assets") }, dc: CreateCompatibleDC(None), bmp: HBITMAP::default(), bits: std::ptr::null_mut(), w: 0, h: 0, scale: 1.0, fmts: HashMap::new(), gen: 0, family: "Geist".into(), own: true, plain: None, tall: false, font, tnum, smooth, shadow: false, rtl: Cell::new(false), mw: 320.0, shift: Cell::new((0.0, 0.0)), mem })
        }
    }
    unsafe fn target(f: &ID2D1Factory) -> Result<ID2D1DCRenderTarget> {
        f.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, ..Default::default()
        })
    }
    pub fn begin(&mut self, w: i32, h: i32, scale: f32) -> Result<()> {
        unsafe {
            if (w, h) != (self.w, self.h) || self.bits.is_null() {
                let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
                let mut bits = std::ptr::null_mut();
                let b = CreateDIBSection(None, &bi, DIB_RGB_COLORS, &mut bits, None, 0)?;
                SelectObject(self.dc, b.into());
                if !self.bmp.is_invalid() { let _ = DeleteObject(self.bmp.into()); }
                self.bmp = b; self.bits = bits as _; self.w = w; self.h = h;
            }
            self.scale = scale;
            self.rt.BindDC(self.dc, &RECT { left: 0, top: 0, right: w, bottom: h })?;
            self.rt.SetDpi(96.0 * scale, 96.0 * scale);
            self.rt.BeginDraw();
            self.rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.rt.SetTextRenderingParams(&self.smooth);
            self.rt.Clear(Some(&cf(0)));
            Ok(())
        }
    }
    /// Starts drawing over the last frame without wiping it, for redrawing one part. False when the size has changed
    /// since that frame, in which case the caller must draw everything with `begin`.
    pub fn begin_over(&mut self, w: i32, h: i32, scale: f32) -> bool {
        if (w, h) != (self.w, self.h) || self.bits.is_null() || scale != self.scale { return false; }
        unsafe {
            if self.rt.BindDC(self.dc, &RECT { left: 0, top: 0, right: w, bottom: h }).is_err() { return false; }
            self.rt.SetDpi(96.0 * scale, 96.0 * scale);
            self.rt.BeginDraw();
            self.rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.rt.SetTextRenderingParams(&self.smooth);
        }
        true
    }
    /// Wipes the area inside the current clip back to fully transparent.
    pub fn wipe(&self) { unsafe { self.rt.Clear(Some(&cf(0))) } }
    pub fn end(&mut self) {
        unsafe {
            if self.rt.EndDraw(None, None).is_err() {
                if let Ok(rt) = Self::target(&self.f) { if let Ok(b) = rt.CreateSolidColorBrush(&cf(!0), None) { self.rt = rt; self.brush = b; self.gen += 1; } }
            }
            let _ = GdiFlush();
        }
    }
    fn set(&self, c: Argb) { unsafe { self.brush.SetColor(&cf(c)) } }
    /// Where a box that starts at `x` lands: mirrored when the dock reads right to left.
    pub fn mx(&self, x: f32, w: f32) -> f32 { if self.rtl.get() { self.mw - x - w } else { x } }
    pub fn is_rtl(&self) -> bool { self.rtl.get() }
    pub fn set_rtl(&mut self, on: bool, mw: f32) { if on != self.rtl.get() { self.fmts.clear(); } self.rtl.set(on); self.mw = mw; }
    /// Moves everything drawn from now on by (dx, dy), for the settings column and for a card being dragged.
    pub fn set_shift(&self, dx: f32, dy: f32) { self.shift.set((dx, dy)); unsafe { self.rt.SetTransform(&windows_numerics::Matrix3x2::translation(dx, dy)) } }
    pub fn shift(&self) -> (f32, f32) { self.shift.get() }
    /// Draws the box at (x, w) un-mirrored: it moves to its mirrored place but its content keeps its left-to-right
    /// shape. For drawings that must not flip, such as the prayer curve or a weather picture.
    pub fn ltr(&self, x: f32, w: f32) -> Ltr {
        let k = Ltr(self.rtl.get(), self.shift.get());
        if k.0 { self.rtl.set(false); self.set_shift(k.1 .0 + self.mw - x - w - x, k.1 .1); }
        k
    }
    pub fn unltr(&self, k: Ltr) { if k.0 { self.rtl.set(true); self.set_shift(k.1 .0, k.1 .1); } }
    pub fn fill(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Argb) {
        if w <= 0.0 || h <= 0.0 { return; }
        let x = self.mx(x, w);
        self.set(c);
        unsafe { if r <= 0.0 { self.rt.FillRectangle(&rc(x, y, w, h), &self.brush) } else { let r = r.min(w / 2.0).min(h / 2.0); self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rc(x, y, w, h), radiusX: r, radiusY: r }, &self.brush) } }
    }
    pub fn stroke(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Argb, t: f32) {
        let x = self.mx(x, w);
        self.set(c);
        unsafe { self.rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rc(x + t / 2.0, y + t / 2.0, w - t, h - t), radiusX: r, radiusY: r }, &self.brush, t, None) }
    }
    pub fn grad(&self, x: f32, y: f32, w: f32, h: f32, r: f32, a: Argb, b: Argb, horizontal: bool) {
        if w <= 0.0 || h <= 0.0 { return; }
        let (a, b) = if horizontal && self.rtl.get() { (b, a) } else { (a, b) };
        let x = self.mx(x, w);
        unsafe {
            let st = [D2D1_GRADIENT_STOP { position: 0.0, color: cf(a) }, D2D1_GRADIENT_STOP { position: 1.0, color: cf(b) }];
            let Ok(s) = self.rt.CreateGradientStopCollection(&st, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
            let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v(x, y), endPoint: if horizontal { v(x + w, y) } else { v(x, y + h) } };
            if let Ok(b) = self.rt.CreateLinearGradientBrush(&p, None, &s) { let r = r.min(w / 2.0).min(h / 2.0); self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rc(x, y, w, h), radiusX: r, radiusY: r }, &b) }
        }
    }
    pub fn dot(&self, x: f32, y: f32, r: f32, c: Argb) { let x = self.mx(x, 0.0); self.set(c); unsafe { self.rt.FillEllipse(&D2D1_ELLIPSE { point: v(x, y), radiusX: r, radiusY: r }, &self.brush) } }
    /// Line through the points; `base` also fills down (or up) to that y with a fading tint.
    pub fn line(&self, p: &[Vector2], c: Argb, t: f32, base: Option<f32>) {
        if p.len() < 2 { return; }
        let flipped: Vec<Vector2>;
        let p = if self.rtl.get() { flipped = p.iter().map(|q| v(self.mw - q.X, q.Y)).collect(); &flipped[..] } else { p };
        unsafe {
            let make = |close: Option<f32>| -> Result<ID2D1PathGeometry> {
                let g = self.f.CreatePathGeometry()?; let s = g.Open()?;
                if let Some(b) = close { s.BeginFigure(v(p[0].X, b), D2D1_FIGURE_BEGIN_FILLED); s.AddLines(p); s.AddLine(v(p[p.len() - 1].X, b)); s.EndFigure(D2D1_FIGURE_END_CLOSED) }
                else { s.BeginFigure(p[0], D2D1_FIGURE_BEGIN_HOLLOW); s.AddLines(&p[1..]); s.EndFigure(D2D1_FIGURE_END_OPEN) }
                s.Close()?; Ok(g)
            };
            if let (Some(b), Ok(g)) = (base, make(base)) { let _ = b; self.set(alpha(c, 0.22)); self.rt.FillGeometry(&g, &self.brush, None); }
            if let Ok(g) = make(None) { self.set(c); self.rt.DrawGeometry(&g, &self.brush, t, &self.round); }
        }
    }
    /// Ring gauge, `pct` 0..100.
    pub fn ring(&self, cx: f32, cy: f32, r: f32, t: f32, pct: f32, track: Argb, c: Argb) {
        let (cx, was) = (self.mx(cx, 0.0), self.rtl.replace(false));
        self.ring_at(cx, cy, r, t, pct, track, c);
        self.rtl.set(was);
    }
    fn ring_at(&self, cx: f32, cy: f32, r: f32, t: f32, pct: f32, track: Argb, c: Argb) {
        self.set(track);
        unsafe { self.rt.DrawEllipse(&D2D1_ELLIPSE { point: v(cx, cy), radiusX: r, radiusY: r }, &self.brush, t, None); }
        let n = (pct / 100.0 * 64.0).ceil().max(1.0) as usize;
        let p: Vec<_> = (0..=n).map(|i| { let a = (pct / 100.0 * i as f32 / n as f32 * 360.0 - 90.0).to_radians(); v(cx + r * a.cos(), cy + r * a.sin()) }).collect();
        self.line(&p, c, t, None);
        for e in [p[0], p[n]] { self.dot(e.X, e.Y, t / 2.0, c); }
    }
    /// Typeface for all text. "Geist" is the built-in one; any other name comes from the fonts installed in Windows.
    pub fn set_family(&mut self, f: &str) {
        if f == self.family { return; }
        self.family = f.to_string();
        self.own = self.has_own(f);
        self.tall = self.line_ratio(f) > 1.9;
        self.fmts.clear();
    }
    /// The typeface for text with only Latin letters and digits. None uses the main typeface for everything.
    pub fn set_plain(&mut self, f: Option<&str>) { if f != self.plain.as_deref() { self.plain = f.map(str::to_string); self.fmts.clear(); } }
    /// A typeface's line height as a multiple of its size: about 1.3 for most, over 2 for Nastaliq.
    fn line_ratio(&self, family: &str) -> f32 {
        unsafe {
            let name = HSTRING::from(family);
            let (mut i, mut ok) = (0, BOOL(0));
            let col: IDWriteFontCollection = if self.own { match self.font.cast() { Ok(c) => c, Err(_) => return 1.3 } } else { let mut c = None; let _ = self.dw.GetSystemFontCollection(&mut c, false); match c { Some(c) => c, None => return 1.3 } };
            if col.FindFamilyName(&name, &mut i, &mut ok).is_err() || !ok.as_bool() { return 1.3; }
            let Ok(font) = col.GetFontFamily(i).and_then(|f| f.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)) else { return 1.3 };
            let mut m = DWRITE_FONT_METRICS::default();
            font.GetMetrics(&mut m);
            (m.ascent as f32 + m.descent as f32 + m.lineGap as f32) / (m.designUnitsPerEm.max(1) as f32)
        }
    }
    /// True when the family is one this program carries itself: Geist, or a font file loaded with `load_fonts`.
    pub fn has_own(&self, family: &str) -> bool {
        let (mut i, mut ok) = (0, BOOL(0));
        unsafe { self.font.FindFamilyName(&HSTRING::from(family), &mut i, &mut ok).is_ok() && ok.as_bool() }
    }
    /// True when Windows has the family installed.
    pub fn has_system(&self, family: &str) -> bool {
        let (mut i, mut ok) = (0, BOOL(0));
        unsafe { let mut fonts = None; self.dw.GetSystemFontCollection(&mut fonts, false).is_ok() && fonts.is_some_and(|c| c.FindFamilyName(&HSTRING::from(family), &mut i, &mut ok).is_ok() && ok.as_bool()) }
    }
    /// Rebuilds the program's own font set: Geist plus the given font files (.ttf or .otf), such as downloaded ones.
    pub fn load_fonts(&mut self, files: &[std::path::PathBuf]) -> Result<()> {
        unsafe {
            let f5: IDWriteFactory5 = self.dw.cast()?;
            let set = f5.CreateFontSetBuilder()?;
            set.AddFontFile(&self.mem.CreateInMemoryFontFileReference(&self.dw, GEIST.as_ptr() as _, GEIST.len() as u32, None)?)?;
            for p in files { if let Ok(file) = self.dw.CreateFontFileReference(&HSTRING::from(p.as_os_str()), None) { let _ = set.AddFontFile(&file); } }
            self.font = f5.CreateFontCollectionFromFontSet(&set.CreateFontSet()?)?;
        }
        self.own = self.has_own(&self.family.clone());
        self.tall = self.line_ratio(&self.family.clone()) > 1.9;
        self.fmts.clear();
        Ok(())
    }
    fn fmt(&mut self, size: f32, wt: u32, al: Al, face: Face, rtl: bool, plain: bool) -> Result<IDWriteTextFormat> {
        let k = ((size * 10.0) as u32, wt, al, face, rtl, plain);
        if let Some(f) = self.fmts.get(&k) { return Ok(f.clone()); }
        unsafe {
            let family = if plain { self.plain.clone().unwrap_or_default() } else { self.family.clone() };
            let own = if plain { self.has_own(&family) } else { self.own };
            let size = if self.tall && !plain && face == Face::Text { size * 0.86 } else { size };
            let name = HSTRING::from(family.as_str());
            let (fam, col) = match face {
                Face::Text if own => (PCWSTR(name.as_ptr()), Some(self.font.cast::<IDWriteFontCollection>()?)),
                Face::Text => (PCWSTR(name.as_ptr()), None),
                Face::Icon => (self.icon_font, None),
            };
            let f = self.dw.CreateTextFormat(fam, col.as_ref(), DWRITE_FONT_WEIGHT(wt as i32), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us"))?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            if rtl { f.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?; }
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            f.SetTextAlignment(match al { Al::L => DWRITE_TEXT_ALIGNMENT_LEADING, Al::C => DWRITE_TEXT_ALIGNMENT_CENTER, Al::R => DWRITE_TEXT_ALIGNMENT_TRAILING })?;
            if face != Face::Icon { let s = self.dw.CreateEllipsisTrimmingSign(&f)?; f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &s)?; }
            self.fmts.insert(k, f.clone()); Ok(f)
        }
    }
    fn is_plain(&self, s: &str, face: Face) -> bool { face == Face::Text && self.plain.is_some() && s.chars().all(|c| (c as u32) < 0x250 || matches!(c, '\u{2000}'..='\u{22FF}')) }
    /// Text centred vertically in the given box.
    pub fn text(&mut self, s: &str, x: f32, y: f32, w: f32, h: f32, size: f32, wt: u32, c: Argb, al: Al) {
        self.put(s, x, y, w, h, size, wt, c, al, Face::Text)
    }
    pub fn icon(&mut self, code: char, x: f32, y: f32, w: f32, h: f32, size: f32, c: Argb) { self.put(&code.to_string(), x, y, w, h, size, 400, c, Al::C, Face::Icon) }
    fn put(&mut self, s: &str, x: f32, y: f32, w: f32, h: f32, size: f32, wt: u32, c: Argb, al: Al, face: Face) {
        let Some(l) = self.layout(s, w, h, size, wt, al, face) else { return };
        let x = self.mx(x, w);
        // Tall scripts overhang their line box; cutting them at the box would slice the letters.
        let opt = if self.tall && face == Face::Text { D2D1_DRAW_TEXT_OPTIONS_NONE } else { D2D1_DRAW_TEXT_OPTIONS_CLIP };
        if self.shadow && face == Face::Text { self.set(0x66000000); unsafe { self.rt.DrawTextLayout(v(x, y + 1.0), &l, &self.brush, opt) } }
        self.set(c);
        unsafe { self.rt.DrawTextLayout(v(x, y), &l, &self.brush, opt) }
    }
    /// Figures are always tabular so changing numbers don't jitter; large sizes are set slightly tighter.
    fn layout(&mut self, s: &str, w: f32, h: f32, size: f32, wt: u32, al: Al, face: Face) -> Option<IDWriteTextLayout> {
        // In a right-to-left dock, text with no right-to-left letters ("3.4 GB", "192.168.1.10") keeps its own order
        // and is only moved to the mirrored side; otherwise the unit would jump in front of the number.
        let mirrored = self.rtl.get() && face == Face::Text;
        let rtl = mirrored && has_rtl(s);
        let al = if mirrored && !rtl { match al { Al::L => Al::R, Al::R => Al::L, Al::C => Al::C } } else { al };
        let f = self.fmt(size, wt, al, face, rtl, self.is_plain(s, face)).ok()?;
        let t: Vec<u16> = s.encode_utf16().collect();
        let all = DWRITE_TEXT_RANGE { startPosition: 0, length: t.len() as u32 };
        unsafe {
            let l = self.dw.CreateTextLayout(&t, &f, w.max(0.0), h).ok()?;
            if face == Face::Text {
                if size < 40.0 { let _ = l.SetTypography(&self.tnum, all); }
                if size >= 17.0 { if let Ok(l1) = l.cast::<IDWriteTextLayout1>() { let _ = l1.SetCharacterSpacing(0.0, size * if size >= 40.0 { -0.035 } else { -0.015 }, 0.0, all); } }
            }
            Some(l)
        }
    }
    pub fn width(&mut self, s: &str, size: f32, wt: u32) -> f32 {
        let Some(l) = self.layout(s, 4000.0, 100.0, size, wt, Al::L, Face::Text) else { return 0.0 };
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe { let _ = l.GetMetrics(&mut m); }
        m.widthIncludingTrailingWhitespace.ceil()
    }
    /// Text that wraps onto as many lines as fit in the box, top-aligned.
    pub fn para(&mut self, s: &str, x: f32, y: f32, w: f32, h: f32, size: f32, wt: u32, c: Argb) {
        let rtl = self.rtl.get() && has_rtl(s);
        let Ok(f) = self.fmt(size, wt, if self.rtl.get() && !rtl { Al::R } else { Al::L }, Face::Text, rtl, self.is_plain(s, Face::Text)) else { return };
        let t: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let Ok(l) = self.dw.CreateTextLayout(&t, &f, w.max(0.0), h) else { return };
            let _ = l.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
            let _ = l.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
            let x = self.mx(x, w);
            self.set(c);
            self.rt.DrawTextLayout(v(x, y), &l, &self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
        }
    }
    /// A filled shape through the points (closed for you).
    pub fn poly(&self, p: &[Vector2], c: Argb) {
        if p.len() < 3 { return; }
        let flipped: Vec<Vector2>;
        let p = if self.rtl.get() { flipped = p.iter().map(|q| v(self.mw - q.X, q.Y)).collect(); &flipped[..] } else { p };
        unsafe {
            let Ok(g) = self.f.CreatePathGeometry() else { return };
            let Ok(s) = g.Open() else { return };
            s.BeginFigure(p[0], D2D1_FIGURE_BEGIN_FILLED); s.AddLines(&p[1..]); s.EndFigure(D2D1_FIGURE_END_CLOSED);
            if s.Close().is_ok() { self.set(c); self.rt.FillGeometry(&g, &self.brush, None); }
        }
    }
    /// A soft round glow that fades from `c` at the centre to nothing at radius `r`.
    pub fn glow(&self, cx: f32, cy: f32, r: f32, c: Argb) {
        let cx = self.mx(cx, 0.0);
        unsafe {
            let st = [D2D1_GRADIENT_STOP { position: 0.0, color: cf(c) }, D2D1_GRADIENT_STOP { position: 1.0, color: cf(c & 0xFFFFFF) }];
            let Ok(s) = self.rt.CreateGradientStopCollection(&st, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
            let p = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: v(cx, cy), gradientOriginOffset: v(0.0, 0.0), radiusX: r, radiusY: r };
            if let Ok(b) = self.rt.CreateRadialGradientBrush(&p, None, &s) { self.rt.FillEllipse(&D2D1_ELLIPSE { point: v(cx, cy), radiusX: r, radiusY: r }, &b) }
        }
    }
    /// An ellipse, filled.
    pub fn oval(&self, cx: f32, cy: f32, rx: f32, ry: f32, c: Argb) { let cx = self.mx(cx, 0.0); self.set(c); unsafe { self.rt.FillEllipse(&D2D1_ELLIPSE { point: v(cx, cy), radiusX: rx, radiusY: ry }, &self.brush) } }
    pub fn clip(&self, x: f32, y: f32, w: f32, h: f32) { let x = self.mx(x, w); unsafe { self.rt.PushAxisAlignedClip(&rc(x, y, w, h), D2D1_ANTIALIAS_MODE_ALIASED) } }
    pub fn unclip(&self) { unsafe { self.rt.PopAxisAlignedClip() } }
    pub fn bitmap(&self, px: &[u8], n: u32) -> Option<ID2D1Bitmap> {
        let p = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
        unsafe { self.rt.CreateBitmap(D2D_SIZE_U { width: n, height: n }, Some(px.as_ptr() as _), n * 4, &p).ok() }
    }
    pub fn image(&self, b: &ID2D1Bitmap, x: f32, y: f32, s: f32) { let x = self.mx(x, s); unsafe { self.rt.DrawBitmap(b, Some(&rc(x, y, s, s)), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None) } }
}
