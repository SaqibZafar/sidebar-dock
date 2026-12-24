//! Now playing: what any app is playing (Spotify, a browser, Media Player), with previous, play/pause and next.
//!
//! Windows' media session calls are asynchronous and can be slow, so they all run on one worker thread. The worker
//! polls about once a second, sends what it finds to `data` only when it has changed, and carries out button presses
//! that arrive over a channel. It runs only while the widget is on the dock: paint and tick keep it alive, and it
//! stops by itself a few seconds after they stop.
//! The square is drawn, not album art: decoding cover images would need an image decoder the program does not carry.
use super::*;
#[cfg(windows)]
use crate::Poster;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
#[cfg(windows)]
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, OnceLock};
#[cfg(windows)]
use std::time::Duration;
use std::time::Instant;

/// What is playing, as the widget shows it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Now { pub title: String, pub artist: String, pub app: String, pub playing: bool, pub prev: bool, pub toggle: bool, pub next: bool }

#[derive(Default)]
pub struct State {
    /// None while nothing is playing (or nothing has been heard yet).
    now: Option<Now>,
    worker: Option<Worker>,
}
/// The running worker: where button presses go, when the widget was last seen, and whether the worker has quit.
struct Worker { tx: Sender<Cmd>, seen: Arc<AtomicU64>, done: Arc<AtomicBool> }

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cmd { Prev, Toggle, Next }

pub static SPEC: Spec = Spec { id: "media", name: "Now playing", height, paint, click, tick, data, settings: no_settings, animated: still };
const KIND: usize = MEDIA;
/// The worker quits when the widget has not been painted or ticked for this long (it was removed, or the dock is covered).
const STALE_MS: u64 = 5000;

fn height(_: &App, size: Size, _w: f32) -> f32 { match size { Size::S => 62.0, Size::M => 76.0, Size::L => 150.0 } }

fn sample() -> Now {
    Now { title: "Morning Focus".into(), artist: "Ambient Collective".into(), app: "Spotify".into(), playing: true, prev: true, toggle: true, next: true }
}

fn paint(a: &mut App, r: R, size: Size) {
    keep(a);
    a.card(r);
    let now = if a.demo { Some(sample()) } else { a.ws.media.now.clone() };
    let (ink, ink2, dim) = (a.th.ink, a.th.ink2, a.th.dim);
    let has = now.is_some();
    let np = now.unwrap_or_default();
    let title = if !has { t("Nothing playing").to_string() } else if !np.title.is_empty() { np.title.clone() } else if !np.app.is_empty() { np.app.clone() } else { t("Unknown title").to_string() };
    match size {
        Size::S => {
            let (x, w) = (r.x + 10.0, r.w - 20.0);
            let sq = 34.0;
            let sy = r.y + (r.h - sq) / 2.0;
            square(a, x, sy, sq, &np, has);
            // The play/pause glyph on the trailing side doubles as the button.
            let (bw, bx) = (24.0, x + w - 22.0);
            let tx = x + sq + 9.0;
            let tw = bx - tx - 2.0;
            if has {
                a.g.text(&title, tx, r.y + 12.0, tw, 19.0, BODY, 600, ink, Al::L);
                a.g.text(&np.artist, tx, r.y + 31.0, tw, 17.0, META, 400, ink2, Al::L);
            } else if a.g.width(&title, BODY, 600) <= tw {
                a.g.text(&title, tx, r.y, tw, r.h, BODY, 600, ink2, Al::L);
            } else {
                // "Nothing playing" is wider than the tile's text column: two lines read better than "Nothing…".
                a.g.para(&title, tx, r.y + 14.0, tw, 36.0, BODY, 600, ink2);
            }
            let live = has && np.toggle;
            let hot = live && a.wz(KIND, 2, bx, sy + (sq - bw) / 2.0, bw, bw);
            if hot { let hv = a.th.hover; a.g.fill(bx, sy + (sq - bw) / 2.0, bw, bw, 6.0, hv); }
            let k = a.g.ltr(bx, bw);
            glyph(a, if np.playing { Glyph::Pause } else { Glyph::Play }, bx + bw / 2.0, sy + sq / 2.0, 12.0, if live { if hot { ink } else { ink2 } } else { alpha(dim, 0.6) });
            a.g.unltr(k);
        }
        Size::M => {
            let (ix, iw, y) = (r.x + 12.0, r.w - 24.0, r.y);
            header(a, ix, iw, y, &np, has);
            let (sq, sy) = (34.0, y + 32.0);
            square(a, ix, sy, sq, &np, has);
            let (bw, bh, gap) = (30.0, 26.0, 6.0);
            let bx = ix + iw - 3.0 * bw - 2.0 * gap;
            let tx = ix + sq + 10.0;
            let tw = bx - tx - 8.0;
            if has {
                a.g.text(&title, tx, sy - 1.0, tw, 19.0, BODY, 600, ink, Al::L);
                a.g.text(&np.artist, tx, sy + 18.0, tw, 16.0, META, 400, ink2, Al::L);
            } else {
                a.g.text(&title, tx, sy, tw, sq, BODY, 600, ink2, Al::L);
            }
            buttons(a, bx, sy + (sq - bh) / 2.0, bw, bh, gap, 12.0, &np, has);
        }
        Size::L => {
            let (ix, iw, y) = (r.x + 12.0, r.w - 24.0, r.y);
            header(a, ix, iw, y, &np, has);
            let (sq, sy) = (64.0, y + 34.0);
            square(a, ix, sy, sq, &np, has);
            let (tx, tw) = (ix + sq + 12.0, iw - sq - 12.0);
            a.g.text(&title, tx, sy + 2.0, tw, 21.0, VALUE, 600, if has { ink } else { ink2 }, Al::L);
            let sub = if has { np.artist.clone() } else { t("Play something in any app").to_string() };
            a.g.text(&sub, tx, sy + 23.0, tw, 18.0, BODY, 400, if has { ink2 } else { dim }, Al::L);
            if has {
                let state = if np.playing { t("Playing") } else { t("Paused") };
                a.g.text(state, tx, sy + 43.0, tw, 16.0, META, 400, dim, Al::L);
            }
            let (bw, bh, gap) = (56.0, 30.0, 8.0);
            let total = 3.0 * bw + 2.0 * gap;
            buttons(a, ix + (iw - total) / 2.0, y + 108.0, bw, bh, gap, 14.0, &np, has);
        }
    }
}

/// "Now playing" with the app's name on the trailing side. The name gets whatever the heading leaves (a translated
/// heading can be long), so the two never overlap.
fn header(a: &mut App, ix: f32, iw: f32, y: f32, np: &Now, has: bool) {
    let (ink, ink2) = (a.th.ink, a.th.ink2);
    let head = t("Now playing");
    let hw = a.g.width(head, BODY, 600).min(iw);
    a.g.text(head, ix, y + 8.0, hw + 1.0, 18.0, BODY, 600, ink, Al::L);
    let aw = iw - hw - 10.0;
    if has && !np.app.is_empty() && aw > 24.0 { a.g.text(&np.app, ix + iw - aw, y + 8.0, aw, 18.0, META, 400, ink2, Al::R); }
}

/// The rounded square that stands in for album art: the accent colour with a note, or the app's first letter.
fn square(a: &mut App, x: f32, y: f32, s: f32, np: &Now, has: bool) {
    let th = a.th;
    let rad = if th.flat { 3.0 } else { (s * 0.18).round() };
    if !has {
        a.g.fill(x, y, s, s, rad, th.field);
        a.g.icon('\u{E8D6}', x, y, s, s, s * 0.42, th.dim);
        return;
    }
    if th.hc { a.g.fill(x, y, s, s, rad, th.accent); } else { a.g.grad(x, y, s, s, rad, th.accent, mix(th.accent, th.violet, 0.55), false); }
    match initial(&np.app) {
        Some(c) => { let k = c.to_string(); a.g.text(&k, x, y, s, s, s * 0.5, 600, th.on_accent, Al::C); }
        None => a.g.icon('\u{E8D6}', x, y, s, s, s * 0.42, th.on_accent),
    }
}

/// The letter for the square: the app name's first letter, if it has one.
fn initial(app: &str) -> Option<char> { app.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().next().unwrap_or(c)) }

/// Previous, play/pause and next as outline buttons. They are not mirrored right to left: transport controls keep
/// the direction of the media they move through, as players in those languages draw them.
#[allow(clippy::too_many_arguments)]
fn buttons(a: &mut App, x: f32, y: f32, bw: f32, bh: f32, gap: f32, size: f32, np: &Now, has: bool) {
    let th = a.th;
    let k = a.g.ltr(x, 3.0 * bw + 2.0 * gap);
    let glyphs = [(Glyph::Prev, has && np.prev, 1), (if np.playing { Glyph::Pause } else { Glyph::Play }, has && np.toggle, 2), (Glyph::Next, has && np.next, 3)];
    for (i, (g, live, code)) in glyphs.into_iter().enumerate() {
        let bx = x + i as f32 * (bw + gap);
        let hot = live && a.wz(KIND, code, bx, y, bw, bh);
        if hot { a.g.fill(bx, y, bw, bh, 6.0, th.hover); }
        let edge = if th.hc { if live { th.ink } else { th.track } } else { alpha(th.ink2, if live { 0.45 } else { 0.18 }) };
        a.g.stroke(bx + 0.5, y + 0.5, bw - 1.0, bh - 1.0, 6.0, edge, 1.0);
        glyph(a, g, bx + bw / 2.0, y + bh / 2.0, size, if live { th.ink } else { alpha(th.dim, 0.55) });
    }
    a.g.unltr(k);
}

#[derive(Clone, Copy)]
enum Glyph { Prev, Play, Pause, Next }
/// The transport glyphs, drawn as shapes on a 12-unit grid centred on (cx, cy) and `s` units across, so they match
/// the design exactly in every font.
fn glyph(a: &mut App, g: Glyph, cx: f32, cy: f32, s: f32, c: Argb) {
    let k = s / 12.0;
    let p = |x: f32, y: f32| v(cx + (x - 6.0) * k, cy + (y - 6.0) * k);
    match g {
        Glyph::Prev => { a.g.poly(&[p(6.0, 6.0), p(11.0, 2.0), p(11.0, 10.0)], c); a.g.poly(&[p(1.0, 6.0), p(6.0, 2.0), p(6.0, 10.0)], c); }
        Glyph::Next => { a.g.poly(&[p(6.0, 6.0), p(1.0, 2.0), p(1.0, 10.0)], c); a.g.poly(&[p(11.0, 6.0), p(6.0, 2.0), p(6.0, 10.0)], c); }
        Glyph::Play => a.g.poly(&[p(3.0, 1.5), p(10.5, 6.0), p(3.0, 10.5)], c),
        Glyph::Pause => { for x in [2.0, 7.0] { a.g.fill(cx + (x - 6.0) * k, cy - 4.5 * k, 3.0 * k, 9.0 * k, k, c); } }
    }
}

fn click(a: &mut App, code: u32) {
    let cmd = match code { 1 => Cmd::Prev, 2 => Cmd::Toggle, 3 => Cmd::Next, _ => return };
    if a.demo { return; }
    let st = &mut a.ws.media;
    // The glyph changes at once; the worker's next report confirms or corrects it.
    if cmd == Cmd::Toggle { if let Some(np) = st.now.as_mut() { np.playing = !np.playing; } }
    if let Some(w) = &st.worker { let _ = w.tx.send(cmd); }
}

fn tick(a: &mut App) { keep(a); }

fn data(a: &mut App, _tag: u32, r: Result<Vec<u8>, String>) {
    if let Ok(b) = r { a.ws.media.now = decode(&b); }
}

/// Milliseconds since the first call, shared by the main thread and the worker.
fn now_ms() -> u64 {
    static T0: OnceLock<Instant> = OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Starts the worker if it is not running, and tells it the widget is still on the dock.
fn keep(a: &mut App) {
    if a.demo { return; }
    if a.ws.media.worker.as_ref().is_some_and(|w| w.done.load(Ordering::Relaxed)) { a.ws.media.worker = None; }
    if a.ws.media.worker.is_none() {
        let p = a.poster();
        let (tx, rx) = channel();
        let (seen, done) = (Arc::new(AtomicU64::new(now_ms())), Arc::new(AtomicBool::new(false)));
        let (s2, d2) = (seen.clone(), done.clone());
        let ok = std::thread::Builder::new().name("media".into()).spawn(move || {
            run(p, rx, &s2);
            d2.store(true, Ordering::Relaxed);
        });
        if ok.is_err() { return; }
        a.ws.media.worker = Some(Worker { tx, seen, done });
    }
    if let Some(w) = &a.ws.media.worker { w.seen.store(now_ms(), Ordering::Relaxed); }
}

#[cfg(target_os = "macos")]
#[path = "../../mac/src/media.rs"]
mod os;
#[cfg(target_os = "macos")]
use os::run;

/// Waits for a WinRT asynchronous call without hanging forever on an app that never answers.
/// (The operation types live in a crate the program does not name, so this is a macro rather than a function.)
#[cfg(windows)]
macro_rules! wait {
    ($op:expr) => {{
        match $op {
            Ok(op) => {
                let t = Instant::now();
                // AsyncStatus 0 is "started"; anything else means finished, failed or cancelled.
                while op.Status().map_or(false, |s| s.0 == 0) && t.elapsed() < Duration::from_secs(3) { std::thread::sleep(Duration::from_millis(15)); }
                if op.Status().map_or(true, |s| s.0 == 0) { let _ = op.Cancel(); Err(windows::core::Error::from(windows::Win32::Foundation::E_ABORT)) } else { op.GetResults() }
            }
            Err(e) => Err(e),
        }
    }};
}

#[cfg(windows)]
fn run(p: Poster, rx: Receiver<Cmd>, seen: &AtomicU64) {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    poll(p, rx, seen);
    if com { unsafe { CoUninitialize() } }
}

#[cfg(windows)]
fn poll(p: Poster, rx: Receiver<Cmd>, seen: &AtomicU64) {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
    let (mut mgr, mut retry, mut last): (Option<Manager>, u32, Option<Vec<u8>>) = (None, 0, None);
    let mut cmd = None;
    loop {
        if now_ms().saturating_sub(seen.load(Ordering::Relaxed)) > STALE_MS { return; }
        // Asking Windows for the session manager can fail (the service is off); try again every ten seconds.
        if mgr.is_none() {
            if retry == 0 { mgr = wait!(Manager::RequestAsync()).ok(); retry = 10; }
            retry -= 1;
        }
        let session = mgr.as_ref().and_then(|m| m.GetCurrentSession().ok());
        if let (Some(c), Some(s)) = (cmd.take(), &session) {
            let _ = match c { Cmd::Prev => wait!(s.TrySkipPreviousAsync()), Cmd::Toggle => wait!(s.TryTogglePlayPauseAsync()), Cmd::Next => wait!(s.TrySkipNextAsync()) };
            // Give the app a moment to change track before reading what it now plays, and report even if nothing
            // changed, so a play/pause glyph the widget flipped ahead of time is put right.
            std::thread::sleep(Duration::from_millis(250));
            last = None;
        }
        let now = session.as_ref().and_then(read);
        let bytes = encode(now.as_ref());
        if last.as_ref() != Some(&bytes) { p.send(KIND, 0, Ok(bytes.clone())); last = Some(bytes); }
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(c) => cmd = Some(c),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// What a session is playing; None when the session is closed.
#[cfg(windows)]
fn read(s: &windows::Media::Control::GlobalSystemMediaTransportControlsSession) -> Option<Now> {
    let props = wait!(s.TryGetMediaPropertiesAsync()).ok();
    let info = s.GetPlaybackInfo().ok();
    let status = info.as_ref().and_then(|i| i.PlaybackStatus().ok()).map_or(-1, |s| s.0);
    if status == 0 { return None; } // closed
    let ctl = info.as_ref().and_then(|i| i.Controls().ok());
    let on = |f: fn(&windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackControls) -> windows::core::Result<bool>| ctl.as_ref().and_then(|c| f(c).ok()).unwrap_or(false);
    Some(Now {
        title: props.as_ref().and_then(|p| p.Title().ok()).map(|h| h.to_string_lossy()).unwrap_or_default(),
        artist: props.as_ref().and_then(|p| p.Artist().ok()).map(|h| h.to_string_lossy()).unwrap_or_default(),
        app: s.SourceAppUserModelId().map(|h| h.to_string_lossy()).unwrap_or_default(),
        playing: status == 4,
        prev: on(|c| c.IsPreviousEnabled()),
        toggle: on(|c| c.IsPlayPauseToggleEnabled()) || on(|c| c.IsPlayEnabled()) || on(|c| c.IsPauseEnabled()),
        next: on(|c| c.IsNextEnabled()),
    })
}

/// The most characters kept of a title, artist or app id.
const MAX_FIELD: usize = 300;

/// One line per field: the state and which buttons work ("playing 111"), then title, artist and the app's id.
/// Nothing playing is the single line "none".
fn encode(now: Option<&Now>) -> Vec<u8> {
    let Some(n) = now else { return b"none".to_vec() };
    // An app can report any text at all; a few hundred characters is more than a line can show.
    let one = |s: &str| s.replace(['\r', '\n'], " ").trim().chars().take(MAX_FIELD).collect::<String>();
    let b = |x: bool| if x { '1' } else { '0' };
    format!("{} {}{}{}\n{}\n{}\n{}", if n.playing { "playing" } else { "paused" }, b(n.prev), b(n.toggle), b(n.next), one(&n.title), one(&n.artist), one(&n.app)).into_bytes()
}

/// The reverse of `encode`, with the app's id turned into a readable name. Anything malformed reads as nothing playing.
fn decode(b: &[u8]) -> Option<Now> {
    let s = String::from_utf8_lossy(b);
    let mut lines = s.split('\n');
    let mut head = lines.next()?.split(' ');
    let playing = match head.next()? { "playing" => true, "paused" => false, _ => return None };
    let f: Vec<bool> = head.next().unwrap_or("").chars().map(|c| c == '1').collect();
    let flag = |i: usize| f.get(i).copied().unwrap_or(false);
    let (title, artist, app) = (lines.next().unwrap_or("").to_string(), lines.next().unwrap_or("").to_string(), lines.next().unwrap_or(""));
    Some(Now { title, artist, app: app_name(app), playing, prev: flag(0), toggle: flag(1), next: flag(2) })
}

/// Turns a session's SourceAppUserModelId into a name to show: "Spotify.exe" and
/// "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify" both become "Spotify". Empty when nothing readable is left.
pub fn app_name(id: &str) -> String {
    let id = id.trim();
    let id = id.rsplit(['\\', '/']).next().unwrap_or(id);
    let id = if id.len() > 4 && id.get(id.len() - 4..).is_some_and(|e| e.eq_ignore_ascii_case(".exe")) { id.get(..id.len() - 4).unwrap_or(id) } else { id };
    // The last dotted part that is not empty: "Chrome._crx_abc" keeps "Chrome", not "".
    let last = |s: &str| s.rsplit('.').find(|p| !p.is_empty()).unwrap_or("").to_string();
    let name = match id.split_once('!') {
        // A Store app: package family, then the app's own id. The app id is the better name unless it is generic.
        Some((pkg, app)) => {
            let pkg = pkg.split('_').next().unwrap_or(pkg);
            let app = last(app);
            if app.is_empty() || app.eq_ignore_ascii_case("app") { last(pkg) } else { app }
        }
        None => last(id.split('_').next().unwrap_or(id)),
    };
    let known = match name.to_ascii_lowercase().as_str() {
        "msedge" | "microsoftedge" => "Edge",
        "chrome" => "Chrome",
        "firefox" | "308046b0af4a39cb" | "6f193ccc56814779" => "Firefox",
        "zunemusic" | "wmplayer" | "mediaplayer" => t("Media Player"),
        "zunevideo" => t("Films & TV"),
        "vlc" => "VLC",
        "itunes" => "iTunes",
        "applemusicwin" | "applemusic" => "Apple Music",
        "appletvwin" => "Apple TV",
        "tidal" => "TIDAL",
        "musicbee" => "MusicBee",
        "aimp" => "AIMP",
        "foobar2000" => "foobar2000",
        _ => "",
    };
    if !known.is_empty() { return known.to_string(); }
    // A long run of hex digits is a hash, not a name.
    if name.len() >= 12 && name.chars().all(|c| c.is_ascii_hexdigit()) { return String::new(); }
    let mut c = name.chars();
    let name = match c.next() { Some(f) => f.to_uppercase().chain(c).collect::<String>(), None => String::new() };
    name.chars().take(40).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes() {
        let n = Now { title: "Morning Focus".into(), artist: "Ambient Collective".into(), app: "Spotify.exe".into(), playing: true, prev: true, toggle: true, next: false };
        let back = decode(&encode(Some(&n))).unwrap();
        assert_eq!(back, Now { app: "Spotify".into(), ..n.clone() });
        let paused = Now { playing: false, prev: false, ..n };
        let back = decode(&encode(Some(&paused))).unwrap();
        assert!(!back.playing && !back.prev && back.toggle && !back.next);
    }

    #[test]
    fn nothing_playing_round_trips() {
        assert_eq!(encode(None), b"none");
        assert_eq!(decode(&encode(None)), None);
    }

    #[test]
    fn line_breaks_in_fields_do_not_shift_lines() {
        let n = Now { title: "One\nTwo\r\n".into(), artist: "A\nB".into(), app: "vlc.exe".into(), playing: false, prev: true, toggle: true, next: true };
        let back = decode(&encode(Some(&n))).unwrap();
        assert_eq!(back.title, "One Two");
        assert_eq!(back.artist, "A B");
        assert_eq!(back.app, "VLC");
    }

    #[test]
    fn bad_input_reads_as_nothing() {
        assert_eq!(decode(b""), None);
        assert_eq!(decode(b"garbage\nx"), None);
        assert_eq!(decode(&[0xFF, 0xFE, 0x00]), None);
        // A short but valid head: missing fields are empty, missing flags are off.
        let n = decode(b"playing").unwrap();
        assert!(n.playing && !n.prev && !n.toggle && !n.next && n.title.is_empty() && n.app.is_empty());
        let n = decode("paused 1\nT\u{e9}a".as_bytes()).unwrap();
        assert!(n.prev && !n.toggle && n.title == "T\u{e9}a" && n.artist.is_empty());
    }

    #[test]
    fn app_names_are_cleaned() {
        assert_eq!(app_name("Spotify.exe"), "Spotify");
        assert_eq!(app_name("SPOTIFY.EXE"), "SPOTIFY");
        assert_eq!(app_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
        assert_eq!(app_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "Media Player");
        assert_eq!(app_name("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"), "Apple Music");
        assert_eq!(app_name("MSEdge"), "Edge");
        assert_eq!(app_name("Chrome"), "Chrome");
        assert_eq!(app_name("308046B0AF4A39CB"), "Firefox");
        assert_eq!(app_name("0123456789ABCDEF"), "");
        assert_eq!(app_name(r"C:\Program Files\VideoLAN\VLC\vlc.exe"), "VLC");
        assert_eq!(app_name("com.squirrel.Discord.Discord"), "Discord");
        assert_eq!(app_name("deezer"), "Deezer");
        assert_eq!(app_name(""), "");
        assert_eq!(app_name("   "), "");
        assert_eq!(app_name(".exe"), "Exe");
        assert_eq!(app_name("!"), "");
        assert_eq!(app_name("Pkg.Name_abc!"), "Name");
        assert_eq!(app_name("\u{0645}\u{0648}\u{0633}\u{06cc}\u{0642}\u{06cc}.exe"), "\u{0645}\u{0648}\u{0633}\u{06cc}\u{0642}\u{06cc}");
        assert!(app_name(&"x".repeat(200)).chars().count() <= 40);
        assert_eq!(app_name("Chrome._crx_abcdefghijklmnop"), "Chrome");
        assert_eq!(app_name("Spotify."), "Spotify");
    }

    #[test]
    fn huge_fields_are_capped() {
        let n = Now { title: "a".repeat(100_000), artist: "\u{0645}".repeat(5000), app: "x.exe".into(), playing: true, prev: true, toggle: true, next: true };
        let back = decode(&encode(Some(&n))).unwrap();
        assert_eq!(back.title.chars().count(), MAX_FIELD);
        assert_eq!(back.artist.chars().count(), MAX_FIELD);
        assert_eq!(back.app, "X");
    }

    #[test]
    fn square_letter() {
        assert_eq!(initial("Spotify"), Some('S'));
        assert_eq!(initial("vlc"), Some('V'));
        assert_eq!(initial("  (x)"), Some('X'));
        assert_eq!(initial(""), None);
    }

    /// Talks to Windows' real media sessions, so it is not run by default: `cargo test -- --ignored media`.
    /// It reports only whether the calls worked, never what is playing.
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn media_session_api_answers() {
        use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let t0 = Instant::now();
        let m = wait!(Manager::RequestAsync());
        assert!(m.is_ok(), "no session manager: {:?}", m.err());
        let s = m.ok().and_then(|m| m.GetCurrentSession().ok());
        let now = s.as_ref().and_then(read);
        println!("manager in {:?}; session: {}; readable: {}", t0.elapsed(), s.is_some(), now.is_some());
        assert!(decode(&encode(now.as_ref())).map(|n| n.playing) == now.map(|n| n.playing));
    }

    #[test]
    fn sample_is_complete() {
        let s = sample();
        assert!(s.playing && s.prev && s.toggle && s.next);
        assert_eq!((s.title.as_str(), s.artist.as_str(), s.app.as_str()), ("Morning Focus", "Ambient Collective", "Spotify"));
    }
}
