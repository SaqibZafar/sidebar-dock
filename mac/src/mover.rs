//! Watches the windows of other programs and moves those that reach under the pinned dock, by the rules in `room`. It
//! runs on its own thread, because a program that hangs can take long to answer. Moving other programs' windows needs
//! the user's permission: "Accessibility" in System Settings.
use crate::kit::Area;
use crate::os::*;
use crate::room::{same, Keeper, Move, Room, Win};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(o: Ref) -> u8;
    fn AXUIElementCreateApplication(pid: i32) -> Ref;
    fn AXUIElementCreateSystemWide() -> Ref;
    fn AXUIElementSetMessagingTimeout(e: Ref, secs: f32) -> i32;
    fn AXUIElementCopyAttributeValue(e: Ref, name: Ref, v: *mut Ref) -> i32;
    fn AXUIElementSetAttributeValue(e: Ref, name: Ref, v: Ref) -> i32;
    fn AXUIElementIsAttributeSettable(e: Ref, name: Ref, yes: *mut u8) -> i32;
    fn AXValueCreate(kind: u32, v: *const c_void) -> Ref;
    fn AXValueGetValue(v: Ref, kind: u32, out: *mut c_void) -> u8;
    fn AXValueGetTypeID() -> usize;
}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGWindowListCopyWindowInfo(what: u32, to: u32) -> Ref;
    fn CGRectMakeWithDictionaryRepresentation(d: Ref, r: *mut Rect) -> bool;
    fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" { fn CFGetTypeID(r: Ref) -> usize; }

/// Where the dock is pinned, on which display, and whether windows are to make room for it.
#[derive(Clone, Copy)]
pub struct Pin { pub room: Room, pub display: u32, pub make: bool }
static PIN: Mutex<Option<Pin>> = Mutex::new(None);
static ALLOWED: AtomicBool = AtomicBool::new(false);
/// A window on screen is still to be put back.
static OWES: AtomicBool = AtomicBool::new(false);
/// Says where the dock is pinned, or None when it isn't: windows that were moved then go back.
pub fn set(p: Option<Pin>) { if let Ok(mut g) = PIN.lock() { *g = p; } }
/// True when macOS lets this program move other programs' windows.
pub fn allowed() -> bool { ALLOWED.load(Ordering::Relaxed) }
/// Has macOS ask the user for the permission. An entry left by an earlier version no longer counts, although its switch
/// in System Settings still looks on, so it is removed first.
pub fn request(id: &str) {
    if unsafe { AXIsProcessTrusted() } != 0 { return; }
    let _ = run("/usr/bin/tccutil", &["reset", "Accessibility", id]);
    // macOS' own question, which also puts the app on the list in System Settings.
    unsafe { let k = Cf::str("AXTrustedCheckOptionPrompt"); let d = Cf::dict(&[(k.0, kCFBooleanTrue)]); AXIsProcessTrustedWithOptions(d.0); }
    // The question is shown by a program of macOS' own. When it does not turn up, the page in System Settings is opened.
    std::thread::spawn(|| {
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(500));
            if allowed() || pool(|| listed(1000)).iter().any(|w| crate::data::path_of(w.pid as u32).to_lowercase().contains("universalaccessauthwarn")) { return; }
        }
        open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility");
    });
}
/// Puts the windows back before the dock closes, for as long as a user would wait.
pub fn leave() {
    static LEFT: AtomicBool = AtomicBool::new(false);
    set(None);
    if LEFT.swap(true, Ordering::Relaxed) { return; }
    let began = Instant::now();
    while OWES.load(Ordering::Relaxed) && began.elapsed() < Duration::from_millis(1500) { std::thread::sleep(Duration::from_millis(20)); }
}

pub fn start() {
    ALLOWED.store(unsafe { AXIsProcessTrusted() } != 0, Ordering::Relaxed);
    std::thread::spawn(|| {
        // No answer within this many seconds counts as none, for every program.
        unsafe { if let Some(all) = Cf::own(AXUIElementCreateSystemWide()) { AXUIElementSetMessagingTimeout(all.0, 0.6); } }
        let (t0, mut keeper, mut asked, mut full) = (Instant::now(), Keeper::default(), Instant::now(), false);
        // Programs that did not answer, and until when they are left alone.
        let (mut busy, mut swept): (HashMap<i32, f64>, f64) = (HashMap::new(), 0.0);
        loop {
            let pin = PIN.lock().ok().and_then(|g| *g);
            let room = pin.filter(|p| p.make).map(|p| p.room);
            if asked.elapsed().as_millis() > 1000 { asked = Instant::now(); ALLOWED.store(unsafe { AXIsProcessTrusted() } != 0, Ordering::Relaxed); }
            let moves = allowed() && (room.is_some() || keeper.owes());
            if !moves { OWES.store(false, Ordering::Relaxed); }
            if !moves && pin.is_none() { full = false; std::thread::sleep(Duration::from_millis(250)); continue; }
            let mut near = false;
            pool(|| {
                let (now, mut list) = (t0.elapsed().as_secs_f64(), windows());
                // The dock gets out of the way of a program that fills the screen, as it does on Windows.
                let fills = pin.is_some_and(|p| full_space(p.display) || list.iter().find(|w| p.room.all.has((w.at.left + w.at.right) / 2.0, (w.at.top + w.at.bottom) / 2.0)).is_some_and(|w| p.room.whole(w.at)));
                if fills != full { full = fills; crate::post_full(full); }
                // While a mouse button is down the user may be moving or resizing a window.
                if !moves || full || unsafe { CGEventSourceButtonState(0, 0) } { return; }
                if now - swept > 20.0 { swept = now; if let Some(ids) = existing() { keeper.forget_all_but(&ids); } }
                busy.retain(|_, until| *until > now);
                list.retain(|w| !busy.contains_key(&w.pid));
                for m in keeper.step(now, room.as_ref(), &list) {
                    // One wait for each program is enough.
                    if busy.contains_key(&m.pid) { keeper.later(m.id); continue; }
                    match carry_out(&m) { Outcome::Done => {} Outcome::Refused => keeper.refused(m.id, now), Outcome::Busy => { busy.insert(m.pid, now + 3.0); keeper.later(m.id); } }
                }
                list.retain(|w| !busy.contains_key(&w.pid));
                near = keeper.owes_any(&list);
                OWES.store(near, Ordering::Relaxed);
            });
            std::thread::sleep(Duration::from_millis(if pin.is_some() { 150 } else if near { 60 } else { 400 }));
        }
    });
}
/// The display shows a full-screen Space, one macOS made for a single program or two side by side. There is no public
/// way to ask; where the private one is missing the answer is no.
fn full_space(display: u32) -> bool {
    extern "C" { fn CGDisplayCreateUUIDFromDisplayID(d: u32) -> Ref; fn CFUUIDCreateString(a: Ref, u: Ref) -> Ref; }
    static F: std::sync::OnceLock<(usize, usize)> = std::sync::OnceLock::new();
    let (a, b) = *F.get_or_init(|| unsafe { (libc::dlsym(libc::RTLD_DEFAULT, c"CGSMainConnectionID".as_ptr()) as usize, libc::dlsym(libc::RTLD_DEFAULT, c"CGSCopyManagedDisplaySpaces".as_ptr()) as usize) });
    if a == 0 || b == 0 { return false; }
    unsafe {
        let me: extern "C" fn() -> i32 = std::mem::transmute(a);
        let spaces: extern "C" fn(i32) -> Ref = std::mem::transmute(b);
        let Some(l) = Cf::own(spaces(me())) else { return false };
        let name = Cf::own(CGDisplayCreateUUIDFromDisplayID(display)).and_then(|u| Cf::own(CFUUIDCreateString(std::ptr::null(), u.0))).and_then(|s| text_of(s.0));
        let n = CFArrayGetCount(l.0);
        (0..n).map(|i| CFArrayGetValueAtIndex(l.0, i)).any(|d| {
            // With one set of Spaces for all displays there is a single entry, called "Main".
            (n == 1 || text_of(get(d, "Display Identifier")) == name) && number_of(get(get(d, "Current Space"), "type")) == Some(4.0)
        })
    }
}
/// The numbers of all windows there are, minimised ones and those on other Spaces included.
fn existing() -> Option<std::collections::HashSet<u32>> {
    let l = Cf::own(unsafe { CGWindowListCopyWindowInfo(0, 0) })?;
    let id = Cf::str("kCGWindowNumber");
    let v: std::collections::HashSet<u32> = (0..unsafe { CFArrayGetCount(l.0) }).filter_map(|i| number_of(get_ref(unsafe { CFArrayGetValueAtIndex(l.0, i) }, id.0))).map(|n| n as u32).collect();
    (!v.is_empty()).then_some(v)
}
/// The ordinary windows on screen that belong to other programs, the front one first.
fn windows() -> Vec<Win> { listed(0) }
/// The same, with those floating up to this level.
fn listed(up_to: i32) -> Vec<Win> {
    let me = std::process::id() as i32;
    let mut v = vec![];
    unsafe {
        // On screen, without the desktop.
        let Some(l) = Cf::own(CGWindowListCopyWindowInfo(1 | 16, 0)) else { return v };
        let (layer, alpha, pid, id, bounds) = (Cf::str("kCGWindowLayer"), Cf::str("kCGWindowAlpha"), Cf::str("kCGWindowOwnerPID"), Cf::str("kCGWindowNumber"), Cf::str("kCGWindowBounds"));
        for i in 0..CFArrayGetCount(l.0) {
            let d = CFArrayGetValueAtIndex(l.0, i);
            let num = |k: &Cf| number_of(get_ref(d, k.0));
            if num(&layer).is_none_or(|l| l < 0.0 || l > up_to as f64) || num(&alpha).is_none_or(|a| a <= 0.01) { continue; }
            let (Some(pid), Some(id)) = (num(&pid), num(&id)) else { continue };
            let b = get_ref(d, bounds.0);
            let mut r = Rect::default();
            if pid as i32 == me || b.is_null() || !CGRectMakeWithDictionaryRepresentation(b, &mut r) || r.s.w < 100.0 || r.s.h < 60.0 { continue; }
            v.push(Win { id: id as u32, pid: pid as i32, at: Area { left: r.o.x, top: r.o.y, right: r.o.x + r.s.w, bottom: r.o.y + r.s.h } });
        }
    }
    v
}
fn ask(e: &Cf, name: &str) -> Result<Cf, i32> { unsafe { let mut v: Ref = std::ptr::null(); match AXUIElementCopyAttributeValue(e.0, Cf::str(name).0, &mut v) { 0 => Cf::own(v).ok_or(0), e => Err(e) } } }
fn attr(e: &Cf, name: &str) -> Option<Cf> { ask(e, name).ok() }
fn on(e: &Cf, name: &str) -> bool { attr(e, name).and_then(|v| number_of(v.0)).unwrap_or(0.0) != 0.0 }
fn can_set(e: &Cf, name: &str) -> bool { let mut y = 0u8; unsafe { AXUIElementIsAttributeSettable(e.0, Cf::str(name).0, &mut y) == 0 && y != 0 } }
fn place_of(e: &Cf) -> Option<Area> {
    let (p, s) = (attr(e, "AXPosition")?, attr(e, "AXSize")?);
    let (mut o, mut z) = (Point::default(), Extent::default());
    unsafe {
        if CFGetTypeID(p.0) != AXValueGetTypeID() || CFGetTypeID(s.0) != AXValueGetTypeID() { return None; }
        if AXValueGetValue(p.0, 1, &mut o as *mut _ as _) == 0 || AXValueGetValue(s.0, 2, &mut z as *mut _ as _) == 0 { return None; }
    }
    Some(Area { left: o.x, top: o.y, right: o.x + z.w, bottom: o.y + z.h })
}
/// The window's number, which is how the window list and the accessibility calls are matched. Not a public call, so
/// without it the place alone has to do.
fn number(e: &Cf) -> Option<u32> {
    static F: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let f = *F.get_or_init(|| unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"_AXUIElementGetWindow".as_ptr()) as usize });
    if f == 0 { return None; }
    let f: extern "C" fn(Ref, *mut u32) -> i32 = unsafe { std::mem::transmute(f) };
    let mut id = 0;
    (f(e.0, &mut id) == 0 && id != 0).then_some(id)
}
/// Refused: not a window that should or can be moved. Busy: its program did not answer in time.
#[derive(PartialEq, Debug)]
enum Outcome { Done, Refused, Busy }
fn carry_out(m: &Move) -> Outcome {
    use Outcome::*;
    let Some(app) = (unsafe { Cf::own(AXUIElementCreateApplication(m.pid)) }) else { return Refused };
    let list = match ask(&app, "AXWindows") { Ok(l) => l, Err(-25204) => return Busy, Err(_) => return Refused };
    let n = unsafe { CFArrayGetCount(list.0) };
    let all: Vec<Cf> = (0..n).filter_map(|i| Cf::keep(unsafe { CFArrayGetValueAtIndex(list.0, i) })).collect();
    let Some(w) = all.iter().find(|w| match number(w) { Some(id) => id == m.id, None => place_of(w).is_some_and(|a| same(a, m.from)) }) else { return Refused };
    // Panels, sheets and full-screen windows keep their place.
    let kind = attr(w, "AXSubrole").and_then(|s| text_of(s.0)).unwrap_or_default();
    if !(kind == "AXStandardWindow" || kind == "AXDialog") || on(w, "AXFullScreen") || on(w, "AXMinimized") || !can_set(w, "AXPosition") { return Refused; }
    // Shown at another place or size than it really has, as Stage Manager and Mission Control do.
    if !place_of(w).is_some_and(|a| near(a, m.from)) { return Refused; }
    let sized = (m.to.w() - m.from.w()).abs() > 1.0 && can_set(w, "AXSize");
    let size = || unsafe { let z = Extent { w: m.to.w(), h: m.to.h() }; if let Some(v) = Cf::own(AXValueCreate(2, &z as *const _ as _)) { AXUIElementSetAttributeValue(w.0, Cf::str("AXSize").0, v.0); } };
    let go = |x: f64| unsafe { let p = Point { x, y: m.to.top }; if let Some(v) = Cf::own(AXValueCreate(1, &p as *const _ as _)) { AXUIElementSetAttributeValue(w.0, Cf::str("AXPosition").0, v.0); } };
    // Size first when narrowing, so that the window never sticks out; macOS may hold a size back at a screen's edge, so
    // it is set again once the window is in place.
    if sized { size(); }
    if (m.to.left - m.from.left).abs() > 0.5 || (m.to.top - m.from.top).abs() > 0.5 { go(m.to.left); if sized { size(); } }
    Done
}
fn near(a: Area, b: Area) -> bool { (a.left - b.left).abs() < 4.0 && (a.top - b.top).abs() < 4.0 && (a.w() - b.w()).abs() < 4.0 && (a.h() - b.h()).abs() < 4.0 }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lists_windows_and_asks_politely() {
        let v = windows();
        println!("{} windows, allowed {}", v.len(), unsafe { AXIsProcessTrusted() });
        println!("full screen: {}", crate::kit::screens().iter().any(|s| full_space(s.id)));
        assert!(v.iter().all(|w| w.at.w() >= 100.0 && w.pid > 0));
        // Nothing with this number: refused, not crashed.
        assert_ne!(carry_out(&Move { id: u32::MAX, pid: std::process::id() as i32, from: Area::default(), to: Area::default() }), Outcome::Done);
        assert!(existing().is_none_or(|e| v.iter().all(|w| e.contains(&w.id))));
    }
}
