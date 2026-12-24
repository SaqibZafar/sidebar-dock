//! Power plan: switch between the power plans Windows has, including any the user has made.
//!
//! Windows owns the plans. The list, the names and which one is in use are read from it, never remembered here, so a
//! plan made, renamed or picked anywhere else shows up within seconds.
use super::*;
use std::time::Instant;
#[cfg(windows)]
use windows::{
    core::{w, GUID, PCWSTR}, Win32::Foundation::{LocalFree, ERROR_SUCCESS, HLOCAL},
    Win32::System::Power::{PowerEnumerate, PowerGetActiveScheme, PowerReadACValueIndex, PowerReadFriendlyName, PowerSetActiveScheme, ACCESS_SCHEME},
};
/// A Mac has power modes instead of plans: Low Power, Automatic and, on a few, High Power. They stand in for the three.
#[cfg(target_os = "macos")]
#[path = "../../mac/src/power.rs"]
mod os;
#[cfg(target_os = "macos")]
use os::*;

const SAVER: GUID = GUID::from_u128(0xa1841308_3541_4fab_bc81_f71556f20b4a);
const BALANCED: GUID = GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e);
const HIGH: GUID = GUID::from_u128(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c);
/// Every plan records which of the three it behaves like: 0 saver, 1 high performance, 2 balanced.
#[cfg(windows)]
const NO_SUBGROUP: GUID = GUID::from_u128(0xfea3413e_7e05_4911_9a71_700331f1c294);
#[cfg(windows)]
const PERSONALITY: GUID = GUID::from_u128(0x245d8541_3943_4422_b025_13a784f679b7);

/// What a plan leans towards. It picks the gauge and the order, from least power to most.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Lean { Saver, Balanced, High }
#[derive(Clone, PartialEq, Debug)]
pub struct Plan {
    id: GUID, name: String, lean: Lean,
    /// One of Windows' own three, still under its original name.
    stock: bool,
}

#[derive(Default)]
pub struct State {
    plans: Vec<Plan>,
    active: Option<GUID>,
    /// Seconds since the list was last read.
    age: u32,
    /// A change is on its way to Windows; until it answers, the card shows the plan that was clicked.
    busy: bool,
    failed: Option<Instant>,
}

pub static SPEC: Spec = Spec { id: "power", name: "Power plan", height, paint, click, tick, data, settings: no_settings, animated: still };
const KIND: usize = POWER;
/// How many plans get a button on the small and medium cards; the rest are behind "…".
const SLOTS: usize = 3;
/// The most rows the large card shows. Past that its last row opens the whole list.
const ROWS: usize = 8;
/// Click codes: below ALL they are a plan's place in the list.
const ALL: u32 = 1000;
const MANAGE: u32 = 1001;
const CREATE: u32 = 1002;
const MODE: u32 = 1003;

#[cfg(windows)]
fn wide(b: &[u8]) -> String {
    let u: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
    String::from_utf16_lossy(&u).trim().to_string()
}
#[cfg(windows)]
fn name_of(id: &GUID) -> String {
    let mut size = 0u32;
    unsafe {
        let _ = PowerReadFriendlyName(None, Some(id), None, None, None, &mut size);
        if size == 0 || size > 8192 { return String::new(); }
        let mut b = vec![0u8; size as usize];
        if PowerReadFriendlyName(None, Some(id), None, None, Some(b.as_mut_ptr()), &mut size) != ERROR_SUCCESS { return String::new(); }
        wide(&b)
    }
}
/// Windows stores its own plans' names as a reference into a system file ("@%SystemRoot%\\system32\\powrprof.dll,-15,
/// Balanced"), which is how the name follows Windows' language. Once the user renames the plan it is plain text.
#[cfg(windows)]
fn is_stock(id: &GUID) -> bool {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ};
    if ![SAVER, BALANCED, HIGH].contains(id) { return false; }
    let key = windows::core::HSTRING::from(format!("SYSTEM\\CurrentControlSet\\Control\\Power\\User\\PowerSchemes\\{id:?}"));
    let mut b = [0u8; 1024];
    let mut size = b.len() as u32;
    let e = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &key, w!("FriendlyName"), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND, None, Some(b.as_mut_ptr() as _), Some(&mut size)) };
    e == ERROR_SUCCESS && wide(&b).starts_with('@')
}
#[cfg(windows)]
fn lean_of(id: &GUID) -> Lean {
    match *id { SAVER => return Lean::Saver, BALANCED => return Lean::Balanced, HIGH => return Lean::High, _ => {} }
    let mut n = 2u32;
    let ok = unsafe { PowerReadACValueIndex(None, Some(id), Some(&NO_SUBGROUP), Some(&PERSONALITY), &mut n) } == ERROR_SUCCESS;
    match n { 0 if ok => Lean::Saver, 1 if ok => Lean::High, _ => Lean::Balanced }
}
#[cfg(windows)]
fn read_plans() -> Vec<Plan> {
    let mut out = vec![];
    for i in 0..64 {
        let mut id = GUID::zeroed();
        let mut size = size_of::<GUID>() as u32;
        if unsafe { PowerEnumerate(None, None, None, ACCESS_SCHEME, i, Some(&mut id as *mut GUID as *mut u8), &mut size) } != ERROR_SUCCESS { break; }
        out.push(Plan { id, name: name_of(&id), lean: lean_of(&id), stock: is_stock(&id) });
    }
    sort(&mut out);
    out
}
/// Windows' own three come first, from least power to most, then the user's plans by name.
fn sort(p: &mut [Plan]) {
    p.sort_by_key(|p| (![SAVER, BALANCED, HIGH].contains(&p.id), p.lean, p.name.to_lowercase()));
}
#[cfg(windows)]
fn read_active() -> Option<GUID> {
    let mut p: *mut GUID = std::ptr::null_mut();
    unsafe {
        if PowerGetActiveScheme(None, &mut p) != ERROR_SUCCESS || p.is_null() { return None; }
        let id = *p;
        let _ = LocalFree(Some(HLOCAL(p as _)));
        Some(id)
    }
}
#[cfg(windows)]
fn set_active(id: &GUID) -> Result<Vec<u8>, String> {
    let e = unsafe { PowerSetActiveScheme(None, Some(id)) };
    if e == ERROR_SUCCESS { Ok(vec![]) } else { Err(e.0.to_string()) }
}
fn load(a: &mut App) {
    if a.demo {
        // `kv.power.sample` sets how many plans a rendered picture shows.
        let count = a.kv("power.sample").and_then(|s| s.parse().ok()).unwrap_or(3usize);
        let all = [(BALANCED, "Balanced", Lean::Balanced), (SAVER, "Power saver", Lean::Saver), (HIGH, "High performance", Lean::High),
            (GUID::from_u128(4), "Video editing at night", Lean::High), (GUID::from_u128(5), "Travel", Lean::Saver)];
        let s = &mut a.ws.power;
        s.plans = all.iter().take(count).map(|(id, n, l)| Plan { id: *id, name: n.to_string(), lean: *l, stock: [SAVER, BALANCED, HIGH].contains(id) }).collect();
        sort(&mut s.plans);
        s.active = if count > 4 { Some(GUID::from_u128(4)) } else { Some(BALANCED) };
        return;
    }
    let s = &mut a.ws.power;
    s.plans = read_plans();
    s.age = 0;
    if !s.busy { s.active = read_active(); }
}
fn tick(a: &mut App) {
    let s = &mut a.ws.power;
    s.age += 1;
    if s.plans.is_empty() || s.age >= 5 { return load(a); }
    if !a.demo && !s.busy { s.active = read_active(); }
}
fn data(a: &mut App, _: u32, r: Result<Vec<u8>, String>) {
    a.ws.power.busy = false;
    a.ws.power.failed = r.is_err().then(Instant::now);
    load(a);
}

/// Windows' own three are named in the dock's language, the others as the user named them.
fn label(p: &Plan) -> String {
    match p.lean {
        _ if !p.stock => if p.name.is_empty() { t("Unnamed plan").into() } else { p.name.clone() },
        Lean::Saver => t("Power saver").into(),
        Lean::Balanced => t("Balanced").into(),
        Lean::High => t("High performance").into(),
    }
}
/// A name short enough for a button on the medium card.
fn short(p: &Plan) -> String {
    match p.lean {
        Lean::Saver if p.stock => t("Saver").into(),
        Lean::High if p.stock => t("Performance").into(),
        _ => label(p),
    }
}
fn gauge(l: Lean) -> char { match l { Lean::Saver => '\u{EC48}', Lean::Balanced => '\u{EC49}', Lean::High => '\u{EC4A}' } }

/// Which plans get a button when there is room for `max`: the first ones, but the one in use is always among them.
fn slots(count: usize, active: Option<usize>, max: usize) -> Vec<usize> {
    let mut v: Vec<usize> = (0..count.min(max)).collect();
    if let (Some(a), Some(last)) = (active, v.last_mut()) { if a > *last { *last = a; } }
    v
}

/// Opens a page of Windows' own Power Options, where plans are made, changed and deleted.
#[cfg(windows)]
fn control(code: u32) {
    let args: PCWSTR = match code {
        MODE => return crate::open_url("ms-settings:powersleep"),
        CREATE => w!("/name Microsoft.PowerOptions /page pageCreateNewPlan"),
        _ => w!("/name Microsoft.PowerOptions"),
    };
    use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    unsafe { let _ = ShellExecuteW(None, w!("open"), w!("control.exe"), args, None, SW_SHOWNORMAL); }
}
fn click(a: &mut App, code: u32) {
    let i = match code {
        MANAGE | CREATE | MODE => return control(code),
        ALL => {
            load(a);
            let s = &a.ws.power;
            let ids: Vec<GUID> = s.plans.iter().map(|p| p.id).collect();
            let mut items: Vec<(String, bool)> = s.plans.iter().map(|p| (label(p).replace('&', "&&"), Some(p.id) == s.active)).collect();
            items.push((String::new(), false));
            items.push((t("Create a plan").into(), false));
            items.push((t("Manage in Windows").into(), false));
            let r = a.popup(&items);
            if r == ids.len() + 2 { return click(a, CREATE); }
            if r == ids.len() + 3 { return click(a, MANAGE); }
            // The list may have been read again while the menu was open, so the plan is found by its id.
            let Some(i) = r.checked_sub(1).and_then(|r| ids.get(r)).and_then(|id| a.ws.power.plans.iter().position(|p| p.id == *id)) else { return };
            i
        }
        n => n as usize,
    };
    let Some(id) = a.ws.power.plans.get(i).map(|p| p.id) else { return };
    let s = &mut a.ws.power;
    if s.busy || s.active == Some(id) { return; }
    s.busy = true;
    s.failed = None;
    s.active = Some(id);
    // Applying a plan makes Windows tell every driver and program, which can take a moment; the dock doesn't wait for it.
    let post = a.poster();
    std::thread::spawn(move || {
        post.send(KIND, 1, set_active(&id));
    });
}

fn height(a: &App, size: Size, _w: f32) -> f32 {
    match size { Size::S => 62.0, Size::M => 68.0, Size::L => 30.0 + 30.0 * a.ws.power.plans.len().clamp(1, ROWS) as f32 + 39.0 }
}

/// One button in the row: its click code, icon, full name, whether it is the plan in use, and its short name.
type Btn = (u32, char, String, bool, String);
/// The row of buttons, as one segmented control. Returns the label under the pointer.
fn row(a: &mut App, b: &[Btn], more: bool, x: f32, y: f32, w: f32, h: f32, labels: bool) -> Option<String> {
    let th = a.th;
    a.g.fill(x, y, w, h, 7.0, th.well);
    let mw = if more { 28.0 } else { 0.0 };
    let room = w - 4.0 - mw;
    // With labels each button is as wide as its label needs, plus an equal share of what is left, so "Performance"
    // is not cut to make room for a short "Saver". Without labels they are all the same width.
    let need: Vec<f32> = b.iter().map(|x| if labels { 17.0 + a.g.width(&x.4, META, if x.3 { 600 } else { 400 }) + 12.0 } else { 0.0 }).collect();
    let spare = (room - need.iter().sum::<f32>()) / b.len().max(1) as f32;
    let widths: Vec<f32> = if labels && spare >= 0.0 { need.iter().map(|n| n + spare).collect() } else { vec![room / b.len().max(1) as f32; b.len()] };
    let mut over = None;
    let mut bx = x + 2.0;
    for (i, (code, icon, name, on, cut)) in b.iter().enumerate() {
        let bw = widths[i];
        let hot = a.wz(KIND, *code, bx, y, bw, h);
        if *on {
            a.g.fill(bx, y + 2.0, bw, h - 4.0, 5.0, th.sel);
            if th.hc { a.g.stroke(bx + 0.5, y + 2.5, bw - 1.0, h - 5.0, 5.0, th.ink, 1.0); }
        } else if hot { a.g.fill(bx, y + 2.0, bw, h - 4.0, 5.0, th.hover); }
        if hot { over = Some(name.clone()); }
        let (ic, tc) = (if *on { th.link } else if hot { th.ink } else { th.ink2 }, if *on || hot { th.ink } else { th.ink2 });
        if labels {
            // Icon and label side by side, centred together. Right to left, the icon leads on the right.
            let wt = if *on { 600 } else { 400 };
            let tw = a.g.width(cut, META, wt).min(bw - 8.0 - 17.0);
            let gx = bx + (bw - 17.0 - tw) / 2.0;
            a.g.icon(*icon, gx, y, 14.0, h, 13.0, ic);
            a.g.text(cut, gx + 17.0, y, tw + 1.0, h, META, wt, tc, Al::L);
        } else { a.g.icon(*icon, bx, y, bw, h, 15.0, ic); }
        bx += bw;
    }
    if more {
        let bx = x + w - 2.0 - mw;
        let hot = a.wz(KIND, ALL, bx, y, mw, h);
        if hot { a.g.fill(bx, y + 2.0, mw, h - 4.0, 5.0, th.hover); over = Some(t("All plans").into()); }
        a.g.icon('\u{E712}', bx, y, mw, h, 13.0, if hot { th.ink } else { th.ink2 });
    }
    over
}

fn paint(a: &mut App, r: R, size: Size) {
    a.card(r);
    if a.ws.power.plans.is_empty() { load(a); }
    let th = a.th;
    let s = &a.ws.power;
    let failed = s.failed.is_some_and(|f| f.elapsed().as_secs() < 5);
    let active = s.plans.iter().position(|p| Some(p.id) == s.active);
    let names: Vec<(String, char, String)> = s.plans.iter().map(|p| (label(p), gauge(p.lean), short(p))).collect();
    let count = names.len();
    let btn = |i: usize| -> Btn { (i as u32, names[i].1, names[i].0.clone(), Some(i) == active, names[i].2.clone()) };
    let now = active.map_or(t("Power plan").to_string(), |i| names[i].0.clone());
    let refused = t("Windows refused the change");

    if size == Size::L {
        let (ix, iw) = (r.x + 12.0, r.w - 24.0);
        a.g.text(if failed { refused } else { t("Power plan") }, ix, r.y + 8.0, iw, 16.0, BODY, 600, if failed { th.amber } else { th.ink }, Al::L);
        let shown = slots(count, active, if count > ROWS { ROWS - 1 } else { ROWS });
        let mut y = r.y + 30.0;
        for &i in &shown {
            let (code, icon, name, on, _) = btn(i);
            let hot = a.wz(KIND, code, r.x + 6.0, y, r.w - 12.0, 30.0);
            if on || hot { a.g.fill(r.x + 6.0, y + 1.0, r.w - 12.0, 28.0, 6.0, if on { th.sel } else { th.hover }); }
            if on && th.hc { a.g.stroke(r.x + 6.5, y + 1.5, r.w - 13.0, 27.0, 6.0, th.ink, 1.0); }
            a.g.icon(icon, ix, y, 20.0, 30.0, 16.0, if on { th.link } else { th.ink2 });
            a.g.text(&name, ix + 29.0, y, iw - 29.0 - 22.0, 30.0, BODY, if on { 600 } else { 400 }, if on || hot { th.ink } else { th.ink2 }, Al::L);
            if on { a.g.icon('\u{E73E}', ix + iw - 16.0, y, 16.0, 30.0, 12.0, th.link); }
            y += 30.0;
        }
        if count > ROWS {
            let hot = a.wz(KIND, ALL, r.x + 6.0, y, r.w - 12.0, 30.0);
            a.g.icon('\u{E712}', ix, y, 20.0, 30.0, 13.0, th.ink2);
            a.g.text(t("All plans"), ix + 29.0, y, iw - 29.0, 30.0, BODY, 400, if hot { th.ink } else { th.ink2 }, Al::L);
        }
        let y = r.y + r.h - 33.0;
        a.g.fill(ix, y, iw, 1.0, 0.0, th.track);
        // With only one plan there is nothing to switch, but Windows may still offer a power mode.
        let left = if count <= 1 || cfg!(target_os = "macos") { (MODE, t("Windows power mode")) } else { (CREATE, t("Create a plan")) };
        for (code, s, x, al) in [(left.0, left.1, ix, Al::L), (MANAGE, t("Manage in Windows"), ix + iw / 2.0, Al::R)] {
            let hot = a.wz(KIND, code, x, y + 2.0, iw / 2.0, 28.0);
            a.g.text(s, x, y + 2.0, iw / 2.0, 28.0, META, 400, if hot { th.ink } else { th.link }, al);
        }
        return;
    }

    let mut b: Vec<Btn> = slots(count, active, SLOTS).into_iter().map(btn).collect();
    if count <= 1 { b.push((MODE, '\u{E9E9}', t("Windows power mode").into(), false, t("Power mode").into())); }
    let more = count > SLOTS;
    if size == Size::S {
        // No room for labels: the line above names the plan in use, or the one under the pointer.
        let (x, w) = (r.x + 10.0, r.w - 20.0);
        let over = row(a, &b, more, x, r.y + 29.0, w, 26.0, false);
        let (line, col) = if failed { (refused.to_string(), th.amber) } else { match over { Some(o) => (o, th.ink2), None => (now, th.ink) } };
        a.g.text(&line, x, r.y + 6.0, w, 20.0, BODY, 600, col, Al::L);
        return;
    }
    let (ix, iw) = (r.x + 12.0, r.w - 24.0);
    let over = row(a, &b, more, ix, r.y + 30.0, iw, 28.0, true);
    let manage = t("Manage");
    let mw = a.g.width(manage, META, 400) + 4.0;
    let hot = a.wz(KIND, MANAGE, ix + iw - mw - 6.0, r.y + 4.0, mw + 12.0, 24.0);
    a.g.text(manage, ix + iw - mw, r.y + 8.0, mw, 16.0, META, 400, if hot { th.ink } else { th.link }, Al::R);
    // The title gives way to a plan's full name while the pointer is on it, as a long one is cut on its button.
    let (line, col) = if failed { (refused.to_string(), th.amber) } else { match over { Some(o) => (o, th.ink2), None => (t("Power plan").to_string(), th.ink) } };
    a.g.text(&line, ix, r.y + 8.0, iw - mw - 12.0, 16.0, BODY, 600, col, Al::L);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plan(id: GUID, name: &str, lean: Lean) -> Plan { Plan { id, name: name.into(), lean, stock: false } }
    #[test]
    fn plan_in_use_always_has_a_button() {
        assert_eq!(slots(3, Some(1), 3), [0, 1, 2]);
        assert_eq!(slots(6, Some(4), 3), [0, 1, 4]);
        assert_eq!(slots(6, Some(2), 3), [0, 1, 2]);
        assert_eq!(slots(1, Some(0), 3), [0]);
        assert_eq!(slots(6, None, 3), [0, 1, 2]);
        assert!(slots(0, None, 3).is_empty());
    }
    #[test]
    fn own_plans_follow_windows_three() {
        let mut p = [plan(GUID::from_u128(9), "b", Lean::Saver), plan(HIGH, "High performance", Lean::High), plan(GUID::from_u128(8), "A", Lean::Saver), plan(BALANCED, "Balanced", Lean::Balanced), plan(SAVER, "Power saver", Lean::Saver)];
        sort(&mut p);
        assert_eq!(p.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Power saver", "Balanced", "High performance", "A", "b"]);
    }
    #[test]
    #[cfg(windows)]
    fn names_end_at_the_zero() {
        assert_eq!(wide(&[65, 0, 66, 0, 0, 0, 67, 0]), "AB");
        assert_eq!(wide(&[65]), "");
    }
    /// Reads this PC's real plans; it changes nothing.
    #[test]
    fn windows_lists_its_plans() {
        let p = read_plans();
        if p.is_empty() { return; } // a build server may have no power service
        assert!(p.iter().all(|p| !p.name.is_empty()));
        assert!(p.iter().any(|p| Some(p.id) == read_active()));
    }
}
