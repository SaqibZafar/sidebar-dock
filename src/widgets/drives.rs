//! Drives: free space and read and write speed for each.
use super::*;

#[derive(Default)]
pub struct State {}
use crate::ui::{bytes, rate};

pub static SPEC: Spec = Spec { id: "drives", name: "Drives", height, paint, click: no_click, tick: no_tick, data: no_data, settings: no_settings, animated: still };

/// Under this share free, a drive is nearly full and shown in amber.
const LOW: f32 = 0.15;
/// The share of a drive that is free, 0..1; an empty reading counts as free.
pub fn share(free: u64, total: u64) -> f32 { if total == 0 { 1.0 } else { (free as f64 / total as f64).clamp(0.0, 1.0) as f32 } }
/// The fullest drive by share free, since that is the one that needs attention first.
pub fn fullest(space: &[(u64, u64)]) -> Option<usize> {
    space.iter().enumerate().filter(|(_, d)| d.1 > 0).min_by(|x, y| share(x.1 .0, x.1 .1).total_cmp(&share(y.1 .0, y.1 .1))).map(|(i, _)| i)
}
/// A Mac names its volumes ("Macintosh HD"), so the name gets the first line and the free space the second.
const NAMED: bool = cfg!(target_os = "macos");
const ROW: f32 = if NAMED { 52.0 } else { 37.0 };
/// Large shows the same as medium: every drive already has its own row.
fn height(a: &App, size: Size, _w: f32) -> f32 { match size { Size::S => 62.0, _ => 32.0 + a.d.drives.len() as f32 * ROW } }
fn paint(a: &mut App, r: R, size: Size) {
    a.card(r);
    let (ink, ink2, dim, accent, teal, amber, track) = (a.th.ink, a.th.ink2, a.th.dim, a.th.accent, a.th.teal, a.th.amber, a.th.track);
    let grey = mix(ink2, track | 0xFF000000, 0.35);
    if size == Size::S {
        // The fullest drive, since that is the one that needs attention first.
        let space: Vec<(u64, u64)> = a.d.drives.iter().map(|d| (d.free, d.total)).collect();
        let Some(d) = fullest(&space).and_then(|i| a.d.drives.get(i)) else {
            a.g.text(t("Drives"), r.x + 10.0, r.y + 8.0, r.w - 20.0, 18.0, BODY, 600, ink, Al::L);
            return;
        };
        let (l, f, total) = (d.label(), d.free, d.total);
        let free = share(f, total);
        let low = free < LOW;
        let (x, w) = (r.x + 10.0, r.w - 20.0);
        let lw = if NAMED { w } else { a.g.width(&l, BODY, 600) + 6.0 };
        a.g.text(&l, x, r.y + 7.0, lw, 18.0, BODY, 600, ink, Al::L);
        if !NAMED { a.g.text(&n(&tf("{0} free", &[&bytes(f)])), x + lw, r.y + 7.0, w - lw, 18.0, META, 400, if low { amber } else { ink2 }, Al::L); }
        a.g.fill(x, r.y + 31.0, w, 5.0, 2.5, track);
        a.g.fill(x, r.y + 31.0, w * (1.0 - free), 5.0, 2.5, if low { amber } else { grey });
        let (s, c) = if NAMED { (tf("{0} free", &[&bytes(f)]), if low { amber } else { ink2 }) } else { (tf("of {0}", &[&bytes(total)]), ink2) };
        a.g.text(&n(&s), x, r.y + 39.0, w, 16.0, META, 400, c, Al::L);
        return;
    }
    let (ix, iw, y) = (r.x + 12.0, r.w - 24.0, r.y);
    a.g.text(t("Drives"), ix, y + 8.0, 80.0, 16.0, BODY, 600, ink, Al::L);
    for (l, c, rx) in [(t("Read"), accent, iw - 48.0), (t("Write"), teal, iw)] {
        let w = a.g.width(l, META, 400);
        a.g.text(l, ix + rx - w - 2.0, y + 8.0, w + 2.0, 16.0, META, 400, ink2, Al::R);
        a.g.dot(ix + rx - w - 7.0, y + 16.5, 3.0, c);
    }
    for i in 0..a.d.drives.len() {
        let d = &a.d.drives[i];
        let ry = y + 28.0 + i as f32 * ROW;
        let free = share(d.free, d.total);
        let low = free < LOW;
        let (l, f, rd, wr) = (d.label(), d.free, d.r, d.w);
        let max = d.rh.iter().chain(&d.wh).cloned().fold(1048576.0, f32::max);
        let (lw, fx, fy) = if NAMED { (104.0, ix, ry + 17.0) } else { (20.0, ix + 20.0, ry) };
        a.g.text(&l, ix, ry, lw, 18.0, BODY, 600, ink, Al::L);
        a.g.text(&n(&tf("{0} free", &[&bytes(f)])), fx, fy, if NAMED { 104.0 } else { 88.0 }, 18.0, META, 400, if low { amber } else { ink2 }, Al::L);
        let ry = if NAMED { ry + 16.0 } else { ry };
        a.g.fill(ix, ry + 21.0, 100.0, 5.0, 2.5, track);
        a.g.fill(ix, ry + 21.0, 100.0 * (1.0 - free), 5.0, 2.5, if low { amber } else { grey });
        let sw = iw - 192.0;
        a.g.fill(ix + 112.0, ry + 27.0, sw, 1.0, 0.0, track);
        a.spark(&a.d.drives[i].rh, ix + 112.0, ry + 27.0, sw, 24.0, max, accent, true);
        a.spark(&a.d.drives[i].wh, ix + 112.0, ry + 27.0, sw, 24.0, max, teal, true);
        for (j, (q, c)) in [(rd, accent), (wr, teal)].into_iter().enumerate() {
            let busy = q > 1024.0;
            a.g.text(&n(&rate(q)), ix + iw - 74.0, ry - 1.0 + j as f32 * 15.0, 74.0, 16.0, META, if busy { 600 } else { 400 }, if busy { ink } else { dim }, Al::R);
            if busy { a.g.dot(ix + iw - 73.0, ry + 7.5 + j as f32 * 15.0, 2.0, c); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fullest_drive_first() {
        assert_eq!(fullest(&[]), None);
        assert_eq!(fullest(&[(0, 0)]), None);
        assert_eq!(fullest(&[(500, 1000), (77, 931), (900, 1000)]), Some(1));
        assert_eq!(share(5, 0), 1.0);
        assert_eq!(share(2000, 1000), 1.0);
        assert!((share(77, 931) - 0.0827).abs() < 1e-3);
    }
}
