//! Keeps other programs' windows out from under the pinned dock: the rules. macOS has no way for a program to keep an
//! edge of the screen for itself, so the dock moves and narrows the windows that reach under it. This file only decides
//! what should happen; `mover` watches the windows and carries it out.
use crate::kit::Area;
use std::collections::HashMap;

/// The screen the dock is pinned on: all of it, the part between the menu bar and the Dock, and the dock's own strip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room { pub all: Area, pub work: Area, pub strip: Area, pub right: bool }
impl Room {
    /// What is left for the windows.
    pub fn free(&self) -> Area { if self.right { Area { right: self.strip.left, ..self.work } } else { Area { left: self.strip.right, ..self.work } } }
    /// How far a window reaches under the dock.
    fn over(&self, f: Area) -> f64 {
        if !self.owns(f) { return 0.0; }
        if self.right { f.right - self.strip.left } else { self.strip.right - f.left }
    }
    /// The window covers the whole screen, menu bar included, as a film or a game does. Where the menu bar and the Dock
    /// hide by themselves an ordinary large window does so too, so there this can't tell.
    pub fn whole(&self, f: Area) -> bool {
        let (a, w) = (self.all, self.work);
        f.left <= a.left + 1.0 && f.right >= a.right - 1.0 && f.top <= a.top + 1.0 && f.bottom >= a.bottom - 1.0 && (w.top > a.top + 1.0 || w.bottom < a.bottom - 1.0)
    }
    /// The window is mostly on this screen, and is not covering all of it.
    fn owns(&self, f: Area) -> bool {
        let a = self.all;
        !self.whole(f) && a.has((f.left + f.right) / 2.0, (f.top + f.bottom) / 2.0)
    }
}
fn near(a: f64, b: f64, by: f64) -> bool { (a - b).abs() <= by }
fn close(a: Area, b: Area, by: f64) -> bool { near(a.left, b.left, by) && near(a.top, b.top, by) && near(a.right, b.right, by) && near(a.bottom, b.bottom, by) }
pub fn same(a: Area, b: Area) -> bool { close(a, b, 1.5) }
/// macOS leaves a small margin around windows it tiles.
const MARGIN: f64 = 12.0;
/// Which half or halves of `v` the window fills, as fractions of its width; None when it isn't placed like that.
fn tile(f: Area, v: Area) -> Option<(f64, f64)> {
    let my = (v.top + v.bottom) / 2.0;
    let e = |a, b| near(a, b, MARGIN);
    if !((e(f.top, v.top) && (e(f.bottom, v.bottom) || e(f.bottom, my))) || (e(f.top, my) && e(f.bottom, v.bottom))) { return None; }
    let part = |x: f64| [0.0, 0.5, 1.0].into_iter().find(|p| e(x, v.left + v.w() * p));
    match (part(f.left), part(f.right)) { (Some(a), Some(b)) if a < b => Some((a, b)), _ => None }
}
/// A window narrower than this is moved aside rather than narrowed further.
const NARROW: f64 = 420.0;
/// Where a window belongs, given where it is now. It comes back unchanged when it is not in the way.
pub fn fit(f: Area, r: &Room) -> Area {
    let free = r.free();
    if free.w() < 200.0 || !r.owns(f) || tile(f, free).is_some() { return f; }
    // Filling the screen or a half of it: the same share of what is left.
    if let Some((a, b)) = tile(f, r.work) {
        let at = |p: f64| r.work.left + r.work.w() * p;
        let to = |p: f64| free.left + free.w() * p;
        return Area { left: (to(a) + f.left - at(a)).round(), right: (to(b) + f.right - at(b)).round(), ..f };
    }
    let over = r.over(f);
    if over <= 1.0 { return f; }
    let w = f.w();
    // Up against the screen's edge: the inner side stays where it is, if that leaves a usable window.
    let flush = if r.right { f.right >= r.work.right - MARGIN } else { f.left <= r.work.left + MARGIN };
    if flush && w - over >= NARROW.max(w * 0.5) && (if r.right { f.left >= free.left } else { f.right <= free.right }) {
        return if r.right { Area { right: free.right, ..f } } else { Area { left: free.left, ..f } };
    }
    if w > free.w() { return Area { left: free.left, right: free.right, ..f }; }
    aside(f, r)
}
/// The window at its own width, moved until it touches the dock's edge. One wider than the free part starts at its left,
/// so that its title bar's buttons can be reached.
fn aside(f: Area, r: &Room) -> Area {
    let (free, w) = (r.free(), f.w());
    let left = if r.right { (free.right - w).max(free.left) } else { free.left };
    Area { left, right: left + w, ..f }
}

#[derive(Clone, Copy, Debug)]
pub struct Win { pub id: u32, pub pid: i32, pub at: Area }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move { pub id: u32, pub pid: i32, pub from: Area, pub to: Area }

/// A window the dock has moved: where it was, where it ended up (None until it settles), and the room it was moved
/// for (None when it was put back). `from` and `to` are what the latest move was asked to do.
#[derive(Clone, Copy, Debug)]
struct Kept { was: Area, got: Option<Area>, at: f64, aside: bool, room: Option<Room>, from: Area, to: Area }
impl Kept {
    /// The window's place can be the answer to the move: somewhere from where it was to where it was sent, as when it
    /// has a least width. If not, the user or the program has moved it since.
    fn answers(&self, at: Area) -> bool {
        let within = |v: f64, a: f64, b: f64| v >= a.min(b) - SLACK && v <= a.max(b) + SLACK;
        within(at.left, self.from.left, self.to.left) && within(at.w(), self.from.w(), self.to.w())
    }
}
#[derive(Clone, Debug)]
struct Seen {
    last: Area, kept: Option<Kept>, before: Option<Area>, moves: Vec<f64>, rest: f64,
    /// What `kept` was before the latest move, for when that move could not be made, and how often in a row it couldn't.
    undo: Option<Kept>, refusals: u8,
    /// It has moved since the latest move was asked for.
    stirred: bool,
}
/// Everything known about the windows. `step` is called a few times a second.
#[derive(Default)]
pub struct Keeper { map: HashMap<u32, Seen> }
/// How long a window is given to get where it was told to go; some programs animate.
const SETTLE: f64 = 0.45;
/// How far a window may end up from where it was sent; some have sizes that go in steps, such as Terminal's.
const SLACK: f64 = 24.0;
/// How often a window that does nothing is asked again, waiting twice as long each time: half a minute in all. A program
/// that has just started may not listen yet.
const TRIES: u8 = 6;
impl Keeper {
    /// True when windows are still waiting to be put back, on screen or not.
    pub fn owes(&self) -> bool { self.map.values().any(|s| s.kept.is_some()) }
    /// True when one of these is.
    pub fn owes_any(&self, wins: &[Win]) -> bool { wins.iter().any(|w| self.map.get(&w.id).is_some_and(|s| s.kept.is_some())) }
    /// Drops what is known of windows that no longer exist. Those minimised or on another Space do.
    pub fn forget_all_but(&mut self, ids: &std::collections::HashSet<u32>) { self.map.retain(|i, _| ids.contains(i)); }
    /// Looks at the windows on screen, at a time in seconds, and says which to move. Without a room, windows go back.
    pub fn step(&mut self, now: f64, room: Option<&Room>, wins: &[Win]) -> Vec<Move> {
        let mut out = vec![];
        for w in wins {
            let s = self.map.entry(w.id).or_insert(Seen { last: Area { left: f64::NAN, ..w.at }, kept: None, before: None, moves: vec![], rest: 0.0, undo: None, refusals: 0, stirred: false });
            // Only a window that has stopped moving is touched.
            let still = same(s.last, w.at);
            s.last = w.at;
            if !still { s.refusals = 0; s.stirred = true; continue; }
            let mut tell = |s: &mut Seen, was: Area, to: Area, aside: bool| {
                // A program that keeps putting its window back is left alone for a while.
                s.moves.retain(|t| now - t < 6.0);
                // One that is to be put back is not forgotten, only tried again later.
                if s.moves.len() >= 5 { s.moves.clear(); if room.is_some() { s.rest = now + 30.0; s.kept = None; } else { s.rest = now + 3.0; } return; }
                s.moves.push(now);
                s.stirred = false;
                s.undo = s.kept;
                s.kept = Some(Kept { was, got: None, at: now, aside, room: room.copied(), from: w.at, to });
                out.push(Move { id: w.id, pid: w.pid, from: w.at, to });
            };
            if now < s.rest { continue; }
            let mut from = w.at;
            // Moved by someone else just after the dock moved it: seen as if for the first time.
            if s.kept.is_some_and(|k| k.got.is_none() && now - k.at >= SETTLE && !k.answers(w.at)) { s.kept = None; }
            if let Some(k) = s.kept {
                let got = if let Some(g) = k.got { g } else {
                    if now - k.at < SETTLE { continue; }
                    // The dock has changed meanwhile: on with that, from where the window is.
                    if k.room != room.copied() { w.at } else if let Some(r) = room {
                        if r.over(w.at) > 1.0 {
                            // Nothing happened: once more. After that, or when it would not become that narrow, it is
                            // moved aside as it is.
                            let deaf = same(w.at, k.from) && !same(k.to, k.from);
                            let to = aside(w.at, r);
                            if !k.aside && !(deaf && s.refusals == 0) && !same(to, w.at) { tell(s, k.was, to, true); continue; }
                            if deaf && s.refusals < TRIES {
                                if now - k.at >= SETTLE * f64::from(1u32 << s.refusals) {
                                    s.refusals += 1;
                                    // Not counted as putting itself back, unless it did move.
                                    if !s.stirred { s.moves.pop(); }
                                    tell(s, k.was, k.to, k.aside);
                                }
                                continue;
                            }
                            // Aside, and yet not where it should be: nudged meanwhile, by too little to tell from an answer.
                            if !deaf && !same(to, w.at) && s.refusals < TRIES { s.refusals += 1; tell(s, k.was, to, true); continue; }
                        }
                        // Sent back to how it was before a zoom: where it ended up is its own place now.
                        s.kept = Some(Kept { got: Some(w.at), was: if same(k.was, k.to) { w.at } else { k.was }, ..k });
                        continue;
                    } else {
                        // Put back, give or take what the program allows: done with it. If nothing happened at all, the
                        // program may be too busy, and it is tried again for a minute.
                        let ignored = s.undo.filter(|u| s.refusals < 20 && !close(k.was, w.at, SLACK) && u.got.is_some_and(|g| same(g, w.at)));
                        if ignored.is_some() { s.refusals += 1; s.rest = now + 3.0; s.moves.clear(); }
                        s.kept = ignored;
                        continue;
                    }
                };
                if same(got, w.at) {
                    // Where the dock put it. The dock may have changed since, or gone.
                    let Some(r) = room else { if same(k.was, w.at) { s.kept = None; } else { tell(s, k.was, k.was, true); } continue };
                    if k.room != Some(*r) {
                        let to = fit(k.was, r);
                        if same(to, w.at) { s.kept = Some(Kept { room: Some(*r), ..k }); } else { tell(s, k.was, to, false); }
                    } else if tile(w.at, r.free()) != Some((0.0, 1.0)) { s.before = Some(w.at); }
                    continue;
                }
                s.kept = None;
                // Back to exactly the size it was narrowed from: the user has asked to zoom a window that already fills
                // the free part, which on a Mac means "back to how it was before".
                if let (Some(b), Some(r)) = (s.before.filter(|b| !same(*b, k.was)), room) {
                    if same(w.at, k.was) && now - k.at > 1.5 && tile(k.was, r.work) == Some((0.0, 1.0)) { from = b; }
                }
            }
            let Some(r) = room else { continue };
            let to = fit(from, r);
            if same(to, w.at) { s.before = Some(w.at); continue; }
            if same(from, w.at) { tell(s, w.at, to, false) } else { tell(s, to, to, false); s.before = Some(to); }
        }
        out
    }
    /// The program did not answer: as if it had not been asked.
    pub fn later(&mut self, id: u32) { if let Some(s) = self.map.get_mut(&id) { s.kept = s.undo.take(); s.moves.pop(); } }
    /// The window could not be moved. A new one may not be ready yet, so it is tried a few times; after that it counts
    /// as one that cannot be, until it changes.
    pub fn refused(&mut self, id: u32, now: f64) {
        let Some(s) = self.map.get_mut(&id) else { return };
        s.refusals = s.refusals.saturating_add(1);
        if s.refusals <= TRIES { s.kept = s.undo.take(); s.moves.pop(); s.rest = now + 0.35 * f64::from(1u32 << s.refusals); }
        else if let Some(k) = s.kept.as_mut() { k.got = Some(s.last); k.aside = true; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn a(left: f64, top: f64, right: f64, bottom: f64) -> Area { Area { left, top, right, bottom } }
    const W: Area = Area { left: 0.0, top: 25.0, right: 1920.0, bottom: 995.0 };
    fn room(w: f64, right: bool) -> Room { Room { all: a(0.0, 0.0, 1920.0, 1080.0), work: W, strip: if right { Area { left: 1920.0 - w, ..W } } else { Area { right: w, ..W } }, right } }

    #[test]
    fn full_windows_fill_what_is_left() {
        let r = room(320.0, true);
        assert_eq!(fit(W, &r), Area { right: 1600.0, ..W });
        assert_eq!(fit(W, &room(320.0, false)), Area { left: 320.0, ..W });
        // With macOS' own margin around it.
        assert_eq!(fit(a(8.0, 33.0, 1912.0, 987.0), &r), a(8.0, 33.0, 1592.0, 987.0));
        // Almost full, and wider than what is left.
        assert_eq!(fit(a(60.0, 40.0, 1900.0, 900.0), &r), a(60.0, 40.0, 1900.0, 900.0).with(0.0, 1600.0));
    }
    #[test]
    fn halves_and_quarters_share_what_is_left() {
        let r = room(320.0, true);
        assert_eq!(fit(Area { right: 960.0, ..W }, &r), Area { right: 800.0, ..W });
        assert_eq!(fit(Area { left: 960.0, ..W }, &r), Area { left: 800.0, right: 1600.0, ..W });
        assert_eq!(fit(a(960.0, 25.0, 1920.0, 510.0), &r), a(800.0, 25.0, 1600.0, 510.0));
        // Once there they stay, also for a dock that starts anew and knows nothing of them.
        for w in [165.0, 320.0, 475.0, 630.0, 945.0] { for side in [true, false] { let r = room(w, side); for f in [W, Area { right: 960.0, ..W }, Area { left: 960.0, ..W }] { let g = fit(f, &r); assert_eq!(fit(g, &r), g, "{w} {side} {f:?}"); assert!(r.over(g) <= 0.0); } } }
    }
    #[test]
    fn other_windows_move_only_when_in_the_way() {
        let r = room(320.0, true);
        for f in [a(100.0, 100.0, 1600.0, 900.0), a(0.0, 25.0, 700.0, 500.0), a(1920.0, 0.0, 2900.0, 900.0), a(1850.0, 100.0, 2700.0, 700.0)] { assert_eq!(fit(f, &r), f); }
        assert_eq!(fit(a(1300.0, 100.0, 1800.0, 600.0), &r), a(1100.0, 100.0, 1600.0, 600.0));
        // Against the edge: narrowed when enough stays, moved when not.
        assert_eq!(fit(a(700.0, 100.0, 1920.0, 600.0), &r), a(700.0, 100.0, 1600.0, 600.0));
        assert_eq!(fit(a(1280.0, 100.0, 1920.0, 600.0), &r), a(960.0, 100.0, 1600.0, 600.0));
        assert_eq!(fit(a(-100.0, 100.0, 500.0, 600.0), &room(320.0, false)), a(320.0, 100.0, 920.0, 600.0));
        // A film over the whole screen, menu bar included, is left alone.
        assert_eq!(fit(a(0.0, 0.0, 1920.0, 1080.0), &r), a(0.0, 0.0, 1920.0, 1080.0));
        // Where the menu bar and the Dock hide by themselves, that is just a large window.
        let all = a(0.0, 0.0, 1920.0, 1080.0);
        assert_eq!(fit(all, &Room { all, work: all, strip: Area { left: 1600.0, ..all }, right: true }), Area { right: 1600.0, ..all });
    }
    impl Area { fn with(self, left: f64, right: f64) -> Area { Area { left, right, ..self } } }

    /// A pretend program: its window goes where it is told, but not narrower than `min`.
    struct Fake { at: Area, min: f64, fixed: bool }
    fn play(k: &mut Keeper, t: &mut f64, r: Option<&Room>, f: &mut Fake, secs: f64) -> usize {
        let (end, mut n) = (*t + secs, 0);
        while *t < end {
            for m in k.step(*t, r, &[Win { id: 7, pid: 1, at: f.at }]) {
                n += 1;
                let w = if f.fixed { f.at.w() } else { m.to.w().max(f.min) };
                f.at = Area { right: m.to.left + w, ..m.to };
            }
            *t += 0.15;
        }
        n
    }
    #[test]
    fn a_window_makes_room_and_goes_back() {
        let (mut k, mut t, r) = (Keeper::default(), 0.0, room(320.0, true));
        let mut f = Fake { at: W, min: 300.0, fixed: false };
        assert_eq!(play(&mut k, &mut t, Some(&r), &mut f, 10.0), 1);
        assert_eq!(f.at.right, 1600.0);
        // A wider dock, then a narrower one: always worked out from the first size.
        play(&mut k, &mut t, Some(&room(630.0, true)), &mut f, 3.0); assert_eq!(f.at.right, 1290.0);
        play(&mut k, &mut t, Some(&room(165.0, true)), &mut f, 3.0); assert_eq!(f.at.right, 1755.0);
        play(&mut k, &mut t, Some(&room(165.0, false)), &mut f, 3.0); assert_eq!((f.at.left, f.at.right), (165.0, 1920.0));
        play(&mut k, &mut t, None, &mut f, 3.0); assert_eq!(f.at, W); assert!(!k.owes());
        assert_eq!(play(&mut k, &mut t, None, &mut f, 3.0), 0);
        // The dock goes while the window is still on its way.
        play(&mut k, &mut t, Some(&r), &mut f, 0.4); play(&mut k, &mut t, None, &mut f, 3.0); assert_eq!(f.at, W);
        // One the user has moved since is not put back.
        play(&mut k, &mut t, Some(&r), &mut f, 3.0); f.at = a(50.0, 50.0, 900.0, 700.0);
        play(&mut k, &mut t, Some(&r), &mut f, 1.0); play(&mut k, &mut t, None, &mut f, 3.0); assert_eq!(f.at, a(50.0, 50.0, 900.0, 700.0));
    }
    #[test]
    fn windows_that_will_not_shrink_are_moved_once() {
        let (mut k, mut t, r) = (Keeper::default(), 0.0, room(630.0, true));
        let mut f = Fake { at: Area { left: 960.0, ..W }, min: 800.0, fixed: false };
        assert_eq!(play(&mut k, &mut t, Some(&r), &mut f, 60.0), 2);
        assert_eq!((f.at.left, f.at.right), (490.0, 1290.0));
        play(&mut k, &mut t, None, &mut f, 3.0); assert_eq!((f.at.left, f.at.right), (960.0, 1920.0));
        // Wider than all that is left: as far as it goes, and no fighting over it.
        let (mut k, mut f) = (Keeper::default(), Fake { at: W, min: 1500.0, fixed: false });
        assert!(play(&mut k, &mut t, Some(&r), &mut f, 60.0) <= 2);
        assert_eq!(f.at.left, 0.0);
        let (mut k, mut f) = (Keeper::default(), Fake { at: a(1500.0, 200.0, 1750.0, 600.0), min: 0.0, fixed: true });
        assert_eq!(play(&mut k, &mut t, Some(&r), &mut f, 60.0), 1);
        assert_eq!((f.at.left, f.at.right), (1040.0, 1290.0));
    }
    #[test]
    fn zooming_twice_goes_back_to_the_size_before() {
        let (mut k, mut t, r) = (Keeper::default(), 0.0, room(320.0, true));
        let small = a(200.0, 100.0, 1000.0, 700.0);
        let mut f = Fake { at: small, min: 300.0, fixed: false };
        assert_eq!(play(&mut k, &mut t, Some(&r), &mut f, 2.0), 0);
        for _ in 0..3 {
            f.at = W; play(&mut k, &mut t, Some(&r), &mut f, 3.0); assert_eq!(f.at.right, 1600.0);
            f.at = W; play(&mut k, &mut t, Some(&r), &mut f, 3.0); assert_eq!(f.at, small);
        }
        // Back to where the dock had moved it, not to a place from longer ago; and to a half.
        for (put, then) in [(a(1300.0, 100.0, 1800.0, 600.0), a(1100.0, 100.0, 1600.0, 600.0)), (Area { left: 960.0, ..W }, Area { left: 800.0, right: 1600.0, ..W })] {
            f.at = put; play(&mut k, &mut t, Some(&r), &mut f, 3.0); assert_eq!(f.at, then);
            f.at = W; play(&mut k, &mut t, Some(&r), &mut f, 3.0); assert_eq!(f.at.right, 1600.0);
            f.at = W; play(&mut k, &mut t, Some(&r), &mut f, 3.0); assert_eq!(f.at, then);
        }
    }
    #[test]
    fn a_stubborn_program_is_left_alone() {
        let (mut k, mut t, r) = (Keeper::default(), 0.0, room(320.0, true));
        let mut n = 0;
        // It never does anything, for five minutes: asked a few times at first, then no more.
        while t < 300.0 { n += k.step(t, Some(&r), &[Win { id: 1, pid: 1, at: W }]).len(); t += 0.15; }
        assert_eq!(n, 1 + TRIES as usize);
        let (mut k, mut n, mut at) = (Keeper::default(), 0, W);
        while t < 600.0 { let m = k.step(t, Some(&r), &[Win { id: 1, pid: 1, at }]); n += m.len(); at = m.first().map_or(W, |m| m.to); t += 0.15; }
        assert!(n <= 60, "{n}");
    }
    #[test]
    fn a_window_made_large_right_after_a_move_makes_room_too() {
        // As Safari did: it opened a little under the dock and was moved, and filled the screen a moment later.
        let (r, small) = (room(320.0, true), a(298.0, 40.0, 1622.0, 980.0));
        for wait in 1..12 {
            let (mut k, mut t, mut f) = (Keeper::default(), 0.0, Fake { at: small, min: 300.0, fixed: false });
            play(&mut k, &mut t, Some(&r), &mut f, 0.15 * wait as f64);
            f.at = W; play(&mut k, &mut t, Some(&r), &mut f, 4.0);
            assert!(f.at == Area { right: 1600.0, ..W }, "{wait}: {:?}", f.at);
            play(&mut k, &mut t, None, &mut f, 3.0); assert_eq!(f.at, W, "{wait}");
            // The other way round: put somewhere out of the way, it stays there, also when the dock goes.
            let (mut k, mut t, mut f, own) = (Keeper::default(), 0.0, Fake { at: W, min: 300.0, fixed: false }, a(100.0, 100.0, 700.0, 600.0));
            play(&mut k, &mut t, Some(&r), &mut f, 0.15 * wait as f64);
            f.at = own; play(&mut k, &mut t, Some(&r), &mut f, 3.0); play(&mut k, &mut t, None, &mut f, 3.0);
            assert_eq!(f.at, own, "{wait}");
        }
    }
    #[test]
    fn a_program_that_does_not_listen_yet_is_asked_again() {
        let r = room(320.0, true);
        for (from, to) in [(W, Area { right: 1600.0, ..W }), (a(1300.0, 100.0, 1800.0, 600.0), a(1100.0, 100.0, 1600.0, 600.0))] {
            for deaf in [0.5, 2.0, 5.0, 10.0] {
                let (mut k, mut t, mut f) = (Keeper::default(), 0.0, Fake { at: from, min: 300.0, fixed: false });
                while t < deaf { let _ = k.step(t, Some(&r), &[Win { id: 7, pid: 1, at: f.at }]); t += 0.15; }
                play(&mut k, &mut t, Some(&r), &mut f, 15.0); assert_eq!(f.at, to, "{deaf}");
                play(&mut k, &mut t, None, &mut f, 3.0); assert_eq!(f.at, from, "{deaf}");
                // It does what it was told only after a while, all by itself.
                let (mut k, mut t) = (Keeper::default(), 0.0);
                while t < deaf { let _ = k.step(t, Some(&r), &[Win { id: 7, pid: 1, at: from }]); t += 0.15; }
                f.at = to; assert_eq!(play(&mut k, &mut t, Some(&r), &mut f, 40.0), 0, "{deaf}");
                play(&mut k, &mut t, None, &mut f, 3.0); assert_eq!(f.at, from, "{deaf}");
            }
        }
    }
    #[test]
    fn a_nudge_while_the_program_is_not_listening_makes_no_difference() {
        let (mut k, mut t, r) = (Keeper::default(), 0.0, room(630.0, true));
        let (one, two) = (a(1310.0, 220.0, 1920.0, 720.0), a(1290.0, 195.0, 1920.0, 695.0));
        while t < 5.2 { let _ = k.step(t, Some(&r), &[Win { id: 7, pid: 1, at: if t < 2.2 { one } else { two } }]); t += 0.15; }
        let mut f = Fake { at: two, min: 200.0, fixed: false };
        play(&mut k, &mut t, Some(&r), &mut f, 15.0); assert!(f.at.right <= 1290.0, "{:?}", f.at);
    }
    #[test]
    fn a_moving_window_is_not_touched() {
        let (mut k, r) = (Keeper::default(), room(320.0, true));
        for i in 0..50 { let x = i as f64 * 20.0; assert!(k.step(i as f64 * 0.15, Some(&r), &[Win { id: 1, pid: 1, at: a(900.0 + x, 100.0, 1500.0 + x, 600.0) }]).is_empty()); }
    }
    #[test]
    fn a_window_that_cannot_be_moved_is_soon_left_alone() {
        let (mut k, mut t, r, mut n) = (Keeper::default(), 0.0, room(320.0, true), 0);
        while t < 120.0 { for m in k.step(t, Some(&r), &[Win { id: 1, pid: 1, at: W }]) { n += 1; k.refused(m.id, t); } t += 0.15; }
        assert_eq!(n, 1 + TRIES as usize);
        // Ready after a second: it is moved after all.
        let (mut k, mut t, mut f) = (Keeper::default(), 0.0, W);
        while t < 5.0 { for m in k.step(t, Some(&r), &[Win { id: 1, pid: 1, at: f }]) { if t < 1.0 { k.refused(m.id, t); } else { f = m.to; } } t += 0.15; }
        assert_eq!(f.right, 1600.0);
    }
    #[test]
    fn a_program_that_hangs_gets_its_window_back_later() {
        let (mut k, mut t, r) = (Keeper::default(), 0.0, room(320.0, true));
        let mut f = Fake { at: W, min: 300.0, fixed: false };
        play(&mut k, &mut t, Some(&r), &mut f, 3.0);
        // The dock goes while the program hangs for a minute.
        let end = t + 60.0;
        while t < end { for m in k.step(t, None, &[Win { id: 7, pid: 1, at: f.at }]) { k.later(m.id); } t += 0.15; }
        assert!(k.owes());
        play(&mut k, &mut t, None, &mut f, 5.0); assert_eq!(f.at, W); assert!(!k.owes());
        // It also comes back when it does answer but does not move at first.
        play(&mut k, &mut t, Some(&r), &mut f, 3.0);
        let end = t + 30.0; let stuck = f.at;
        while t < end { let _ = k.step(t, None, &[Win { id: 7, pid: 1, at: stuck }]); t += 0.15; }
        play(&mut k, &mut t, None, &mut f, 8.0); assert_eq!(f.at, W);
    }
    #[test]
    fn a_window_out_of_sight_waits_for_its_turn() {
        let (mut k, mut t, r) = (Keeper::default(), 0.0, room(320.0, true));
        let mut f = Fake { at: W, min: 300.0, fixed: false };
        play(&mut k, &mut t, Some(&r), &mut f, 3.0);
        // Minimised for a day, during which the dock is unpinned.
        assert!(k.step(t, None, &[]).is_empty() && !k.owes_any(&[]) && k.owes());
        k.forget_all_but(&[7].into()); t += 86400.0;
        play(&mut k, &mut t, None, &mut f, 3.0); assert_eq!(f.at, W);
        // Closed: nothing is owed.
        play(&mut k, &mut t, Some(&r), &mut f, 3.0); k.forget_all_but(&[].into()); assert!(!k.owes());
    }
    /// Windows placed anywhere at any moment, docks that change, programs that don't listen for a while, answer late or
    /// have sizes in steps: in the end nothing is under the dock, all is at rest, and nothing is owed once it has gone.
    #[test]
    fn whatever_happens_no_window_stays_under_the_dock() {
        fn some(s: &mut u64, n: u64) -> f64 { *s ^= *s << 13; *s ^= *s >> 7; *s ^= *s << 17; (*s % n) as f64 }
        fn dock(s: &mut u64) -> Room { room([165.0, 320.0, 475.0, 630.0][some(s, 4) as usize], some(s, 2) == 0.0) }
        fn place(s: &mut u64, min: f64) -> Area {
            match some(s, 6) as u32 {
                0 => W, 1 => Area { right: 960.0, ..W }, 2 => Area { left: 960.0, ..W },
                _ => { let (l, t) = (some(s, 1500), 25.0 + some(s, 300)); let w = (250.0 + some(s, 1920 - l as u64)).min(1920.0 - l).max(min); a(l, t, l + w, t + 500.0) }
            }
        }
        struct World { k: Keeper, t: f64, at: Area, deaf: f64, late: Option<(f64, Area)>, min: f64, steps: bool }
        impl World {
            fn run(&mut self, s: &mut u64, r: Option<&Room>, secs: f64) -> usize {
                let (end, mut n) = (self.t + secs, 0);
                while self.t < end {
                    if let Some((_, to)) = self.late.filter(|l| self.t >= l.0) { self.at = to; self.late = None; }
                    for m in self.k.step(self.t, r, &[Win { id: 1, pid: 1, at: self.at }]) {
                        n += 1;
                        if self.t < self.deaf { continue; }
                        let w = m.to.w().max(self.min);
                        let to = Area { right: m.to.left + if self.steps { (w / 7.0).floor() * 7.0 } else { w }, ..m.to };
                        if some(s, 4) == 0.0 { self.late = Some((self.t + some(s, 4) / 10.0, to)); } else { self.at = to; }
                    }
                    self.t += 0.15;
                }
                n
            }
        }
        for seed in 1..4000u64 {
            let s = &mut seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let (steps, min) = (some(s, 3) == 0.0, if some(s, 3) == 0.0 { 600.0 } else { 200.0 });
            let mut r = dock(s);
            let mut w = World { k: Keeper::default(), t: 0.0, at: place(s, min), deaf: 0.0, late: None, min, steps };
            for _ in 0..1 + some(s, 6) as u32 {
                match some(s, 4) as u32 { 0 => r = dock(s), 1 => w.deaf = w.t + some(s, 60) / 10.0, _ => { w.at = place(s, min); w.late = None; } }
                let secs = some(s, 30) / 10.0;
                w.run(s, Some(&r), secs);
            }
            w.run(s, Some(&r), 45.0);
            assert!(r.over(w.at) <= 8.0 || w.at.w() > r.free().w(), "{seed}: {:?} under {:?}", w.at, r.strip);
            assert_eq!(w.run(s, Some(&r), 30.0), 0, "{seed}: does not come to rest");
            w.run(s, None, 45.0);
            assert!(!w.k.owes(), "{seed}: still owes");
        }
    }
}
