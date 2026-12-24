//! The macOS calls the dock uses, declared by hand, and small helpers around them.
#![allow(non_upper_case_globals, non_snake_case)]
use objc2::encode::{Encode, Encoding};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use std::ffi::{c_char, c_void};

pub type Id = *mut AnyObject;
pub type Ref = *const c_void;
pub const NIL: Id = std::ptr::null_mut();

#[repr(C)] #[derive(Clone, Copy, Default, Debug, PartialEq)] pub struct Point { pub x: f64, pub y: f64 }
#[repr(C)] #[derive(Clone, Copy, Default, Debug, PartialEq)] pub struct Extent { pub w: f64, pub h: f64 }
#[repr(C)] #[derive(Clone, Copy, Default, Debug, PartialEq)] pub struct Rect { pub o: Point, pub s: Extent }
#[repr(C)] #[derive(Clone, Copy, Debug)] pub struct Affine { pub a: f64, pub b: f64, pub c: f64, pub d: f64, pub tx: f64, pub ty: f64 }
#[repr(C)] #[derive(Clone, Copy, Debug)] pub struct Range { pub at: isize, pub len: isize }
unsafe impl Encode for Point { const ENCODING: Encoding = Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]); }
unsafe impl Encode for Extent { const ENCODING: Encoding = Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]); }
unsafe impl Encode for Rect { const ENCODING: Encoding = Encoding::Struct("CGRect", &[Point::ENCODING, Extent::ENCODING]); }
pub fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect { Rect { o: Point { x, y }, s: Extent { w, h } } }

#[link(name = "AppKit", kind = "framework")]
extern "C" {}
#[link(name = "QuartzCore", kind = "framework")]
extern "C" {}
#[link(name = "CoreLocation", kind = "framework")]
extern "C" {}
#[link(name = "Foundation", kind = "framework")]
extern "C" { pub fn NSSetUncaughtExceptionHandler(f: Option<extern "C" fn(Id)>); }

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    pub static kCFTypeDictionaryKeyCallBacks: c_void;
    pub static kCFTypeDictionaryValueCallBacks: c_void;
    pub static kCFTypeArrayCallBacks: c_void;
    pub static kCFBooleanTrue: Ref;
    static kCFLocaleCountryCode: Ref;
    pub fn CFRelease(r: Ref);
    pub fn CFRetain(r: Ref) -> Ref;
    fn CFStringCreateWithBytes(a: Ref, b: *const u8, n: isize, enc: u32, ext: u8) -> Ref;
    fn CFStringGetLength(s: Ref) -> isize;
    fn CFStringGetMaximumSizeForEncoding(n: isize, enc: u32) -> isize;
    fn CFStringGetCString(s: Ref, b: *mut c_char, n: isize, enc: u32) -> u8;
    fn CFStringGetTypeID() -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFDictionaryGetTypeID() -> usize;
    fn CFGetTypeID(r: Ref) -> usize;
    fn CFNumberCreate(a: Ref, kind: isize, v: *const c_void) -> Ref;
    fn CFNumberGetValue(n: Ref, kind: isize, v: *mut c_void) -> u8;
    fn CFBooleanGetValue(b: Ref) -> u8;
    fn CFDictionaryCreate(a: Ref, k: *const Ref, v: *const Ref, n: isize, kc: *const c_void, vc: *const c_void) -> Ref;
    fn CFDictionaryGetValue(d: Ref, k: Ref) -> Ref;
    fn CFArrayCreate(a: Ref, v: *const Ref, n: isize, c: *const c_void) -> Ref;
    pub fn CFArrayGetCount(a: Ref) -> isize;
    pub fn CFArrayGetValueAtIndex(a: Ref, i: isize) -> Ref;
    pub fn CFDataCreate(a: Ref, b: *const u8, n: isize) -> Ref;
    pub fn CFSetCreate(a: Ref, v: *const Ref, n: isize, c: *const c_void) -> Ref;
    pub static kCFTypeSetCallBacks: c_void;
    fn CFLocaleCopyCurrent() -> Ref;
    fn CFLocaleGetValue(l: Ref, k: Ref) -> Ref;
    fn CFLocaleCopyPreferredLanguages() -> Ref;
    fn CFTimeZoneCopySystem() -> Ref;
    fn CFTimeZoneCreateWithName(a: Ref, name: Ref, abbr: u8) -> Ref;
    fn CFTimeZoneGetSecondsFromGMT(z: Ref, at: f64) -> f64;
    pub fn CFURLCreateFromFileSystemRepresentation(a: Ref, b: *const u8, n: isize, dir: u8) -> Ref;
}
const UTF8: u32 = 0x0800_0100;

/// A Core Foundation object this program owns; released when dropped.
pub struct Cf(pub Ref);
impl Cf {
    /// Takes over an object that came from a Create or Copy call; None when the call failed.
    pub fn own(r: Ref) -> Option<Cf> { (!r.is_null()).then_some(Cf(r)) }
    /// Keeps an object that belongs to something else.
    pub fn keep(r: Ref) -> Option<Cf> { if r.is_null() { None } else { unsafe { Some(Cf(CFRetain(r))) } } }
    pub fn str(s: &str) -> Cf { unsafe { Cf(CFStringCreateWithBytes(std::ptr::null(), s.as_ptr(), s.len() as isize, UTF8, 0)) } }
    pub fn f64(v: f64) -> Cf { unsafe { Cf(CFNumberCreate(std::ptr::null(), 13, &v as *const f64 as _)) } }
    pub fn i64(v: i64) -> Cf { unsafe { Cf(CFNumberCreate(std::ptr::null(), 4, &v as *const i64 as _)) } }
    pub fn dict(pairs: &[(Ref, Ref)]) -> Cf {
        let (k, v): (Vec<Ref>, Vec<Ref>) = pairs.iter().copied().unzip();
        unsafe { Cf(CFDictionaryCreate(std::ptr::null(), k.as_ptr(), v.as_ptr(), k.len() as isize, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks)) }
    }
    pub fn array(v: &[Ref]) -> Cf { unsafe { Cf(CFArrayCreate(std::ptr::null(), v.as_ptr(), v.len() as isize, &kCFTypeArrayCallBacks)) } }
}
impl Clone for Cf { fn clone(&self) -> Cf { unsafe { Cf(CFRetain(self.0)) } } }
impl Drop for Cf { fn drop(&mut self) { if !self.0.is_null() { unsafe { CFRelease(self.0) } } } }

pub fn text_of(s: Ref) -> Option<String> {
    unsafe {
        if s.is_null() || CFGetTypeID(s) != CFStringGetTypeID() { return None; }
        let max = CFStringGetMaximumSizeForEncoding(CFStringGetLength(s), UTF8) + 1;
        let mut b = vec![0u8; max as usize];
        if CFStringGetCString(s, b.as_mut_ptr() as _, max, UTF8) == 0 { return None; }
        let n = b.iter().position(|&c| c == 0).unwrap_or(0);
        b.truncate(n);
        String::from_utf8(b).ok()
    }
}
pub fn number_of(n: Ref) -> Option<f64> {
    unsafe {
        if n.is_null() { return None; }
        if CFGetTypeID(n) == CFBooleanGetTypeID() { return Some(CFBooleanGetValue(n) as f64); }
        if CFGetTypeID(n) != CFNumberGetTypeID() { return None; }
        let mut v = 0f64;
        CFNumberGetValue(n, 13, &mut v as *mut f64 as _);
        Some(v)
    }
}
/// A value in a dictionary, borrowed from it. Null when it is not there or `d` is not a dictionary.
pub fn get(d: Ref, key: &str) -> Ref { get_ref(d, Cf::str(key).0) }
pub fn get_ref(d: Ref, key: Ref) -> Ref { unsafe { if d.is_null() || CFGetTypeID(d) != CFDictionaryGetTypeID() { std::ptr::null() } else { CFDictionaryGetValue(d, key) } } }

/// Two-letter country of the Mac's region, such as "PK".
pub fn country() -> String {
    unsafe { Cf::own(CFLocaleCopyCurrent()).and_then(|l| text_of(CFLocaleGetValue(l.0, kCFLocaleCountryCode))).unwrap_or_default() }
}
/// The first of the Mac's preferred languages, such as "ur-PK".
pub fn language() -> String {
    unsafe { Cf::own(CFLocaleCopyPreferredLanguages()).filter(|a| CFArrayGetCount(a.0) > 0).and_then(|a| text_of(CFArrayGetValueAtIndex(a.0, 0))).unwrap_or_else(|| "en".into()) }
}

// ---- time ----
/// Core Foundation counts seconds from 1 January 2001.
const EPOCH: f64 = 978307200.0;
pub fn unix_now() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) }
/// The Mac's own offset from UTC in seconds at a moment (Unix seconds), daylight saving included.
pub fn utc_offset(unix: i64) -> i64 { unsafe { Cf::own(CFTimeZoneCopySystem()).map_or(0, |z| CFTimeZoneGetSecondsFromGMT(z.0, unix as f64 - EPOCH) as i64) } }
/// The same for a named zone such as "Asia/Karachi"; None when macOS does not have it.
pub fn zone_offset(name: &str, unix: i64) -> Option<i64> {
    let name = Cf::str(name);
    unsafe { Cf::own(CFTimeZoneCreateWithName(std::ptr::null(), name.0, 0)).map(|z| CFTimeZoneGetSecondsFromGMT(z.0, unix as f64 - EPOCH) as i64) }
}

// ---- Objective-C helpers ----
/// Runs `f` with its own pool, so temporary objects go at the end of it.
pub fn pool<T>(f: impl FnOnce() -> T) -> T { objc2::rc::autoreleasepool(|_| f()) }
/// A string object that lasts as long as the returned value.
pub fn ns(s: &str) -> Cf { Cf::str(s) } // CFString and NSString are the same object
impl Cf { pub fn id(&self) -> Id { self.0 as Id } }
pub fn string(s: Id) -> String { text_of(s as Ref).unwrap_or_default() }

pub fn open_url(url: &str) {
    pool(|| unsafe {
        let s = ns(url);
        let u: Id = msg_send![class!(NSURL), URLWithString: s.id()];
        if u.is_null() { return; }
        let w: Id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let _: bool = msg_send![w, openURL: u];
    })
}
pub fn low_power() -> bool {
    pool(|| unsafe {
        let p: Id = msg_send![class!(NSProcessInfo), processInfo];
        let has: bool = msg_send![p, respondsToSelector: objc2::sel!(isLowPowerModeEnabled)];
        if has { msg_send![p, isLowPowerModeEnabled] } else { false }
    })
}
/// Runs a program and returns what it printed, or what it said went wrong.
pub fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let o = std::process::Command::new(program).args(args).stdin(std::process::Stdio::null()).output().map_err(|e| e.to_string())?;
    if o.status.success() { Ok(String::from_utf8_lossy(&o.stdout).into_owned()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}

// ---- web requests ----
/// Fetches an http or https address through macOS' own networking, which follows the Mac's proxy settings.
pub fn get_as(url: &str, headers: &[(&str, &str)], agent: &str) -> Result<Vec<u8>, String> {
    use block2::RcBlock;
    use std::sync::mpsc::channel;
    if !(url.starts_with("https://") || url.starts_with("http://")) { return Err("The address is not valid".into()); }
    pool(|| unsafe {
        let s = ns(url);
        let u: Id = msg_send![class!(NSURL), URLWithString: s.id()];
        if u.is_null() { return Err("The address is not valid".to_string()); }
        let req: Id = msg_send![class!(NSMutableURLRequest), requestWithURL: u];
        let _: () = msg_send![req, setTimeoutInterval: 15.0f64];
        for (k, v) in headers.iter().chain(&[("User-Agent", agent)]) { let (k, v) = (ns(k), ns(v)); let _: () = msg_send![req, setValue: v.id(), forHTTPHeaderField: k.id()]; }
        let cfg: Id = msg_send![class!(NSURLSessionConfiguration), ephemeralSessionConfiguration];
        // A server that trickles data must not hold a thread for ever.
        let _: () = msg_send![cfg, setTimeoutIntervalForResource: 60.0f64];
        let session: Id = msg_send![class!(NSURLSession), sessionWithConfiguration: cfg];
        let (tx, rx) = channel::<Result<Vec<u8>, String>>();
        let done = RcBlock::new(move |data: Id, resp: Id, err: Id| {
            let r = if !err.is_null() {
                let m: Id = msg_send![err, localizedDescription];
                Err(format!("Could not reach the server ({})", string(m)))
            } else {
                let code: isize = if resp.is_null() { 0 } else { msg_send![resp, statusCode] };
                let n: usize = if data.is_null() { 0 } else { msg_send![data, length] };
                if n > crate::net::MAX { Err("The reply was too large".into()) }
                else if !(200..300).contains(&code) { Err(format!("The server answered with error {code}")) }
                else if n == 0 { Ok(vec![]) }
                else { let p: *const c_void = msg_send![data, bytes]; Ok(std::slice::from_raw_parts(p as *const u8, n).to_vec()) }
            };
            let _ = tx.send(r);
        });
        let task: Id = msg_send![session, dataTaskWithRequest: req, completionHandler: &*done];
        // Large replies are known to be large before they are fetched, when the server says so.
        let _: () = msg_send![task, resume];
        let began = std::time::Instant::now();
        let r = loop {
            match rx.recv_timeout(std::time::Duration::from_millis(100)) {
                Ok(r) => break r,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break Err("Could not reach the server".into()),
                Err(_) => {
                    let got: i64 = msg_send![task, countOfBytesReceived];
                    let want: i64 = msg_send![task, countOfBytesExpectedToReceive];
                    if got.max(want) > crate::net::MAX as i64 { let _: () = msg_send![task, cancel]; break Err("The reply was too large".into()); }
                    if began.elapsed().as_secs() > 65 { let _: () = msg_send![task, cancel]; break Err("The server was too slow".into()); }
                }
            }
        };
        let _: () = msg_send![session, finishTasksAndInvalidate];
        r
    })
}

// ---- battery ----
#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOPSCopyPowerSourcesInfo() -> Ref;
    fn IOPSCopyPowerSourcesList(b: Ref) -> Ref;
    fn IOPSGetPowerSourceDescription(b: Ref, s: Ref) -> Ref;
    fn IOPSGetProvidingPowerSourceType(b: Ref) -> Ref;
}
/// The battery in the shape the widget expects: on mains, flags (8 charging, 128 none), percent, saver, seconds left.
pub fn battery() -> (u8, u8, u8, u8, u32) {
    let saver = low_power() as u8;
    unsafe {
        let Some(info) = Cf::own(IOPSCopyPowerSourcesInfo()) else { return (1, 128, 255, saver, u32::MAX) };
        let mains = text_of(IOPSGetProvidingPowerSourceType(info.0)).is_none_or(|s| s == "AC Power") as u8;
        let Some(list) = Cf::own(IOPSCopyPowerSourcesList(info.0)) else { return (mains, 128, 255, saver, u32::MAX) };
        for i in 0..CFArrayGetCount(list.0) {
            let d = IOPSGetPowerSourceDescription(info.0, CFArrayGetValueAtIndex(list.0, i));
            // A UPS is listed too; the widget is about the Mac's own battery.
            if text_of(get(d, "Type")).as_deref() != Some("InternalBattery") { continue; }
            let (cur, max) = (number_of(get(d, "Current Capacity")).unwrap_or(0.0), number_of(get(d, "Max Capacity")).unwrap_or(100.0));
            let pct = if max > 0.0 { (cur / max * 100.0).round().clamp(0.0, 100.0) as u8 } else { 255 };
            let charging = number_of(get(d, "Is Charging")).unwrap_or(0.0) != 0.0;
            let mins = number_of(get(d, "Time to Empty")).unwrap_or(-1.0);
            return (mains, if charging { 8 } else { 0 }, pct, saver, if mins > 0.0 { mins as u32 * 60 } else { u32::MAX });
        }
        (mains, 128, 255, saver, u32::MAX)
    }
}
