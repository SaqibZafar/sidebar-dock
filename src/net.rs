//! Web requests for the online widgets. Nothing here runs unless a widget the user turned on asks for it.
#[cfg(windows)]
use windows::core::*;
#[cfg(windows)]
use windows::Win32::Networking::WinHttp::*;
#[cfg(target_os = "macos")]
pub use crate::os::get_as;

/// The largest reply accepted, so a broken or hostile server can't fill memory.
pub const MAX: usize = 8 << 20;
/// How the program names itself to servers.
pub const AGENT: &str = concat!("SidebarDock/", env!("CARGO_PKG_VERSION"));

/// Fetches an http or https address and returns the reply body. Blocks, so call it from a worker thread
/// (`App::fetch` does that for widgets). `headers` are extra request headers, such as an API key.
pub fn get(url: &str, headers: &[(&str, &str)]) -> std::result::Result<Vec<u8>, String> { get_as(url, headers, AGENT) }
/// The same, naming the program differently: some services ask for contact details in the name.
#[cfg(windows)]
pub fn get_as(url: &str, headers: &[(&str, &str)], agent: &str) -> std::result::Result<Vec<u8>, String> {
    let fail = |what: &str| format!("{what} ({})", Error::from_win32().message());
    unsafe {
        let wide: Vec<u16> = url.encode_utf16().chain([0]).collect();
        let (mut host, mut path) = ([0u16; 256], vec![0u16; 4096]);
        let mut u = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, lpszHostName: PWSTR(host.as_mut_ptr()), dwHostNameLength: 256, lpszUrlPath: PWSTR(path.as_mut_ptr()), dwUrlPathLength: 4096, ..Default::default() };
        WinHttpCrackUrl(&wide[..wide.len() - 1], 0, &mut u).map_err(|_| "The address is not valid".to_string())?;
        let secure = u.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS;
        if !secure && u.nScheme != WINHTTP_INTERNET_SCHEME_HTTP { return Err("The address is not valid".into()); }
        let s = WinHttpOpen(&HSTRING::from(agent), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0);
        if s.is_null() { return Err(fail("Could not start a connection")); }
        let _ = WinHttpSetTimeouts(s, 8000, 8000, 10000, 15000);
        let c = WinHttpConnect(s, PCWSTR(host.as_ptr()), u.nPort, 0);
        let r = if c.is_null() { std::ptr::null_mut() } else { WinHttpOpenRequest(c, w!("GET"), PCWSTR(path.as_ptr()), None, None, std::ptr::null(), if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) }) };
        let out = (|| {
            if r.is_null() { return Err(fail("Could not reach the server")); }
            let extra: String = headers.iter().map(|(k, v)| format!("{k}: {v}\r\n")).collect();
            let extra: Vec<u16> = extra.encode_utf16().collect();
            WinHttpSendRequest(r, if extra.is_empty() { None } else { Some(&extra) }, None, 0, 0, 0).map_err(|_| fail("Could not reach the server"))?;
            WinHttpReceiveResponse(r, std::ptr::null_mut()).map_err(|_| fail("The server did not answer"))?;
            let (mut code, mut n) = (0u32, 4u32);
            let _ = WinHttpQueryHeaders(r, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut _ as _), &mut n, std::ptr::null_mut());
            let mut body = vec![];
            let began = std::time::Instant::now();
            loop {
                let mut buf = [0u8; 16384];
                let mut got = 0u32;
                WinHttpReadData(r, buf.as_mut_ptr() as _, buf.len() as u32, &mut got).map_err(|_| fail("The connection dropped"))?;
                if got == 0 { break; }
                body.extend_from_slice(&buf[..got as usize]);
                if body.len() > MAX { return Err("The reply was too large".into()); }
                // A server that trickles data must not hold a thread for ever.
                if began.elapsed().as_secs() > 60 { return Err("The server was too slow".into()); }
            }
            if !(200..300).contains(&code) { return Err(format!("The server answered with error {code}")); }
            Ok(body)
        })();
        for h in [r, c, s] { if !h.is_null() { let _ = WinHttpCloseHandle(h); } }
        out
    }
}
/// Makes text safe to put in an address: `q=New York` becomes `q=New%20York`.
pub fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn encodes_addresses() { assert_eq!(super::encode("New York/é"), "New%20York%2F%C3%A9"); }
    #[test]
    fn refuses_other_schemes() { assert!(super::get("file:///c:/windows/win.ini", &[]).is_err()); assert!(super::get("not an address", &[]).is_err()); }
}
/// Checks the services the widgets rely on are reachable. Not part of the normal test run: `cargo test live -- --ignored --nocapture`.
#[cfg(test)]
mod live {
    #[test]
    #[ignore]
    fn services_answer() {
        let met = concat!("SidebarDock/", env!("CARGO_PKG_VERSION"), " github.com/SaqibZafar/sidebar-dock");
        for (u, agent) in [
            ("https://api.open-meteo.com/v1/forecast?latitude=51.51&longitude=-0.13&current=temperature_2m", super::AGENT),
            ("https://api.met.no/weatherapi/locationforecast/2.0/compact?lat=51.51&lon=-0.13", met),
            ("https://api.frankfurter.dev/v1/latest?base=USD&symbols=EUR", super::AGENT),
            ("https://api.coingecko.com/api/v3/simple/price?ids=bitcoin&vs_currencies=usd", super::AGENT),
            ("https://fonts.googleapis.com/css2?family=Gulzar", "SidebarDock"),
        ] {
            let r = super::get_as(u, &[], agent);
            println!("{} {u}", match &r { Ok(b) => format!("OK {} bytes", b.len()), Err(e) => format!("ERR {e}") });
            assert!(r.is_ok(), "{u}");
        }
    }
}
