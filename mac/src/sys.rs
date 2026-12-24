//! The macOS half of `sys`: theme, region, install/uninstall, app names and icons, public IP lookup.
use crate::os::*;
use objc2::{class, msg_send};
use std::path::PathBuf;

pub use crate::os::{country, language};
fn home() -> PathBuf { PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| ".".into())) }

/// True when the Mac is in light mode.
pub fn windows_light() -> bool {
    pool(|| unsafe {
        let d: Id = msg_send![class!(NSUserDefaults), standardUserDefaults];
        let k = ns("AppleInterfaceStyle");
        let s: Id = msg_send![d, stringForKey: k.id()];
        !string(s).eq_ignore_ascii_case("dark")
    })
}
/// True when "Increase contrast" is on.
pub fn windows_contrast() -> bool {
    pool(|| unsafe { let w: Id = msg_send![class!(NSWorkspace), sharedWorkspace]; msg_send![w, accessibilityDisplayShouldIncreaseContrast] })
}

// ---- install ----
pub const LABEL: &str = "io.github.saqibzafar.sidebardock";
fn installed_app() -> PathBuf { home().join("Applications").join("Sidebar Dock.app") }
fn agent() -> PathBuf { home().join("Library/LaunchAgents").join(format!("{LABEL}.plist")) }
/// The app folder this program runs from; None when it runs as a bare program.
pub fn bundle() -> Option<PathBuf> {
    let p = std::env::current_exe().ok()?;
    p.ancestors().find(|a| a.extension().is_some_and(|e| e == "app")).map(PathBuf::from)
}
pub fn packaged() -> bool { false }
/// True when running from a place apps are kept: the user's Applications folder or the Mac's.
pub fn is_installed() -> bool { bundle().is_some_and(|b| b == installed_app() || b.starts_with("/Applications")) }
pub fn autostart() -> bool { agent().exists() }
/// A launch agent: macOS starts the dock when the user signs in, without an administrator.
pub fn set_autostart(on: bool) {
    if !on { let _ = std::fs::remove_file(agent()); return; }
    let app = if is_installed() { bundle().unwrap_or_else(installed_app) } else { installed_app() };
    let exe = app.join("Contents/MacOS/SidebarDock").display().to_string().replace('&', "&amp;").replace('<', "&lt;");
    let text = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n\
        <key>Label</key><string>{LABEL}</string>\n<key>ProgramArguments</key><array><string>{exe}</string></array>\n<key>RunAtLoad</key><true/>\n<key>ProcessType</key><string>Interactive</string>\n\
        <key>LimitLoadToSessionType</key><string>Aqua</string>\n<key>AssociatedBundleIdentifiers</key><string>{LABEL}</string>\n</dict></plist>\n");
    if let Some(d) = agent().parent() { let _ = std::fs::create_dir_all(d); }
    let _ = std::fs::write(agent(), text);
}
/// Copies the app to the user's own Applications folder (no administrator needed) and makes it start at sign-in.
/// Returns the installed app's path.
pub fn install() -> Result<PathBuf, String> {
    let from = bundle().ok_or("Could not copy Sidebar Dock: it is not running as an app")?;
    let to = installed_app();
    let fail = |e: String| format!("Could not copy Sidebar Dock: {e}");
    if from != to {
        std::fs::create_dir_all(home().join("Applications")).map_err(|e| fail(e.to_string()))?;
        // Copied beside the old one and swapped in, so a copy that fails halfway leaves the old version whole. The
        // "downloaded from the internet" mark is left behind: the user has already allowed this very app to run.
        let new = to.with_extension("app.new");
        let _ = std::fs::remove_dir_all(&new);
        run("/usr/bin/ditto", &["--noqtn", &from.to_string_lossy(), &new.to_string_lossy()]).map_err(fail)?;
        if to.exists() { std::fs::remove_dir_all(&to).map_err(|e| fail(e.to_string()))?; }
        std::fs::rename(&new, &to).map_err(|e| fail(e.to_string()))?;
    }
    set_autostart(true);
    Ok(to)
}
/// Settings are kept on purpose, so a reinstall restores them. "Reset settings" in the dock removes them.
pub fn uninstall() {
    set_autostart(false);
    let app = installed_app();
    if app.exists() { let _ = std::fs::remove_dir_all(app); }
}

// ---- app names and icons ----
/// The name to show for a process. Its app's icon follows a moment later, as mail to the dock: macOS' icon service can
/// take long to answer, above all just after the Mac has started, and the dock must not wait for it.
pub fn describe(pid: u32, fallback: &str, px: i32) -> (String, Option<Vec<u8>>) {
    use std::sync::mpsc::{channel, Sender};
    use std::sync::OnceLock;
    static ASK: OnceLock<Sender<(String, String, i32)>> = OnceLock::new();
    let path = crate::data::path_of(pid);
    if let Some(app) = crate::data::name_of(&path).1 {
        let ask = ASK.get_or_init(|| {
            let (tx, rx) = channel::<(String, String, i32)>();
            std::thread::spawn(move || for (name, app, px) in rx { if let Some(i) = crate::gfx::file_icon(&app, px) { crate::post_icon(name, i, px); } });
            tx
        });
        let _ = ask.send((fallback.to_string(), app.to_string(), px));
    }
    (fallback.to_string(), None)
}

/// Only runs when the user clicks "Public IP".
pub fn public_ip() -> Option<String> {
    let b = crate::net::get("https://api.ipify.org/", &[]).ok()?;
    let t = std::str::from_utf8(&b).ok()?.trim().to_string();
    t.parse::<std::net::IpAddr>().is_ok().then_some(t)
}
