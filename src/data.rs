//! Cheap system readings. Nothing here spawns a process, uses WMI or needs administrator rights.
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::time::Instant;
use windows::core::*;
use windows::Wdk::Graphics::Direct3D::*;
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Performance::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;

pub const HIST: usize = 60;
pub type Hist = VecDeque<f32>;
fn hist() -> Hist { VecDeque::from(vec![0.0; HIST]) }
fn push(h: &mut Hist, v: f32) { h.pop_front(); h.push_back(v); }

#[link(name = "ntdll")]
extern "system" { fn NtQuerySystemInformation(class: u32, buf: *mut c_void, len: u32, ret: *mut u32) -> i32; }

#[derive(Clone)]
pub struct Group { pub name: String, pub pids: Vec<u32>, pub cpu: f32, pub mem: u64 }
pub struct Drive { pub letter: char, pub total: u64, pub free: u64, h: HANDLE, prev: Option<(i64, i64, Instant)>, pub r: f32, pub w: f32, pub rh: Hist, pub wh: Hist }
impl Drive { pub fn label(&self) -> String { format!("{}:", self.letter) } }
pub struct Gpu { adapter: u32, luid: LUID, nodes: u32, prev: Vec<i64>, at: Instant, pub load: f32, pub deg: u32 }

pub struct Data {
    pub cores: Vec<f32>, prev_cores: Vec<(i64, i64)>, pub cpu: f32, pub cpu_h: Hist, pub ghz: f32, base_mhz: f32, pub cpu_name: String,
    pdh: Option<(PDH_HQUERY, PDH_HCOUNTER)>,
    pub mem_pct: f32, pub mem_used: u64, pub mem_total: u64,
    pub gpu: Option<Gpu>,
    pub groups: Vec<Group>, prev_procs: HashMap<u32, (i64, i64)>, proc_at: Option<Instant>, buf: Vec<u64>, smooth: HashMap<String, f32>,
    pub by_mem: bool,
    pub down: f32, pub up: f32, pub dh: Hist, pub uh: Hist, pub sess: (u64, u64), net: Option<(u32, u64, u64, Instant)>, pub ip: String, pub online: bool,
    pub drives: Vec<Drive>, n: u64,
}

fn reg_cpu(value: PCWSTR, flags: REG_ROUTINE_FLAGS, out: &mut [u16]) -> u32 {
    let mut len = (out.len() * 2) as u32;
    unsafe { let _ = RegGetValueW(HKEY_LOCAL_MACHINE, w!("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0"), value, flags, None, Some(out.as_mut_ptr() as _), Some(&mut len)); }
    len
}
fn gpu_stats(luid: LUID, kind: D3DKMT_QUERYSTATISTICS_TYPE, node: u32) -> Option<Box<D3DKMT_QUERYSTATISTICS>> {
    let mut q = Box::new(D3DKMT_QUERYSTATISTICS { Type: kind, AdapterLuid: luid, ..Default::default() });
    q.Anonymous.QueryNode.NodeId = node;
    (unsafe { D3DKMTQueryStatistics(&mut *q as *mut _) } == STATUS_SUCCESS).then_some(q)
}
/// Same kernel interface Task Manager reads. Works for any vendor and loads no driver library.
pub fn init_gpu() -> Option<Gpu> {
    unsafe {
        let mut list = [D3DKMT_ADAPTERINFO::default(); 16];
        let mut e = D3DKMT_ENUMADAPTERS2 { NumAdapters: 16, pAdapters: list.as_mut_ptr() };
        if D3DKMTEnumAdapters2(&mut e) != STATUS_SUCCESS { return None; }
        // The real graphics card is the adapter that drives a screen and has the most engines; virtual and software adapters fail one of those.
        let (a, nodes) = list[..e.NumAdapters as usize].iter().filter_map(|a| gpu_stats(a.AdapterLuid, D3DKMT_QUERYSTATISTICS_ADAPTER, 0).map(|q| (*a, q.QueryResult.AdapterInformation.NodeCount))).max_by_key(|x| (x.0.NumOfSources > 0, x.1))?;
        (nodes > 1).then(|| Gpu { adapter: a.hAdapter, luid: a.AdapterLuid, nodes: nodes.min(64), prev: vec![], at: Instant::now(), load: 0.0, deg: 0 })
    }
}
impl Gpu {
    fn read(&mut self) {
        let now = Instant::now();
        let span = (now - self.at).as_secs_f32() * 1e7;
        let t: Vec<i64> = (0..self.nodes).map(|n| gpu_stats(self.luid, D3DKMT_QUERYSTATISTICS_NODE, n).map_or(0, |q| unsafe { q.QueryResult.NodeInformation.GlobalInformation.RunningTime })).collect();
        if self.prev.len() == t.len() && span > 0.0 { self.load = t.iter().zip(&self.prev).map(|(a, b)| (a - b).max(0) as f32 / span * 100.0).fold(0.0, f32::max).min(100.0); }
        self.prev = t; self.at = now;
        let mut p = D3DKMT_ADAPTER_PERFDATA::default();
        let mut q = D3DKMT_QUERYADAPTERINFO { hAdapter: self.adapter, Type: KMTQAITYPE_ADAPTERPERFDATA, pPrivateDriverData: &mut p as *mut _ as _, PrivateDriverDataSize: size_of_val(&p) as u32 };
        self.deg = if unsafe { D3DKMTQueryAdapterInfo(&mut q) } == STATUS_SUCCESS { p.Temperature / 10 } else { 0 };
    }
}

impl Data {
    pub fn new(want_gpu: bool) -> Self {
        let mut name = [0u16; 128];
        reg_cpu(w!("ProcessorNameString"), RRF_RT_REG_SZ, &mut name);
        let s = String::from_utf16_lossy(&name);
        let s = s.trim_end_matches('\0').replace("AMD ", "").replace("Intel(R) ", "").replace("Core(TM) ", "").replace("(R)", "");
        let cpu_name = s.split(" @").next().unwrap_or("").split(" with").next().unwrap_or("").split_whitespace().take_while(|w| !w.ends_with("-Core")).collect::<Vec<_>>().join(" ");
        let mut mhz = [0u16; 2];
        reg_cpu(w!("~MHz"), RRF_RT_REG_DWORD, &mut mhz);
        let pdh = unsafe {
            let (mut q, mut c) = (PDH_HQUERY::default(), PDH_HCOUNTER::default());
            if PdhOpenQueryW(None, 0, &mut q) == 0 && PdhAddEnglishCounterW(q, w!("\\Processor Information(_Total)\\% Processor Performance"), 0, &mut c) == 0 { PdhCollectQueryData(q); Some((q, c)) } else { None }
        };
        let mut d = Data {
            cores: vec![], prev_cores: vec![], cpu: 0.0, cpu_h: hist(), ghz: 0.0, base_mhz: (mhz[0] as u32 | (mhz[1] as u32) << 16) as f32, cpu_name, pdh,
            mem_pct: 0.0, mem_used: 0, mem_total: 1, gpu: if want_gpu { init_gpu() } else { None },
            groups: vec![], prev_procs: HashMap::new(), proc_at: None, buf: vec![0; 64 * 1024], smooth: HashMap::new(), by_mem: true,
            down: 0.0, up: 0.0, dh: hist(), uh: hist(), sess: (0, 0), net: None, ip: String::new(), online: false, drives: vec![], n: 0,
        };
        d.find_drives();
        d
    }
    fn find_drives(&mut self) {
        let mask = unsafe { GetLogicalDrives() };
        let found: Vec<char> = (0..26u8).filter(|i| mask >> i & 1 == 1).map(|i| (b'A' + i) as char)
            .filter(|c| unsafe { GetDriveTypeW(&HSTRING::from(format!("{c}:\\"))) } == 3).collect();
        self.drives.retain(|d| { let keep = found.contains(&d.letter); if !keep { unsafe { let _ = CloseHandle(d.h); } } keep });
        for c in found {
            if self.drives.iter().any(|d| d.letter == c) { continue; }
            let h = unsafe { CreateFileW(&HSTRING::from(format!("\\\\.\\{c}:")), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) }.unwrap_or(INVALID_HANDLE_VALUE);
            self.drives.push(Drive { letter: c, total: 0, free: 0, h, prev: None, r: 0.0, w: 0.0, rh: hist(), wh: hist() });
        }
        self.drives.sort_by_key(|d| d.letter);
        for d in &mut self.drives {
            let (mut t, mut f) = (0, 0);
            unsafe { let _ = GetDiskFreeSpaceExW(&HSTRING::from(format!("{}:\\", d.letter)), None, Some(&mut t), Some(&mut f)); }
            d.total = t; d.free = f;
        }
    }
    /// Once a second. Slower-moving readings run on every second or sixtieth call.
    pub fn tick(&mut self, hold_order: bool, want_procs: bool) {
        self.read_cpu();
        self.read_net();
        self.read_drives();
        if self.n % 2 == 0 {
            let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
            unsafe { let _ = GlobalMemoryStatusEx(&mut m); }
            self.mem_total = m.ullTotalPhys.max(1); self.mem_used = m.ullTotalPhys - m.ullAvailPhys;
            self.mem_pct = self.mem_used as f32 / self.mem_total as f32 * 100.0;
            if want_procs { self.read_procs(hold_order); }
            if let Some(g) = &mut self.gpu { g.read(); }
        }
        if self.n % 60 == 59 { self.find_drives(); }
        self.n += 1;
    }
    fn read_cpu(&mut self) {
        let mut b = [[0i64; 6]; 256];
        let mut ret = 0;
        if unsafe { NtQuerySystemInformation(8, b.as_mut_ptr() as _, size_of_val(&b) as u32, &mut ret) } != 0 { return; }
        let now: Vec<(i64, i64)> = b[..ret as usize / 48].iter().map(|c| (c[0], c[1] + c[2])).collect(); // kernel time includes idle
        if self.prev_cores.len() == now.len() {
            self.cores = now.iter().zip(&self.prev_cores).map(|(a, b)| { let t = (a.1 - b.1) as f32; if t <= 0.0 { 0.0 } else { ((1.0 - (a.0 - b.0) as f32 / t) * 100.0).clamp(0.0, 100.0) } }).collect();
            self.cpu = self.cores.iter().sum::<f32>() / self.cores.len().max(1) as f32;
            push(&mut self.cpu_h, self.cpu);
        } else { self.cores = vec![0.0; now.len()]; }
        self.prev_cores = now;
        self.ghz = self.base_mhz / 1000.0;
        if let Some((q, c)) = self.pdh { unsafe {
            let mut v = PDH_FMT_COUNTERVALUE::default();
            if PdhCollectQueryData(q) == 0 && PdhGetFormattedCounterValue(c, PDH_FMT_DOUBLE, None, &mut v) == 0 { self.ghz *= v.Anonymous.doubleValue as f32 / 100.0; }
        } }
    }
    fn read_net(&mut self) {
        unsafe {
            let mut idx = 0;
            let ok = GetBestInterface(u32::from_ne_bytes([8, 8, 8, 8]), &mut idx) == 0;
            self.online = ok;
            let now = Instant::now();
            let (mut d, mut u) = (0.0, 0.0);
            if ok {
                let mut r = MIB_IF_ROW2 { InterfaceIndex: idx, ..Default::default() };
                if GetIfEntry2(&mut r) == NO_ERROR {
                    match self.net {
                        Some((i, a, b, t)) if i == idx => {
                            let s = (now - t).as_secs_f32().max(0.05);
                            let (x, y) = (r.InOctets.saturating_sub(a), r.OutOctets.saturating_sub(b));
                            self.sess.0 += x; self.sess.1 += y; d = x as f32 / s; u = y as f32 / s;
                        }
                        _ => self.ip.clear(),
                    }
                    self.net = Some((idx, r.InOctets, r.OutOctets, now));
                }
            } else { self.net = None; self.ip.clear(); }
            // Connecting a UDP socket sends nothing; it only asks Windows which local address it would use.
            if ok && (self.ip.is_empty() || self.n % 60 == 0) {
                self.ip = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|s| { s.connect("8.8.8.8:80")?; s.local_addr() }).map(|a| a.ip().to_string()).unwrap_or_default();
            }
            self.down = d; self.up = u; push(&mut self.dh, d); push(&mut self.uh, u);
        }
    }
    fn read_drives(&mut self) {
        for d in &mut self.drives {
            let mut p = [0i64; 16]; let mut ret = 0; // DISK_PERFORMANCE
            let ok = d.h != INVALID_HANDLE_VALUE && unsafe { DeviceIoControl(d.h, 0x70020, None, 0, Some(p.as_mut_ptr() as _), 128, Some(&mut ret), None) }.is_ok();
            let now = Instant::now();
            if ok {
                if let Some((a, b, t)) = d.prev { let s = (now - t).as_secs_f32().max(0.05); d.r = (p[0] - a).max(0) as f32 / s; d.w = (p[1] - b).max(0) as f32 / s; }
                d.prev = Some((p[0], p[1], now));
            }
            push(&mut d.rh, d.r); push(&mut d.wh, d.w);
        }
    }
    pub fn read_procs(&mut self, hold_order: bool) {
        let mut ret = 0;
        loop {
            let len = (self.buf.len() * 8) as u32;
            let st = unsafe { NtQuerySystemInformation(5, self.buf.as_mut_ptr() as _, len, &mut ret) };
            if st == 0 { break; }
            if st as u32 != 0xC0000004 { return; }
            self.buf.resize(ret as usize / 8 + 16 * 1024, 0);
        }
        let now = Instant::now();
        let span = self.proc_at.map(|t| (now - t).as_secs_f32()).unwrap_or(0.0);
        let cap = span * 1e7 * self.cores.len().max(1) as f32;
        let mut next = HashMap::with_capacity(self.prev_procs.len() + 16);
        let mut g: HashMap<String, Group> = HashMap::new();
        let base = self.buf.as_ptr() as *const u8;
        let mut off = 0usize;
        unsafe { loop {
            let p = base.add(off);
            let i = |o: usize| *(p.add(o) as *const i64);
            let pid = i(80) as u32;
            if pid != 0 {
                let (mem, made, time) = (i(8) as u64, i(32), i(40) + i(48));
                let n = *(p.add(56) as *const u16) as usize / 2;
                let s = *(p.add(64) as *const *const u16);
                let name = if n == 0 || s.is_null() { "System".into() } else { String::from_utf16_lossy(std::slice::from_raw_parts(s, n)) };
                let d = match self.prev_procs.get(&pid) { Some(&(m, t)) if m == made && cap > 0.0 => (time - t).max(0) as f32 / cap * 100.0, _ => 0.0 };
                next.insert(pid, (made, time));
                let e = g.entry(name.to_lowercase()).or_insert_with(|| Group { name, pids: vec![], cpu: 0.0, mem: 0 });
                e.pids.push(pid); e.cpu += d; e.mem += mem;
            }
            let n = *(p as *const u32) as usize;
            if n == 0 { break; }
            off += n;
        } }
        self.prev_procs = next; self.proc_at = Some(now);
        // Light smoothing keeps the list from jumping around.
        let mut sm = HashMap::with_capacity(g.len());
        for (k, v) in &mut g { v.cpu = self.smooth.get(k).map_or(v.cpu, |o| o * 0.5 + v.cpu * 0.5); sm.insert(k.clone(), v.cpu); }
        self.smooth = sm;
        let old: HashMap<String, usize> = if hold_order { self.groups.iter().enumerate().map(|(i, x)| (x.name.to_lowercase(), i)).collect() } else { HashMap::new() };
        self.groups = g.into_values().collect();
        self.sort();
        if hold_order { self.groups.sort_by_key(|x| old.get(&x.name.to_lowercase()).copied().unwrap_or(usize::MAX)); }
    }
    pub fn sort(&mut self) {
        if self.by_mem { self.groups.sort_by(|a, b| b.mem.cmp(&a.mem)); } else { self.groups.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.mem.cmp(&a.mem))); }
    }
    /// Ends every process with this name. Re-reads the list first so a recycled process id is never hit.
    pub fn end(&mut self, name: &str) -> std::result::Result<(), String> {
        self.read_procs(true);
        if protected(name) { return Err("Windows needs this process".into()); }
        let Some(g) = self.groups.iter().find(|g| g.name.eq_ignore_ascii_case(name)) else { return Ok(()) };
        let mut denied = 0;
        for &pid in &g.pids { unsafe {
            match OpenProcess(PROCESS_TERMINATE, false, pid) {
                Ok(h) => { if TerminateProcess(h, 1).is_err() && WaitForSingleObject(h, 0) != WAIT_OBJECT_0 { denied += 1; } let _ = CloseHandle(h); }
                Err(e) => if e.code() != ERROR_INVALID_PARAMETER.to_hresult() { denied += 1 },
            }
        } }
        if denied > 0 { Err("Needs administrator rights".into()) } else { Ok(()) }
    }
}
/// Ending any of these crashes or logs out Windows, so they never get an End button.
pub fn protected(name: &str) -> bool {
    const P: [&str; 21] = ["system", "registry", "secure system", "memory compression", "memcompression", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "services.exe",
        "lsass.exe", "lsaiso.exe", "svchost.exe", "dwm.exe", "fontdrvhost.exe", "sihost.exe", "explorer.exe", "vmmem", "conhost.exe", "sidebardock.exe", "gads.exe"];
    P.contains(&name.to_lowercase().as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ends_only_the_named_process() {
        let exe = std::env::temp_dir().join("dock-end-test.exe");
        std::fs::copy("C:/Windows/System32/ping.exe", &exe).unwrap();
        let mut c = std::process::Command::new(&exe).args(["-n", "60", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let mut d = Data::new(false);
        d.read_procs(false);
        assert!(d.groups.iter().any(|g| g.name == "dock-end-test.exe"));
        let others = d.groups.len();
        d.end("dock-end-test.exe").unwrap();
        c.wait().unwrap();
        d.read_procs(false);
        assert!(!d.groups.iter().any(|g| g.name == "dock-end-test.exe"));
        assert!(d.groups.len() + 5 > others);
        assert!(d.end("csrss.exe").is_err());
        let _ = std::fs::remove_file(exe);
    }
}
