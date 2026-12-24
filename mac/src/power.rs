//! Power modes on a Mac. macOS offers Low Power on most portables and High Power on a few; everything else is
//! Automatic. Which ones this Mac has comes from `pmset -g cap`.
use super::{Lean, Plan, CREATE, MODE};
use crate::os;
use std::sync::OnceLock;

/// The mode's number in `pmset`: 0 automatic, 1 low, 2 high.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GUID(u128);
impl GUID { pub const fn from_u128(n: u128) -> GUID { GUID(n) } }
pub const BALANCED: GUID = GUID(0);
pub const SAVER: GUID = GUID(1);
pub const HIGH: GUID = GUID(2);

/// Does this Mac have (Low Power, High Power)?
fn has() -> (bool, bool) {
    static H: OnceLock<(bool, bool)> = OnceLock::new();
    *H.get_or_init(|| capable(&os::run("/usr/bin/pmset", &["-g", "cap"]).unwrap_or_default()))
}
fn capable(cap: &str) -> (bool, bool) {
    let line = |k: &str| cap.lines().any(|l| l.split_whitespace().next() == Some(k));
    (line("lowpowermode") || line("powermode"), line("highpowermode"))
}
pub fn read_plans() -> Vec<Plan> {
    let (low, high) = has();
    let plan = |id, name: &str, lean| Plan { id, name: name.into(), lean, stock: true };
    let mut v = vec![];
    if low { v.push(plan(SAVER, "Power saver", Lean::Saver)); }
    v.push(plan(BALANCED, "Balanced", Lean::Balanced));
    if high { v.push(plan(HIGH, "High performance", Lean::High)); }
    v
}
pub fn read_active() -> Option<GUID> {
    if os::low_power() { return Some(SAVER); }
    if !has().1 { return Some(BALANCED); }
    let s = os::run("/usr/bin/pmset", &["-g"]).unwrap_or_default();
    let on = |k: &str, v: &str| s.lines().any(|l| { let mut w = l.split_whitespace(); w.next() == Some(k) && w.next() == Some(v) });
    Some(if on("powermode", "2") || on("highpowermode", "1") { HIGH } else { BALANCED })
}
/// macOS lets only an administrator change the mode, so it asks for the password itself, in its own window. The dock
/// never sees it.
pub fn set_active(id: &GUID) -> Result<Vec<u8>, String> {
    let args = match (*id, has().1) { (HIGH, _) => "powermode 2", (SAVER, true) => "powermode 1", (_, true) => "powermode 0", (SAVER, _) => "lowpowermode 1", _ => "lowpowermode 0" };
    os::run("/usr/bin/osascript", &["-e", &format!("do shell script \"/usr/bin/pmset -a {args}\" with administrator privileges")]).map(|_| vec![])
}
/// The Battery page of System Settings, where macOS keeps these modes.
pub fn control(code: u32) {
    let _ = (code == CREATE, code == MODE);
    os::open_url("x-apple.systempreferences:com.apple.preference.battery");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_what_the_mac_can_do() {
        assert_eq!(capable("Capabilities for AC Power:\n displaysleep\n lowpowermode\n sleep\n"), (true, false));
        assert_eq!(capable("Capabilities for AC Power:\n displaysleep\n highpowermode\n lowpowermode\n"), (true, true));
        assert_eq!(capable("Capabilities for AC Power:\n displaysleep\n"), (false, false));
        assert!(read_plans().iter().any(|p| Some(p.id) == read_active()));
    }
}
