//! Battery: how full it is, whether it is charging, and how long it will last, as Windows reports it.
use super::*;

/// What Windows says about the battery.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Power {
    /// A desktop PC, or a battery Windows cannot read.
    None { plugged: bool, saver: bool },
    Battery { pct: u8, charging: bool, plugged: bool, saver: bool, mins: Option<u32> },
}

#[derive(Default)]
pub struct State { last: Option<Power> }

pub static SPEC: Spec = Spec { id: "battery", name: "Battery", height, paint, click: no_click, tick, data: no_data, settings: no_settings, animated: still };

/// The longest time left that is believed: no laptop battery lasts two days.
const MAX_MINS: u32 = 48 * 60;

/// Turns the fields of SYSTEM_POWER_STATUS into a reading. Windows uses 255 (and -1 for the time) for "unknown",
/// and flag 128 for "no system battery"; none of those may reach the screen as a number.
pub fn reading(ac: u8, flag: u8, pct: u8, saver: u8, secs: u32) -> Power {
    let plugged = ac == 1;
    if flag == 255 || flag & 128 != 0 || pct > 100 { return Power::None { plugged, saver: saver == 1 }; }
    let charging = flag & 8 != 0;
    // Windows only knows the time left while running on the battery; a zero is not a real estimate, and neither is
    // anything past MAX_MINS (some firmware reports garbage such as 0xFFFFFFFE seconds, "1193046 h left").
    let mins = if secs == u32::MAX || secs == 0 || plugged { None } else { Some(secs.div_ceil(60)).filter(|&m| m <= MAX_MINS) };
    Power::Battery { pct, charging, plugged, saver: saver == 1, mins }
}
#[cfg(target_os = "macos")]
fn read() -> Power { let (ac, flag, pct, saver, secs) = crate::os::battery(); reading(ac, flag, pct, saver, secs) }
#[cfg(windows)]
fn read() -> Power {
    let mut p = windows::Win32::System::Power::SYSTEM_POWER_STATUS::default();
    if unsafe { windows::Win32::System::Power::GetSystemPowerStatus(&mut p) }.is_err() { return Power::None { plugged: true, saver: false }; }
    reading(p.ACLineStatus, p.BatteryFlag, p.BatteryLifePercent, p.SystemStatusFlag, p.BatteryLifeTime)
}
fn power(a: &mut App) -> Power {
    if a.demo { return Power::Battery { pct: 74, charging: false, plugged: false, saver: false, mins: Some(160) }; }
    *a.ws.battery.last.get_or_insert_with(read)
}
fn tick(a: &mut App) { if !a.demo { a.ws.battery.last = Some(read()); } }

/// Which line goes under the percent.
#[derive(PartialEq, Debug)]
pub enum Line { NoBattery, Charging, Plugged, Left(u32), OnBattery }
pub fn line(p: Power) -> Line {
    match p {
        Power::None { .. } => Line::NoBattery,
        Power::Battery { charging: true, .. } => Line::Charging,
        Power::Battery { plugged: true, .. } => Line::Plugged,
        Power::Battery { mins: Some(m), .. } => Line::Left(m),
        Power::Battery { .. } => Line::OnBattery,
    }
}
/// The line under the percent: "2 h 40 min left", "Charging", "Plugged in" or "On battery".
pub fn status(p: Power) -> String {
    match line(p) {
        Line::NoBattery => t("No battery").to_string(),
        Line::Charging => t("Charging").to_string(),
        Line::Plugged => t("Plugged in").to_string(),
        Line::Left(m) => tf("{0} left", &[&super::praytimes::span(m as f64)]),
        Line::OnBattery => t("On battery").to_string(),
    }
}
/// Amber when the level is low and nothing is charging it.
pub fn low(p: Power) -> bool { matches!(p, Power::Battery { pct, plugged: false, .. } if pct <= 20) }

fn height(_: &App, size: Size, _w: f32) -> f32 { match size { Size::S => 62.0, Size::M => 72.0, Size::L => 116.0 } }

/// A battery outline with its terminal, filled to the level, and a bolt while charging. It never mirrors.
fn glyph(a: &mut App, p: Power, x: f32, y: f32, w: f32, h: f32) {
    let k = a.g.ltr(x, w);
    let (ink, ink2, dim, teal, amber) = (a.th.ink, a.th.ink2, a.th.dim, a.th.teal, a.th.amber);
    let nub = (h * 0.18).max(2.5);
    let bw = w - nub - 1.5;
    let rad = (h * 0.28).min(6.0);
    a.g.stroke(x + 0.75, y + 0.75, bw - 1.5, h - 1.5, rad, if matches!(p, Power::None { .. }) { dim } else { ink2 }, 1.5);
    a.g.fill(x + bw + 1.0, y + h * 0.3, nub, h * 0.4, nub / 2.0, if matches!(p, Power::None { .. }) { dim } else { ink2 });
    if let Power::Battery { pct, charging, .. } = p {
        let pad = (h * 0.17).max(2.5);
        let (fx, fy, fw, fh) = (x + pad, y + pad, bw - 2.0 * pad, h - 2.0 * pad);
        let f = fw * pct as f32 / 100.0;
        if f > 0.5 { a.g.fill(fx, fy, f.max(fh * 0.5).min(fw), fh, (rad - pad / 2.0).max(1.0), if low(p) { amber } else { teal }); }
        if charging {
            // A bolt across the middle, outlined in the card's colour so it reads over the fill and the empty part.
            let (cx, cy, s) = (x + bw / 2.0, y + h / 2.0, h * 0.42);
            let bolt = [v(cx + s * 0.15, cy - s), v(cx - s * 0.55, cy + s * 0.15), v(cx - s * 0.02, cy + s * 0.15), v(cx - s * 0.15, cy + s), v(cx + s * 0.55, cy - s * 0.15), v(cx + s * 0.02, cy - s * 0.15)];
            // on_accent is the theme's colour for marks on a coloured fill: dark on dark themes, white on light.
            let halo = a.th.on_accent;
            a.g.line(&[bolt[0], bolt[1], bolt[2], bolt[3], bolt[4], bolt[5], bolt[0]], alpha(halo, 0.9), 2.2, None);
            a.g.poly(&bolt, ink);
        }
    }
    a.g.unltr(k);
}

fn paint(a: &mut App, r: R, size: Size) {
    a.card(r);
    let p = power(a);
    let (ink, ink2, amber) = (a.th.ink, a.th.ink2, a.th.amber);
    let pct = match p { Power::Battery { pct, .. } => Some(n(&tf("{0}%", &[&pct.to_string()]))), _ => None };
    let line = status(p);
    let col = if low(p) { amber } else { ink };
    if size == Size::S {
        let x = r.x + 10.0;
        glyph(a, p, x, r.y + r.h / 2.0 - 9.0, 34.0, 18.0);
        let (tx, tw) = (x + 43.0, r.w - 20.0 - 43.0);
        match &pct {
            Some(s) => {
                a.g.text(s, tx, r.y + 11.0, tw, 22.0, 17.0, 600, col, Al::L);
                a.g.text(&line, tx, r.y + 33.0, tw, 16.0, META, 400, ink2, Al::L);
            }
            None => {
                a.g.text(&line, tx, r.y + 11.0, tw, 22.0, BODY, 600, ink, Al::L);
                let src = if matches!(p, Power::None { plugged: false, .. }) { t("Power source unknown") } else { t("Plugged in") };
                a.g.text(src, tx, r.y + 33.0, tw, 16.0, META, 400, ink2, Al::L);
            }
        }
        return;
    }
    let (ix, iw, y) = (r.x + 12.0, r.w - 24.0, r.y);
    a.g.text(t("Battery"), ix, y + 8.0, 100.0, 16.0, BODY, 600, ink, Al::L);
    match &pct {
        Some(s) => {
            a.g.text(&line, ix + 100.0, y + 8.0, iw - 100.0, 16.0, META, 400, if low(p) { amber } else { ink2 }, Al::R);
            a.g.text(s, ix, y + 26.0, 92.0, 36.0, FIGURE, 600, col, Al::L);
        }
        None => {
            // A desktop PC: say so plainly instead of drawing an empty battery.
            a.g.text(&line, ix, y + 28.0, iw, 24.0, TITLE, 600, ink, Al::L);
            let src = if matches!(p, Power::None { plugged: false, .. }) { t("Power source unknown") } else { t("This PC runs on mains power") };
            a.g.text(src, ix, y + 51.0, iw, 16.0, META, 400, ink2, Al::L);
        }
    }
    if pct.is_some() { glyph(a, p, ix + 100.0, y + 32.0, iw - 100.0, 26.0); }
    if size == Size::L {
        let track = a.th.track;
        a.g.fill(ix, y + 72.0, iw, 1.0, 0.0, track);
        let (source, saver) = match p {
            Power::Battery { plugged, saver, .. } => (if plugged { t("Mains") } else { t("Battery") }, if saver { t("On") } else { t("Off") }),
            Power::None { plugged, saver } => (if plugged { t("Mains") } else { t("Unknown") }, if saver { t("On") } else { t("Off") }),
        };
        for (i, (k, val)) in [(t("Power source"), source), (t("Energy saver"), saver)].into_iter().enumerate() {
            let ry = y + 78.0 + i as f32 * 17.0;
            a.g.text(k, ix, ry, iw * 0.6, 17.0, META, 400, ink2, Al::L);
            a.g.text(val, ix + iw * 0.4, ry, iw * 0.6, 17.0, META, 600, ink, Al::R);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readings() {
        assert_eq!(reading(0, 1, 74, 0, 9600), Power::Battery { pct: 74, charging: false, plugged: false, saver: false, mins: Some(160) });
        assert_eq!(reading(0, 1, 74, 0, 9601), Power::Battery { pct: 74, charging: false, plugged: false, saver: false, mins: Some(161) });
        assert_eq!(reading(1, 8 | 1, 50, 0, u32::MAX), Power::Battery { pct: 50, charging: true, plugged: true, saver: false, mins: None });
        assert_eq!(reading(1, 1, 100, 0, u32::MAX), Power::Battery { pct: 100, charging: false, plugged: true, saver: false, mins: None });
        assert_eq!(reading(0, 2, 12, 1, u32::MAX), Power::Battery { pct: 12, charging: false, plugged: false, saver: true, mins: None });
        assert_eq!(reading(0, 1, 50, 0, 0), Power::Battery { pct: 50, charging: false, plugged: false, saver: false, mins: None });
    }
    #[test]
    fn absurd_estimates_are_dropped() {
        assert_eq!(line(reading(0, 1, 90, 0, u32::MAX - 1)), Line::OnBattery);
        assert_eq!(line(reading(0, 1, 90, 0, 48 * 3600 + 1)), Line::OnBattery);
        assert_eq!(line(reading(0, 1, 90, 0, 48 * 3600)), Line::Left(48 * 60));
        assert_eq!(line(reading(0, 1, 90, 0, 1)), Line::Left(1));
    }
    #[test]
    fn no_battery_is_never_a_number() {
        assert_eq!(reading(1, 128, 255, 0, u32::MAX), Power::None { plugged: true, saver: false });
        assert_eq!(reading(1, 255, 255, 0, u32::MAX), Power::None { plugged: true, saver: false });
        assert_eq!(reading(255, 128, 100, 1, 0), Power::None { plugged: false, saver: true });
        assert_eq!(reading(0, 1, 101, 0, 0), Power::None { plugged: false, saver: false });
    }
    #[test]
    fn lines() {
        assert_eq!(line(reading(0, 1, 74, 0, 9600)), Line::Left(160));
        assert_eq!(line(reading(0, 1, 74, 0, 600)), Line::Left(10));
        assert_eq!(line(reading(1, 9, 74, 0, u32::MAX)), Line::Charging);
        assert_eq!(line(reading(1, 1, 100, 0, u32::MAX)), Line::Plugged);
        assert_eq!(line(reading(0, 1, 74, 0, u32::MAX)), Line::OnBattery);
        assert_eq!(line(reading(1, 128, 255, 0, u32::MAX)), Line::NoBattery);
    }
    #[test]
    fn low_only_when_unplugged() {
        assert!(low(reading(0, 2, 20, 0, 600)));
        assert!(!low(reading(0, 1, 21, 0, 600)));
        assert!(!low(reading(1, 9, 10, 0, u32::MAX)));
        assert!(!low(reading(1, 128, 255, 0, u32::MAX)));
    }
}
