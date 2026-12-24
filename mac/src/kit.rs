//! AppKit in the small pieces the dock needs: screens, panels that show a drawn picture, menus, questions, timers and
//! cursors. Everything here runs on the main thread.
use crate::gfx::Gfx;
use crate::os::*;
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
use objc2::{class, msg_send, sel};
use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

pub const COMMON: &str = "kCFRunLoopCommonModes";
pub const LEVEL_FLOAT: isize = 3;
pub const LEVEL_NOTE: isize = 25;
pub const LEVEL_POPUP: isize = 101;
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" { fn CGWindowLevelForKey(k: i32) -> i32; }
/// Just above the desktop's icons, and under every window.
pub fn level_desktop() -> isize { unsafe { CGWindowLevelForKey(18) as isize + 1 } }

pub fn app() -> Id { unsafe { msg_send![class!(NSApplication), sharedApplication] } }
/// This program lives in the menu bar and on the screen edge, not in the Dock.
pub fn start_app() { unsafe { let a = app(); let _: Bool = msg_send![a, setActivationPolicy: 1isize]; } }
/// Gives questions the app's own picture, straight from its file.
pub fn app_icon(file: &std::path::Path) {
    pool(|| unsafe {
        let p = ns(&file.to_string_lossy());
        let i: Id = msg_send![class!(NSImage), alloc];
        let i: Id = msg_send![i, initWithContentsOfFile: p.id()];
        if !i.is_null() { ICON.store(i, Ordering::Relaxed); }
    })
}

// ---- screens. Places are in points from the top left of the main screen, y down, as the dock's own drawing is. ----
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Area { pub left: f64, pub top: f64, pub right: f64, pub bottom: f64 }
impl Area {
    pub fn w(&self) -> f64 { self.right - self.left }
    pub fn h(&self) -> f64 { self.bottom - self.top }
    pub fn has(&self, x: f64, y: f64) -> bool { x >= self.left && x < self.right && y >= self.top && y < self.bottom }
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Screen { pub all: Area, pub work: Area, pub id: u32 }
/// The main screen's height, which macOS' upward-running coordinates start from.
fn base() -> f64 {
    unsafe {
        let s: Id = msg_send![class!(NSScreen), screens];
        let n: usize = msg_send![s, count];
        if n == 0 { return 0.0; }
        let m: Id = msg_send![s, objectAtIndex: 0usize];
        let r: Rect = msg_send![m, frame];
        r.s.h
    }
}
pub fn area_of(r: Rect) -> Area { let b = base(); Area { left: r.o.x, top: b - r.o.y - r.s.h, right: r.o.x + r.s.w, bottom: b - r.o.y } }
pub fn rect_of(a: Area) -> Rect { rect(a.left, base() - a.bottom, a.w(), a.h()) }
/// All screens, left to right.
pub fn screens() -> Vec<Screen> {
    pool(|| unsafe {
        let s: Id = msg_send![class!(NSScreen), screens];
        let n: usize = msg_send![s, count];
        let mut v: Vec<Screen> = (0..n).map(|i| { let m: Id = msg_send![s, objectAtIndex: i]; let (f, k): (Rect, Rect) = (msg_send![m, frame], msg_send![m, visibleFrame]); let d: Id = msg_send![m, deviceDescription]; Screen { all: area_of(f), work: area_of(k), id: number_of(get(d as Ref, "NSScreenNumber")).unwrap_or(0.0) as u32 } }).collect();
        v.sort_by(|a, b| a.all.left.total_cmp(&b.all.left).then(a.all.top.total_cmp(&b.all.top)));
        v
    })
}
pub fn pointer() -> (f64, f64) { let p: Point = unsafe { msg_send![class!(NSEvent), mouseLocation] }; (p.x, base() - p.y) }
/// Pixels per point of the screen a window is on.
pub fn backing(win: Id) -> f64 { let s: f64 = unsafe { msg_send![win, backingScaleFactor] }; if s > 0.0 { s } else { 1.0 } }
pub fn frame(win: Id) -> Area { if win.is_null() { return Area::default(); } area_of(unsafe { msg_send![win, frame] }) }
pub fn set_frame(win: Id, a: Area) { unsafe { let _: () = msg_send![win, setFrame: rect_of(a), display: Bool::NO]; } }

// ---- panels ----
/// A panel with nothing of its own: no title bar and a clear background. It never takes the front from the program in
/// use. `keys` lets it take typing.
pub fn panel(keys: bool) -> Id {
    static CLS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    extern "C-unwind" fn yes(_: *mut AnyObject, _: Sel) -> Bool { Bool::YES }
    extern "C-unwind" fn free(_: *mut AnyObject, _: Sel, r: Rect, _: *mut AnyObject) -> Rect { r }
    unsafe {
        let make = |name: &std::ffi::CStr, keys: bool| {
            let mut b = ClassBuilder::new(name, class!(NSPanel)).expect("panel class");
            if keys { b.add_method(sel!(canBecomeKeyWindow), yes as extern "C-unwind" fn(_, _) -> _); }
            // The dock goes exactly where it is put, also where macOS would nudge a window down or sideways.
            b.add_method(sel!(constrainFrameRect:toScreen:), free as extern "C-unwind" fn(_, _, _, _) -> _);
            b.register() as *const AnyClass as usize
        };
        let plain = *CLS.get_or_init(|| make(c"SidebarDockPanel", false));
        static TYPED: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        let c = if keys { *TYPED.get_or_init(|| make(c"SidebarDockTypingPanel", true)) } else { plain };
        let c = &*(c as *const AnyClass);
        let p: Id = msg_send![c, alloc];
        // Borderless and non-activating.
        let p: Id = msg_send![p, initWithContentRect: rect(0.0, 0.0, 320.0, 400.0), styleMask: 128usize, backing: 2usize, defer: Bool::NO];
        let clear: Id = msg_send![class!(NSColor), clearColor];
        let _: () = msg_send![p, setBackgroundColor: clear];
        let _: () = msg_send![p, setOpaque: Bool::NO];
        let _: () = msg_send![p, setHasShadow: Bool::NO];
        let _: () = msg_send![p, setReleasedWhenClosed: Bool::NO];
        let _: () = msg_send![p, setHidesOnDeactivate: Bool::NO];
        let _: () = msg_send![p, setAnimationBehavior: 2isize];
        let _: () = msg_send![p, setAcceptsMouseMovedEvents: Bool::YES];
        p
    }
}
static MOUSE: AtomicUsize = AtomicUsize::new(0);
/// Sets what gets the mouse events of every view made with `view`: it is given the view, what happened and the event.
pub fn on_mouse(f: fn(Id, Mouse, Id)) { MOUSE.store(f as usize, Ordering::Relaxed); }
/// A view that shows a drawn picture.
pub fn view() -> Id {
    static CLS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    fn send(v: *mut AnyObject, m: Mouse, e: *mut AnyObject) { let f = MOUSE.load(Ordering::Relaxed); if f != 0 { let f: fn(Id, Mouse, Id) = unsafe { std::mem::transmute(f) }; pool(|| f(v, m, e)); } }
    extern "C-unwind" fn yes(_: *mut AnyObject, _: Sel) -> Bool { Bool::YES }
    extern "C-unwind" fn first(_: *mut AnyObject, _: Sel, _: *mut AnyObject) -> Bool { Bool::YES }
    macro_rules! on { ($($name:ident $m:expr),*) => { $(extern "C-unwind" fn $name(v: *mut AnyObject, _: Sel, e: *mut AnyObject) { send(v, $m, e) })* } }
    on!(down Mouse::Down, dragged Mouse::Drag, up Mouse::Up, right Mouse::Right, moved Mouse::Move, entered Mouse::Enter, exited Mouse::Exit, wheel Mouse::Wheel);
    unsafe {
        let c = *CLS.get_or_init(|| {
            let mut b = ClassBuilder::new(c"SidebarDockView", class!(NSView)).expect("view class");
            type E = extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject);
            b.add_method(sel!(isFlipped), yes as extern "C-unwind" fn(_, _) -> _);
            b.add_method(sel!(acceptsFirstMouse:), first as extern "C-unwind" fn(_, _, _) -> _);
            b.add_method(sel!(mouseDown:), down as E);
            b.add_method(sel!(mouseDragged:), dragged as E);
            b.add_method(sel!(mouseUp:), up as E);
            b.add_method(sel!(rightMouseDown:), right as E);
            b.add_method(sel!(mouseMoved:), moved as E);
            b.add_method(sel!(mouseEntered:), entered as E);
            b.add_method(sel!(mouseExited:), exited as E);
            b.add_method(sel!(scrollWheel:), wheel as E);
            b.register() as *const AnyClass as usize
        });
        let v: Id = msg_send![&*(c as *const AnyClass), alloc];
        let v: Id = msg_send![v, initWithFrame: rect(0.0, 0.0, 320.0, 400.0)];
        let layer: Id = msg_send![class!(CALayer), layer];
        let _: () = msg_send![v, setLayer: layer];
        let _: () = msg_send![v, setWantsLayer: Bool::YES];
        let _: () = msg_send![v, setAutoresizingMask: 18usize];
        // Entering, leaving and moving, in every program, over whatever part shows.
        let t: Id = msg_send![class!(NSTrackingArea), alloc];
        let t: Id = msg_send![t, initWithRect: rect(0.0, 0.0, 0.0, 0.0), options: 0x283usize, owner: v, userInfo: NIL];
        let _: () = msg_send![v, addTrackingArea: t];
        v
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mouse { Down, Drag, Up, Right, Move, Enter, Exit, Wheel }

/// Puts a finished drawing on a view.
pub fn show_picture(v: Id, g: &Gfx, scale: f64) {
    let Some(i) = g.picture() else { return };
    unsafe {
        let l: Id = msg_send![v, layer];
        let t = class!(CATransaction);
        let _: () = msg_send![t, begin];
        let _: () = msg_send![t, setDisableActions: Bool::YES]; // no cross-fade between one frame and the next
        let _: () = msg_send![l, setContentsScale: scale];
        let _: () = msg_send![l, setContents: i.id()];
        let _: () = msg_send![t, commit];
    }
}
pub fn appearance(o: Id, dark: bool) {
    unsafe {
        let n = ns(if dark { "NSAppearanceNameDarkAqua" } else { "NSAppearanceNameAqua" });
        let a: Id = msg_send![class!(NSAppearance), appearanceNamed: n.id()];
        let _: () = msg_send![o, setAppearance: a];
    }
}
/// An event's position in its window, from the top left, in points.
pub fn at(win: Id, e: Id) -> (f64, f64) { let p: Point = unsafe { msg_send![e, locationInWindow] }; (p.x, frame(win).h() - p.y) }

// ---- the object timers, menus and notices call back on ----
static CHOSEN: AtomicUsize = AtomicUsize::new(0);
static OBJ: AtomicPtr<AnyObject> = AtomicPtr::new(std::ptr::null_mut());
/// Makes the object that receives calls from macOS. `extra` adds the methods the caller wants.
pub fn target(extra: impl FnOnce(&mut ClassBuilder)) -> Id {
    extern "C-unwind" fn chosen(_: *mut AnyObject, _: Sel, i: *mut AnyObject) { let t: isize = unsafe { msg_send![i, tag] }; CHOSEN.store(t as usize, Ordering::Relaxed); }
    let was = OBJ.load(Ordering::Relaxed);
    if !was.is_null() { return was; }
    unsafe {
        let mut b = ClassBuilder::new(c"SidebarDockTarget", class!(NSObject)).expect("target class");
        b.add_method(sel!(chosen:), chosen as extern "C-unwind" fn(_, _, _));
        extra(&mut b);
        let c = b.register();
        let o: Id = msg_send![c, new];
        OBJ.store(o, Ordering::Relaxed);
        o
    }
}
/// A timer that keeps going while a menu or a question is open. End it with `stop_timer`.
pub fn timer(secs: f64, what: Sel) -> Id {
    unsafe {
        let t: Id = msg_send![class!(NSTimer), timerWithTimeInterval: secs, target: target(|_| {}), selector: what, userInfo: NIL, repeats: Bool::YES];
        let l: Id = msg_send![class!(NSRunLoop), mainRunLoop];
        let m = ns(COMMON);
        let _: () = msg_send![l, addTimer: t, forMode: m.id()];
        t
    }
}
pub fn stop_timer(t: &mut Id) { if !t.is_null() { unsafe { let _: () = msg_send![*t, invalidate]; } *t = NIL; } }

// ---- menus ----
/// A menu entry: (label, ticked). An empty label is a dividing line.
pub fn menu(items: &[(String, bool)]) -> usize {
    let me = target(|_| {});
    CHOSEN.store(0, Ordering::Relaxed);
    pool(|| unsafe {
        let m: Id = msg_send![class!(NSMenu), new];
        let _: () = msg_send![m, setAutoenablesItems: Bool::NO];
        if crate::i18n::rtl() { let _: () = msg_send![m, setUserInterfaceLayoutDirection: 1isize]; }
        for (i, (s, on)) in items.iter().enumerate() {
            let it: Id = if s.is_empty() { msg_send![class!(NSMenuItem), separatorItem] } else {
                let (s, none) = (ns(&s.replace("&&", "&")), ns(""));
                let it: Id = msg_send![class!(NSMenuItem), alloc];
                let it: Id = msg_send![it, initWithTitle: s.id(), action: Some(sel!(chosen:)), keyEquivalent: none.id()];
                let _: () = msg_send![it, setTarget: me];
                let _: () = msg_send![it, setTag: i as isize + 1];
                let _: () = msg_send![it, setState: *on as isize];
                it
            };
            let _: () = msg_send![m, addItem: it];
        }
        let p: Point = msg_send![class!(NSEvent), mouseLocation];
        let took: Bool = msg_send![m, popUpMenuPositioningItem: NIL, atLocation: p, inView: NIL];
        if took.as_bool() && CHOSEN.load(Ordering::Relaxed) == 0 {
            // The choice is normally delivered before the menu returns; if not, it is the next thing in line.
            let l: Id = msg_send![class!(NSRunLoop), currentRunLoop];
            let d: Id = msg_send![class!(NSDate), dateWithTimeIntervalSinceNow: 0.05f64];
            let mode = ns("kCFRunLoopDefaultMode");
            let _: Bool = msg_send![l, runMode: mode.id(), beforeDate: d];
        }
        let _: () = msg_send![m, release];
    });
    CHOSEN.swap(0, Ordering::Relaxed)
}
/// The app's own picture, shown in questions.
static ICON: AtomicPtr<AnyObject> = AtomicPtr::new(std::ptr::null_mut());
/// A question with buttons; returns which was pressed, from 0. Return presses the first, Escape the last.
/// This is not NSAlert, because that one waits for macOS' icon service, which can take minutes to answer.
pub fn ask(title: &str, text: &str, buttons: &[&str]) -> usize {
    static CLS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    extern "C-unwind" fn pressed(_: *mut AnyObject, _: Sel, b: *mut AnyObject) {
        unsafe { let t: isize = msg_send![b, tag]; let _: () = msg_send![app(), stopModalWithCode: t]; }
    }
    pool(|| unsafe {
        let c = *CLS.get_or_init(|| {
            let mut b = ClassBuilder::new(c"SidebarDockAnswer", class!(NSObject)).expect("answer class");
            b.add_method(sel!(pressed:), pressed as extern "C-unwind" fn(_, _, _));
            b.register() as *const AnyClass as usize
        });
        let me: Id = msg_send![&*(c as *const AnyClass), new];
        const PAD: f64 = 20.0;
        const PIC: f64 = 56.0;
        const WORDS: f64 = 340.0;
        let rtl = crate::i18n::rtl();
        let label = |s: &str, bold: bool| -> (Id, f64) {
            let s = ns(s);
            let l: Id = msg_send![class!(NSTextField), wrappingLabelWithString: s.id()];
            let f: Id = if bold { msg_send![class!(NSFont), boldSystemFontOfSize: 14.0f64] } else { msg_send![class!(NSFont), systemFontOfSize: 12.0f64] };
            let _: () = msg_send![l, setFont: f];
            let _: () = msg_send![l, setSelectable: Bool::NO];
            if rtl { let _: () = msg_send![l, setBaseWritingDirection: 1isize]; let _: () = msg_send![l, setAlignment: 1isize]; }
            let z: Extent = msg_send![l, sizeThatFits: Extent { w: WORDS, h: 10000.0 }];
            (l, z.h.ceil())
        };
        let ((t, th), (b, bh)) = (label(title, true), label(text, false));
        let keys: Vec<(Id, f64)> = buttons.iter().enumerate().map(|(i, s)| {
            let s = ns(s);
            let k: Id = msg_send![class!(NSButton), buttonWithTitle: s.id(), target: me, action: sel!(pressed:)];
            let _: () = msg_send![k, setTag: i as isize];
            let key = if i == 0 { Some("\r") } else if i + 1 == buttons.len() { Some("\u{1b}") } else { None };
            if let Some(key) = key { let key = ns(key); let _: () = msg_send![k, setKeyEquivalent: key.id()]; }
            let z: Extent = msg_send![k, fittingSize];
            (k, (z.w + 12.0).max(84.0).ceil())
        }).collect();
        let row: f64 = keys.iter().map(|k| k.1 + 8.0).sum::<f64>() - 8.0;
        let w = (PAD * 3.0 + PIC + WORDS).max(row + PAD * 2.0);
        let top = (th + 8.0 + bh).max(PIC);
        let h = PAD + top + PAD + 32.0 + PAD - 4.0;
        // Titled, so that it looks and takes the keyboard as a window of the system does; the bar itself stays empty.
        let p: Id = msg_send![class!(NSPanel), alloc];
        let p: Id = msg_send![p, initWithContentRect: rect(0.0, 0.0, w, h), styleMask: 1usize, backing: 2usize, defer: Bool::NO];
        let _: () = msg_send![p, setReleasedWhenClosed: Bool::NO];
        let _: () = msg_send![p, setHidesOnDeactivate: Bool::NO];
        let name = ns("Sidebar Dock");
        let _: () = msg_send![p, setTitle: name.id()];
        let v: Id = msg_send![p, contentView];
        let put = |o: Id, x: f64, y: f64, ow: f64, oh: f64| {
            let _: () = msg_send![o, setFrame: rect(if rtl { w - x - ow } else { x }, y, ow, oh)];
            let _: () = msg_send![v, addSubview: o];
        };
        let icon = ICON.load(Ordering::Relaxed);
        if !icon.is_null() {
            let i: Id = msg_send![class!(NSImageView), imageViewWithImage: icon];
            put(i, PAD, h - PAD - PIC, PIC, PIC);
        }
        put(t, PAD * 2.0 + PIC, h - PAD - th, WORDS, th);
        put(b, PAD * 2.0 + PIC, h - PAD - th - 8.0 - bh, WORDS, bh);
        let mut x = w - PAD;
        for (k, kw) in &keys { put(*k, x - kw, PAD - 4.0, *kw, 32.0); x -= kw + 8.0; }
        let _: () = msg_send![p, setLevel: LEVEL_POPUP];
        let _: () = msg_send![p, center];
        let _: () = msg_send![app(), activateIgnoringOtherApps: Bool::YES];
        let r: isize = msg_send![app(), runModalForWindow: p];
        let _: () = msg_send![p, orderOut: NIL];
        let _: () = msg_send![p, release];
        let _: () = msg_send![me, release];
        // Closed in some other way counts as the last button, which never does anything.
        if r >= 0 && (r as usize) < buttons.len() { r as usize } else { buttons.len() - 1 }
    })
}

// ---- cursors ----
#[derive(Clone, Copy, PartialEq)]
pub enum Pointer { Arrow, Hand, Wide, Tall, Falling, Rising, Move }
/// macOS lets only the program in front change the pointer unless it has asked for more; the dock is never in front.
pub fn allow_cursors() {
    unsafe {
        let f = |n: &std::ffi::CStr| { let p = libc::dlsym(libc::RTLD_DEFAULT, n.as_ptr()); (!p.is_null()).then_some(p) };
        let (Some(id), Some(set)) = (f(c"_CGSDefaultConnection"), f(c"CGSSetConnectionProperty")) else { return };
        let id: extern "C" fn() -> i32 = std::mem::transmute(id);
        let set: extern "C" fn(i32, i32, Ref, Ref) -> i32 = std::mem::transmute(set);
        set(id(), id(), Cf::str("SetsCursorInBackground").0, kCFBooleanTrue);
    }
}
pub fn set_cursor(p: Pointer) {
    unsafe {
        let c = class!(NSCursor);
        // The diagonal arrows have no public name; without them the plain one is shown.
        let private = |s: Sel| -> Id { let has: bool = msg_send![c, respondsToSelector: s]; if has { objc2::runtime::MessageReceiver::send_message(c, s, ()) } else { msg_send![c, arrowCursor] } };
        let k: Id = match p {
            Pointer::Arrow => msg_send![c, arrowCursor],
            Pointer::Hand => msg_send![c, pointingHandCursor],
            Pointer::Wide => msg_send![c, resizeLeftRightCursor],
            Pointer::Tall => msg_send![c, resizeUpDownCursor],
            Pointer::Move => msg_send![c, openHandCursor],
            Pointer::Falling => private(sel!(_windowResizeNorthWestSouthEastCursor)),
            Pointer::Rising => private(sel!(_windowResizeNorthEastSouthWestCursor)),
        };
        let _: () = msg_send![k, set];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coordinates_turn_over_and_back() {
        let a = Area { left: 10.0, top: 20.0, right: 110.0, bottom: 70.0 };
        assert_eq!(area_of(rect_of(a)), a);
        let s = screens();
        println!("{s:?}");
        assert!(s.iter().all(|s| s.all.w() > 0.0 && s.work.top >= s.all.top && s.work.bottom <= s.all.bottom));
    }
}
