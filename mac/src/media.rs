//! What the Mac is playing. macOS has no public way to ask, so this uses the framework its own Now Playing menu uses.
//! From macOS 15.4 that framework only answers Apple's programs, so there the question goes through `osascript`, one
//! copy of which runs while the widget is on the dock. Button presses go to the framework directly.
use super::{encode, now_ms, Cmd, Now, KIND, STALE_MS};
use crate::os::*;
use crate::Poster;
use objc2::{class, msg_send};
use std::ffi::{c_char, c_int, c_void};
use std::io::BufRead;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const LIB: &std::ffi::CStr = c"/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote";
fn symbol(name: &std::ffi::CStr) -> Option<*mut c_void> {
    unsafe { let l = libc::dlopen(LIB.as_ptr() as *const c_char, libc::RTLD_LAZY); if l.is_null() { return None; } let s = libc::dlsym(l, name.as_ptr()); (!s.is_null()).then_some(s) }
}
fn press(c: Cmd) {
    let Some(f) = symbol(c"MRMediaRemoteSendCommand") else { return };
    let f: extern "C" fn(c_int, *const c_void) -> bool = unsafe { std::mem::transmute(f) };
    f(match c { Cmd::Toggle => 2, Cmd::Next => 4, Cmd::Prev => 5 }, std::ptr::null());
}
/// Prints a line whenever it looks: playing (1 or 0), title, artist and app, separated by tabs; "-" for nothing.
const SCRIPT: &str = r#"
ObjC.import('Foundation');
$.NSBundle.bundleWithPath('/System/Library/PrivateFrameworks/MediaRemote.framework/').load;
const R = $.NSClassFromString('MRNowPlayingRequest'), out = $.NSFileHandle.fileHandleWithStandardOutput;
const say = s => out.writeData($(s + '\n').dataUsingEncoding($.NSUTF8StringEncoding));
const text = o => { try { const s = ObjC.unwrap(o); return s === undefined || s === null ? '' : String(s).replace(/[\t\r\n]+/g, ' '); } catch (e) { return ''; } };
function run() {
  while (true) {
    let line = '-';
    try {
      const item = R.localNowPlayingItem, info = item.nowPlayingInfo, get = k => text(info.valueForKey('kMRMediaRemoteNowPlayingInfo' + k));
      const title = get('Title'), app = text(R.localNowPlayingPlayerPath.client.displayName);
      if (title || app) line = [R.localIsPlaying ? 1 : 0, title, get('Artist'), app].join('\t');
    } catch (e) {}
    say(line);
    delay(1.5);
  }
}
"#;
fn parse(line: &str) -> Option<Now> {
    let mut f = line.trim_end_matches('\n').split('\t');
    let playing = match f.next()? { "1" => true, "0" => false, _ => return None };
    let mut next = || f.next().unwrap_or("").to_string();
    Some(Now { title: next(), artist: next(), app: next(), playing, prev: true, toggle: true, next: true }).filter(|n| !n.title.is_empty() || !n.app.is_empty())
}
struct Asker { child: Child, last: Arc<Mutex<Option<Now>>> }
impl Asker {
    fn new() -> Option<Asker> {
        let mut child = Command::new("/usr/bin/osascript").args(["-l", "JavaScript", "-e", SCRIPT]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let out = child.stdout.take()?;
        let last = Arc::new(Mutex::new(None));
        let l2 = last.clone();
        std::thread::spawn(move || for line in std::io::BufReader::new(out).lines() { let Ok(line) = line else { return }; if let Ok(mut l) = l2.lock() { *l = parse(&line); } });
        Some(Asker { child, last })
    }
}
impl Drop for Asker { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); } }

/// Before 15.4: ask the framework from here.
fn ask() -> Option<Now> {
    extern "C" { fn dispatch_get_global_queue(kind: isize, flags: usize) -> *mut c_void; }
    let info = symbol(c"MRMediaRemoteGetNowPlayingInfo")?;
    let who = symbol(c"MRMediaRemoteGetNowPlayingApplicationPID")?;
    let playing = symbol(c"MRMediaRemoteGetNowPlayingApplicationIsPlaying")?;
    unsafe {
        let q = dispatch_get_global_queue(0, 0);
        let wait = Duration::from_secs(2);
        let (tx, rx) = channel();
        let b = block2::RcBlock::new(move |d: *mut c_void| { let s = |k: &str| text_of(get(d as Ref, &format!("kMRMediaRemoteNowPlayingInfo{k}"))).unwrap_or_default(); let _ = tx.send((s("Title"), s("Artist"))); });
        let f: extern "C" fn(*mut c_void, *const c_void) = std::mem::transmute(info);
        f(q, &*b as *const _ as _);
        let (title, artist) = rx.recv_timeout(wait).ok()?;
        let (tx, rx) = channel();
        let b = block2::RcBlock::new(move |p: c_int| { let _ = tx.send(p); });
        let f: extern "C" fn(*mut c_void, *const c_void) = std::mem::transmute(who);
        f(q, &*b as *const _ as _);
        let pid = rx.recv_timeout(wait).ok()?;
        let (tx, rx) = channel();
        let b = block2::RcBlock::new(move |on: objc2::runtime::Bool| { let _ = tx.send(on.as_bool()); });
        let f: extern "C" fn(*mut c_void, *const c_void) = std::mem::transmute(playing);
        f(q, &*b as *const _ as _);
        let playing = rx.recv_timeout(wait).unwrap_or(false);
        let app = pool(|| { let a: Id = msg_send![class!(NSRunningApplication), runningApplicationWithProcessIdentifier: pid]; if a.is_null() { return String::new(); } let n: Id = msg_send![a, localizedName]; string(n) });
        Some(Now { title, artist, app, playing, prev: true, toggle: true, next: true }).filter(|n| !n.title.is_empty() || !n.app.is_empty())
    }
}
/// True on macOS 15.4 and later.
fn closed() -> bool { version() >= (15, 4) }
pub fn version() -> (isize, isize) {
    let s = run_text();
    let mut p = s.trim().split('.').map(|x| x.parse().unwrap_or(0));
    (p.next().unwrap_or(0), p.next().unwrap_or(0))
}
fn run_text() -> String { crate::os::run("/usr/bin/sw_vers", &["-productVersion"]).unwrap_or_default() }

pub fn run(p: Poster, rx: Receiver<Cmd>, seen: &AtomicU64) {
    let mut asker = if closed() { Asker::new() } else { None };
    let mut last: Option<Vec<u8>> = None;
    // When osascript itself stops it is started again, but no more than once in a while.
    let mut rest = 0;
    loop {
        if now_ms().saturating_sub(seen.load(Ordering::Relaxed)) > STALE_MS { return; }
        let now = match asker.as_mut() {
            Some(a) => {
                if matches!(a.child.try_wait(), Ok(Some(_))) { rest += 1; if rest > 30 { rest = 0; asker = Asker::new(); } None } else { a.last.lock().ok().and_then(|l| l.clone()) }
            }
            None => ask(),
        };
        let bytes = encode(now.as_ref());
        if last.as_ref() != Some(&bytes) { p.send(KIND, 0, Ok(bytes.clone())); last = Some(bytes); }
        match rx.recv_timeout(Duration::from_secs(1)) {
            // Report again after a press even if nothing changed, so a glyph the widget flipped ahead of time is put right.
            Ok(c) => { press(c); std::thread::sleep(Duration::from_millis(1700)); last = None; }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_the_scripts_lines() {
        let n = parse("1\tMorning Focus\tAmbient\tMusic\n").unwrap();
        assert!(n.playing && n.title == "Morning Focus" && n.artist == "Ambient" && n.app == "Music");
        assert_eq!(parse("-"), None);
        assert_eq!(parse("0\t\t\t"), None);
    }
    /// The script runs on this macOS and answers, whatever is or isn't playing.
    #[test]
    fn the_script_answers() {
        if !closed() { let _ = ask(); return; }
        let mut c = Command::new("/usr/bin/osascript").args(["-l", "JavaScript", "-e", SCRIPT]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let mut line = String::new();
        std::io::BufReader::new(c.stdout.take().unwrap()).read_line(&mut line).unwrap();
        let _ = c.kill(); let _ = c.wait();
        println!("now playing says {line:?}");
        assert!(!line.is_empty());
    }
}
