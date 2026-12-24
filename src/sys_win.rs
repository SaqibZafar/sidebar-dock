//! The Windows half of `sys`: theme, region, location, install/uninstall, app names and icons, public IP lookup.
use std::path::PathBuf;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn local() -> PathBuf { PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into())) }
/// True when Windows is set to a light theme for apps.
pub fn windows_light() -> bool {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) == ERROR_SUCCESS && v == 1 }
}
/// True when a Windows contrast theme is on.
pub fn windows_contrast() -> bool {
    use windows::Win32::UI::Accessibility::{HIGHCONTRASTW, HCF_HIGHCONTRASTON};
    let mut h = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, h.cbSize, Some(&mut h as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).is_ok() && h.dwFlags.contains(HCF_HIGHCONTRASTON) }
}
/// Two-letter country from the Windows region setting, such as "PK".
pub fn country() -> String {
    let mut b = [0u16; 16];
    let n = unsafe { windows::Win32::Globalization::GetUserDefaultGeoName(&mut b) };
    String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize])
}

/// The PC's position from Windows location services. Runs on a worker thread; nothing is sent anywhere by this program.
pub fn locate() -> std::result::Result<(f64, f64), String> {
    use windows::Devices::Geolocation::*;
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let r = (|| -> Result<std::result::Result<(f64, f64), String>> {
        if Geolocator::RequestAccessAsync()?.get()? != GeolocationAccessStatus::Allowed {
            return Ok(Err("Location is off for this app in Windows.".into()));
        }
        let g = Geolocator::new()?;
        // A position up to an hour old is fine for prayer times; give up after 30 seconds.
        let p = g.GetGeopositionAsyncWithAgeAndTimeout(windows::Foundation::TimeSpan { Duration: 36_000_000_000 }, windows::Foundation::TimeSpan { Duration: 300_000_000 })?.get()?;
        let b = p.Coordinate()?.Point()?.Position()?;
        Ok(Ok((b.Latitude, b.Longitude)))
    })();
    r.unwrap_or_else(|_| Err("Windows could not find this PC's location.".into()))
}

// ---- install ----
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const UNINST: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\SidebarDock");
fn install_dir() -> PathBuf { local().join("Programs").join("SidebarDock") }
fn installed_exe() -> PathBuf { install_dir().join("SidebarDock.exe") }
fn start_menu() -> PathBuf { PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Microsoft\\Windows\\Start Menu\\Programs") }
fn link() -> PathBuf { start_menu().join("Sidebar Dock.lnk") }
/// True when running from the Microsoft Store package. Windows then handles installing, updating and removing it.
pub fn packaged() -> bool {
    let mut n = 0u32;
    unsafe { windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName(&mut n, None) != APPMODEL_ERROR_NO_PACKAGE }
}
pub fn is_installed() -> bool { packaged() || std::env::current_exe().is_ok_and(|p| p.to_string_lossy().eq_ignore_ascii_case(&installed_exe().to_string_lossy())) }
fn put(key: PCWSTR, name: PCWSTR, v: &str) -> WIN32_ERROR { let h = HSTRING::from(v); unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ.0, Some(h.as_ptr() as _), (h.len() as u32 + 1) * 2) } }
/// The Store package starts at sign-in through its manifest's startup task; the plain program through the Run key.
fn startup_task() -> Option<windows::ApplicationModel::StartupTask> {
    windows::ApplicationModel::StartupTask::GetAsync(&HSTRING::from("SidebarDockStartup")).ok()?.get().ok()
}
pub fn autostart() -> bool {
    use windows::ApplicationModel::StartupTaskState as S;
    if packaged() { return startup_task().and_then(|t| t.State().ok()).is_some_and(|s| s == S::Enabled || s == S::EnabledByPolicy); }
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("SidebarDock"), RRF_RT_REG_SZ, None, None, None) == ERROR_SUCCESS }
}
pub fn set_autostart(on: bool) {
    if packaged() {
        if let Some(t) = startup_task() { if on { let _ = t.RequestEnableAsync().and_then(|a| a.get()); } else { let _ = t.Disable(); } }
        return;
    }
    if on { let _ = put(RUN, w!("SidebarDock"), &format!("\"{}\"", installed_exe().display())); } else { unsafe { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("SidebarDock")); } }
}
/// Removes an install made under the old name, Gads: its sign-in entry, uninstall entry, shortcut and files.
pub fn remove_old() {
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Gads"));
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Gads"));
    }
    let _ = std::fs::remove_file(start_menu().join("Gads.lnk"));
    let old = local().join("Programs").join("Gads");
    let _ = std::fs::remove_file(old.join("Gads.exe"));
    let _ = std::fs::remove_dir(&old);
}
pub fn had_old() -> bool { local().join("Programs").join("Gads").join("Gads.exe").exists() }
/// Per-user install: no administrator prompt. Returns the installed program's path.
pub fn install() -> std::result::Result<PathBuf, String> {
    let to = installed_exe();
    std::fs::create_dir_all(install_dir()).map_err(|e| e.to_string())?;
    std::fs::copy(std::env::current_exe().map_err(|e| e.to_string())?, &to).map_err(|e| format!("Could not copy Sidebar Dock: {e}"))?;
    remove_old();
    set_autostart(true);
    let q = format!("\"{}\"", to.display());
    for (k, v) in [(w!("DisplayName"), "Sidebar Dock".to_string()), (w!("DisplayVersion"), env!("CARGO_PKG_VERSION").into()), (w!("Publisher"), "Saqib Zafar".into()), (w!("DisplayIcon"), q.clone()), (w!("UninstallString"), format!("{q} --uninstall"))] { let _ = put(UNINST, k, &v); }
    unsafe {
        let r: Result<()> = (|| {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            l.SetPath(&HSTRING::from(to.as_os_str()))?;
            l.cast::<IPersistFile>()?.Save(&HSTRING::from(link().as_os_str()), true)
        })();
        r.map_err(|e| format!("Installed, but no Start menu entry: {e}"))?;
    }
    Ok(to)
}
/// Keeps the version in Windows' list of apps right when the installed program was replaced by a newer one.
pub fn refresh_version() {
    if !packaged() && is_installed() { let _ = put(UNINST, w!("DisplayVersion"), env!("CARGO_PKG_VERSION")); }
}
pub fn uninstall() {
    set_autostart(false);
    unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, UNINST); }
    let _ = std::fs::remove_file(link());
    // Settings are kept on purpose, so a reinstall restores them. "Reset settings" in the dock removes them.
    // A running program can't delete itself, so a hidden command removes just these two paths after we exit.
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("cmd").raw_arg(format!("/c ping -n 3 127.0.0.1 >nul & del \"{}\" & rmdir \"{}\"", installed_exe().display(), install_dir().display())).creation_flags(0x08000000).current_dir(std::env::temp_dir()).spawn();
}

// ---- app names and icons ----
pub fn describe(pid: u32, fallback: &str, px: i32) -> (String, Option<Vec<u8>>) {
    if fallback.eq_ignore_ascii_case("svchost.exe") { return ("Windows services".into(), None); }
    let plain = fallback.strip_suffix(".exe").unwrap_or(fallback).to_string();
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return (plain, None) };
        let mut b = [0u16; 1024]; let mut n = 1024;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(h);
        if !ok { return (plain, None); }
        let path = HSTRING::from_wide(&b[..n as usize]);
        (file_desc(&path).unwrap_or(plain), file_icon(&path, px))
    }
}
unsafe fn file_desc(path: &HSTRING) -> Option<String> {
    let n = GetFileVersionInfoSizeW(path, None);
    if n == 0 { return None; }
    let mut b = vec![0u8; n as usize];
    GetFileVersionInfoW(path, None, n, b.as_mut_ptr() as _).ok()?;
    let (mut p, mut l) = (std::ptr::null_mut(), 0u32);
    if !VerQueryValueW(b.as_ptr() as _, w!("\\VarFileInfo\\Translation"), &mut p, &mut l).as_bool() || l < 4 { return None; }
    let t = *(p as *const [u16; 2]);
    let key = HSTRING::from(format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", t[0], t[1]));
    if !VerQueryValueW(b.as_ptr() as _, &key, &mut p, &mut l).as_bool() || l < 2 { return None; }
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p as *const u16, l as usize));
    let s = s.split('\0').next().unwrap_or("").trim().to_string();
    (!s.is_empty()).then_some(s)
}
unsafe fn file_icon(path: &HSTRING, px: i32) -> Option<Vec<u8>> {
    let mut i = SHFILEINFOW::default();
    let size = if px > 16 { SHGFI_LARGEICON } else { SHGFI_SMALLICON };
    if SHGetFileInfoW(path, FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut i), size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | size) == 0 { return None; }
    let dc = CreateCompatibleDC(None);
    let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: px, biHeight: -px, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut bits = std::ptr::null_mut();
    let out = CreateDIBSection(None, &bi, DIB_RGB_COLORS, &mut bits, None, 0).ok().map(|b| {
        let o = SelectObject(dc, b.into());
        let _ = DrawIconEx(dc, 0, 0, i.hIcon, px, px, 0, None, DI_NORMAL);
        let _ = GdiFlush();
        let v = std::slice::from_raw_parts(bits as *const u8, (px * px * 4) as usize).to_vec();
        SelectObject(dc, o); let _ = DeleteObject(b.into()); v
    });
    let _ = DeleteDC(dc); let _ = DestroyIcon(i.hIcon);
    out
}

/// Only runs when the user clicks "Public IP".
pub fn public_ip() -> Option<String> {
    unsafe {
        let s = WinHttpOpen(w!("SidebarDock"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0);
        if s.is_null() { return None; }
        let _ = WinHttpSetTimeouts(s, 5000, 5000, 5000, 5000);
        let c = WinHttpConnect(s, w!("api.ipify.org"), 443, 0);
        let r = WinHttpOpenRequest(c, w!("GET"), w!("/"), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE);
        let mut b = [0u8; 64]; let mut n = 0;
        let ok = WinHttpSendRequest(r, None, None, 0, 0, 0).is_ok() && WinHttpReceiveResponse(r, std::ptr::null_mut()).is_ok() && WinHttpReadData(r, b.as_mut_ptr() as _, 64, &mut n).is_ok();
        for h in [r, c, s] { if !h.is_null() { let _ = WinHttpCloseHandle(h); } }
        let t = std::str::from_utf8(&b[..n as usize]).ok()?.trim().to_string();
        (ok && t.parse::<std::net::IpAddr>().is_ok()).then_some(t)
    }
}
