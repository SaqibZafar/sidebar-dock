//! Cheap system readings, straight from the kernel and IOKit. Nothing here starts a program or needs an administrator.
//! It offers the same readings as the Windows version (src/data.rs).
use crate::os::*;
use std::collections::{HashMap, VecDeque};
use std::ffi::{c_char, CStr, CString};
use std::time::Instant;

pub const HIST: usize = 60;
pub type Hist = VecDeque<f32>;
fn hist() -> Hist { VecDeque::from(vec![0.0; HIST]) }
fn push(h: &mut Hist, v: f32) { h.pop_front(); h.push_back(v); }

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOServiceMatching(name: *const c_char) -> Ref;
    fn IOBSDNameMatching(port: u32, opt: u32, name: *const c_char) -> Ref;
    fn IOServiceGetMatchingService(port: u32, m: Ref) -> u32;
    fn IOServiceGetMatchingServices(port: u32, m: Ref, it: *mut u32) -> i32;
    fn IOIteratorNext(it: u32) -> u32;
    fn IOObjectRelease(o: u32) -> i32;
    fn IORegistryEntryCreateCFProperty(e: u32, key: Ref, a: Ref, opt: u32) -> Ref;
    fn IORegistryEntryGetParentEntry(e: u32, plane: *const c_char, p: *mut u32) -> i32;
}
extern "C" {
    fn mach_host_self() -> u32;
    fn mach_timebase_info(tb: *mut u32) -> i32;
    static mach_task_self_: u32;
    fn vm_deallocate(task: u32, at: usize, n: usize) -> i32;
    fn host_processor_info(host: u32, kind: i32, cpus: *mut u32, info: *mut *mut i32, n: *mut u32) -> i32;
    fn host_statistics64(host: u32, kind: i32, info: *mut i32, n: *mut u32) -> i32;
}

#[derive(Clone)]
pub struct Group { pub name: String, pub pids: Vec<u32>, pub cpu: f32, pub mem: u64 }
pub struct Drive { pub name: String, path: String, pub total: u64, pub free: u64, io: u32, prev: Option<(i64, i64, Instant)>, pub r: f32, pub w: f32, pub rh: Hist, pub wh: Hist }
impl Drive { pub fn label(&self) -> String { self.name.clone() } }
impl Drop for Drive { fn drop(&mut self) { if self.io != 0 { unsafe { IOObjectRelease(self.io); } } } }
pub struct Gpu { io: u32, pub load: f32, pub deg: u32 }
impl Drop for Gpu { fn drop(&mut self) { unsafe { IOObjectRelease(self.io); } } }

pub struct Data {
    pub cores: Vec<f32>, prev_cores: Vec<(u32, u32)>, pub cpu: f32, pub cpu_h: Hist, pub ghz: f32, pub cpu_name: String, host: u32,
    pub mem_pct: f32, pub mem_used: u64, pub mem_total: u64,
    pub gpu: Option<Gpu>,
    pub groups: Vec<Group>, prev_procs: HashMap<u32, (u64, u64)>, names: HashMap<(u32, u64), String>, proc_at: Option<Instant>, smooth: HashMap<String, f32>, tick_ns: f64,
    pub by_mem: bool,
    pub down: f32, pub up: f32, pub dh: Hist, pub uh: Hist, pub sess: (u64, u64), net: Option<(String, u32, u32, Instant)>, pub ip: String, pub online: bool,
    pub drives: Vec<Drive>, n: u64,
}

fn sysctl(name: &str) -> Vec<u8> {
    let c = CString::new(name).unwrap();
    let mut n = 0usize;
    unsafe {
        if libc::sysctlbyname(c.as_ptr(), std::ptr::null_mut(), &mut n, std::ptr::null_mut(), 0) != 0 { return vec![]; }
        let mut b = vec![0u8; n];
        if libc::sysctlbyname(c.as_ptr(), b.as_mut_ptr() as _, &mut n, std::ptr::null_mut(), 0) != 0 { return vec![]; }
        b.truncate(n);
        b
    }
}
fn sysctl_u64(name: &str) -> u64 { let b = sysctl(name); match b.len() { 8 => u64::from_ne_bytes(b[..8].try_into().unwrap()), 4 => u32::from_ne_bytes(b[..4].try_into().unwrap()) as u64, _ => 0 } }
fn sysctl_text(name: &str) -> String { let b = sysctl(name); String::from_utf8_lossy(b.split(|&c| c == 0).next().unwrap_or(&[])).trim().to_string() }

fn property(io: u32, key: &str) -> Option<Cf> { unsafe { Cf::own(IORegistryEntryCreateCFProperty(io, Cf::str(key).0, std::ptr::null(), 0)) } }
/// The graphics card's driver reports its own load. With two cards, the busier one is not known in advance, so the one
/// that reports a load now is taken, a separate card before the one built into the processor.
pub fn init_gpu() -> Option<Gpu> {
    unsafe {
        let mut it = 0;
        if IOServiceGetMatchingServices(0, IOServiceMatching(c"IOAccelerator".as_ptr()), &mut it) != 0 { return None; }
        let mut best: Option<(f32, Gpu)> = None;
        loop {
            let io = IOIteratorNext(it);
            if io == 0 { break; }
            let mut g = Gpu { io, load: 0.0, deg: 0 };
            if !g.read() { continue; }
            // Only separate cards report a temperature.
            let score = g.load + if g.deg > 0 { 1000.0 } else { 0.0 };
            if best.as_ref().is_none_or(|b| score > b.0) { best = Some((score, g)); }
        }
        IOObjectRelease(it);
        best.map(|b| b.1)
    }
}
impl Gpu {
    /// False when the driver reports no load at all.
    fn read(&mut self) -> bool {
        let Some(p) = property(self.io, "PerformanceStatistics") else { return false };
        let num = |k: &str| number_of(get(p.0, k));
        let load = ["Device Utilization %", "GPU Activity(%)", "GPU Core Utilization"].iter().find_map(|k| num(k).map(|v| if *k == "GPU Core Utilization" { v / 1e7 } else { v }));
        self.load = load.unwrap_or(0.0).clamp(0.0, 100.0) as f32;
        self.deg = num("Temperature(C)").filter(|t| (1.0..130.0).contains(t)).unwrap_or(0.0) as u32;
        load.is_some()
    }
}

impl Data {
    pub fn new(want_gpu: bool) -> Self {
        let s = sysctl_text("machdep.cpu.brand_string").replace("(R)", "").replace("(TM)", "").replace("Intel ", "").replace("Core ", "").replace(" CPU", "");
        let cpu_name = s.split(" @").next().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
        let mut tb = [1u32; 2]; // nanoseconds per tick of the clock process times are counted in, as a fraction
        unsafe { mach_timebase_info(tb.as_mut_ptr()); }
        let mut d = Data {
            // An Intel Mac tells programs its rated speed, not the speed of the moment.
            cores: vec![], prev_cores: vec![], cpu: 0.0, cpu_h: hist(), ghz: sysctl_u64("hw.cpufrequency") as f32 / 1e9, cpu_name, host: unsafe { mach_host_self() },
            mem_pct: 0.0, mem_used: 0, mem_total: sysctl_u64("hw.memsize").max(1), gpu: if want_gpu { init_gpu() } else { None },
            groups: vec![], prev_procs: HashMap::new(), names: HashMap::new(), proc_at: None, smooth: HashMap::new(), tick_ns: tb[0] as f64 / tb[1].max(1) as f64, by_mem: true,
            down: 0.0, up: 0.0, dh: hist(), uh: hist(), sess: (0, 0), net: None, ip: String::new(), online: false, drives: vec![], n: 0,
        };
        d.find_drives();
        d
    }
    /// The volumes people see: the Mac's own disk and anything plugged in, not the hidden ones macOS keeps for itself.
    fn find_drives(&mut self) {
        let mut p: *mut libc::statfs = std::ptr::null_mut();
        let n = unsafe { libc::getmntinfo(&mut p, libc::MNT_NOWAIT) }.max(0) as usize;
        let all = if n == 0 || p.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(p, n) } };
        let text = |b: &[c_char]| unsafe { CStr::from_ptr(b.as_ptr()) }.to_string_lossy().into_owned();
        let mut found = vec![];
        for m in all {
            let (path, dev) = (text(&m.f_mntonname), text(&m.f_mntfromname));
            const HIDDEN: u32 = 0x0010_0000; // MNT_DONTBROWSE
            if path != "/" && (m.f_flags & HIDDEN != 0 || m.f_flags & libc::MNT_LOCAL as u32 == 0 || !path.starts_with("/Volumes/")) { continue; }
            if !dev.starts_with("/dev/") { continue; }
            // macOS keeps the system on one volume and everything else on another that shares its space; the first
            // stands for both.
            found.push((path, dev, m.f_blocks * m.f_bsize as u64, m.f_bavail * m.f_bsize as u64));
        }
        self.drives.retain(|d| found.iter().any(|f| f.0 == d.path));
        for (path, dev, total, free) in found {
            if let Some(d) = self.drives.iter_mut().find(|d| d.path == path) { d.total = total; d.free = free; continue; }
            let name = pool(|| unsafe {
                let m: Id = objc2::msg_send![objc2::class!(NSFileManager), defaultManager];
                let p = ns(&path);
                let n: Id = objc2::msg_send![m, displayNameAtPath: p.id()];
                string(n)
            });
            self.drives.push(Drive { name, io: disk_of(dev.trim_start_matches("/dev/")), path, total, free, prev: None, r: 0.0, w: 0.0, rh: hist(), wh: hist() });
        }
        self.drives.sort_by_key(|d| (d.path != "/", d.name.to_lowercase()));
    }
    /// Once a second. Slower-moving readings run on every second or sixtieth call.
    pub fn tick(&mut self, hold_order: bool, want_procs: bool) {
        self.read_cpu();
        self.read_net();
        self.read_drives();
        if self.n % 2 == 0 {
            self.read_mem();
            if want_procs { self.read_procs(hold_order); }
            if let Some(g) = &mut self.gpu { g.read(); }
        }
        if self.n % 15 == 14 { self.find_drives(); }
        self.n += 1;
    }
    /// Memory used as Activity Monitor counts it: apps, what macOS holds in place, and what it has compressed.
    fn read_mem(&mut self) {
        let mut v = [0i32; 64];
        let mut n = 38u32; // vm_statistics64 in 32-bit words
        if unsafe { host_statistics64(self.host, 4, v.as_mut_ptr(), &mut n) } != 0 { return; }
        // free, active, inactive, wire (0-3); purgeable 22; compressor pages 32; internal pages 35.
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as u64;
        let at = |i: usize| v[i] as u32 as u64;
        self.mem_used = ((at(35).saturating_sub(at(22)) + at(3) + at(32)) * page).min(self.mem_total);
        self.mem_pct = self.mem_used as f32 / self.mem_total as f32 * 100.0;
    }
    fn read_cpu(&mut self) {
        let (mut cpus, mut info, mut n) = (0u32, std::ptr::null_mut::<i32>(), 0u32);
        unsafe {
            if host_processor_info(self.host, 2, &mut cpus, &mut info, &mut n) != 0 || info.is_null() { return; }
            // Per thread: user, system, idle, nice.
            let now: Vec<(u32, u32)> = std::slice::from_raw_parts(info, n as usize).chunks_exact(4).map(|c| { let c = [c[0] as u32, c[1] as u32, c[2] as u32, c[3] as u32]; (c[2], c.iter().fold(0u32, |a, b| a.wrapping_add(*b))) }).collect();
            vm_deallocate(mach_task_self_, info as usize, n as usize * 4);
            if self.prev_cores.len() == now.len() {
                self.cores = now.iter().zip(&self.prev_cores).map(|(a, b)| { let t = a.1.wrapping_sub(b.1) as f32; if t <= 0.0 { 0.0 } else { ((1.0 - a.0.wrapping_sub(b.0) as f32 / t) * 100.0).clamp(0.0, 100.0) } }).collect();
                self.cpu = self.cores.iter().sum::<f32>() / self.cores.len().max(1) as f32;
                push(&mut self.cpu_h, self.cpu);
            } else { self.cores = vec![0.0; now.len()]; }
            self.prev_cores = now;
        }
    }
    fn read_net(&mut self) {
        // Connecting a UDP socket sends nothing; it only asks macOS which local address it would use.
        let ip = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|s| { s.connect("8.8.8.8:80")?; s.local_addr() }).map(|a| a.ip().to_string()).unwrap_or_default();
        let (mut d, mut u) = (0.0, 0.0);
        let found = if ip.is_empty() { None } else { counters(&ip) };
        self.online = found.is_some();
        let now = Instant::now();
        match (found, &self.net) {
            (Some((name, rx, tx)), Some((was, a, b, t))) if name == *was => {
                let s = (now - *t).as_secs_f32().max(0.05);
                // The counters are 32 bits and start again at zero after 4 GB; the difference is still right.
                let (x, y) = (rx.wrapping_sub(*a), tx.wrapping_sub(*b));
                self.sess.0 += x as u64; self.sess.1 += y as u64; d = x as f32 / s; u = y as f32 / s;
                self.net = Some((name, rx, tx, now));
            }
            (Some((name, rx, tx)), _) => self.net = Some((name, rx, tx, now)),
            (None, _) => self.net = None,
        }
        self.ip = if self.online { ip } else { String::new() };
        self.down = d; self.up = u; push(&mut self.dh, d); push(&mut self.uh, u);
    }
    fn read_drives(&mut self) {
        for d in &mut self.drives {
            let now = Instant::now();
            if let Some((a, b)) = disk_bytes(d.io) {
                if let Some((x, y, t)) = d.prev { let s = (now - t).as_secs_f32().max(0.05); d.r = (a - x).max(0) as f32 / s; d.w = (b - y).max(0) as f32 / s; }
                d.prev = Some((a, b, now));
            }
            push(&mut d.rh, d.r); push(&mut d.wh, d.w);
        }
    }
    /// The user's own processes, helpers counted with the app they belong to. macOS shows an ordinary program nothing
    /// about processes that belong to the system or to other users.
    pub fn read_procs(&mut self, hold_order: bool) {
        let mut pids = vec![0i32; 4096];
        let n = unsafe { libc::proc_listallpids(pids.as_mut_ptr() as _, (pids.len() * 4) as i32) };
        if n <= 0 { return; }
        pids.truncate(n as usize);
        let now = Instant::now();
        let span = self.proc_at.map(|t| (now - t).as_secs_f64()).unwrap_or(0.0);
        let cap = span * 1e9 * self.cores.len().max(1) as f64;
        let mut next = HashMap::with_capacity(self.prev_procs.len() + 16);
        let mut names = HashMap::with_capacity(self.names.len() + 16);
        let mut g: HashMap<String, Group> = HashMap::new();
        for pid in pids {
            if pid <= 0 { continue; }
            let mut r: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
            if unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, &mut r as *mut _ as _) } != 0 { continue; }
            let pid = pid as u32;
            let (made, time) = (r.ri_proc_start_abstime, r.ri_user_time + r.ri_system_time);
            // A process keeps its program, so its path is only asked for once.
            let name = match self.names.remove(&(pid, made)) { Some(n) => n, None => { let p = path_of(pid); if p.is_empty() { continue; } name_of(&p).0 } };
            let d = match self.prev_procs.get(&pid) { Some(&(m, t)) if m == made && cap > 0.0 => (time.saturating_sub(t) as f64 * self.tick_ns / cap * 100.0) as f32, _ => 0.0 };
            next.insert(pid, (made, time));
            let e = g.entry(name.to_lowercase()).or_insert_with(|| Group { name: name.clone(), pids: vec![], cpu: 0.0, mem: 0 });
            e.pids.push(pid); e.cpu += d; e.mem += r.ri_phys_footprint;
            names.insert((pid, made), name);
        }
        self.prev_procs = next; self.names = names; self.proc_at = Some(now);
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
    /// Ends every process with this name: asked first, and forced two seconds later if it is still there. Re-reads the
    /// list first so a recycled process id is never hit.
    pub fn end(&mut self, name: &str) -> Result<(), String> {
        self.read_procs(true);
        if protected(name) { return Err("Windows needs this process".into()); }
        let Some(g) = self.groups.iter().find(|g| g.name.eq_ignore_ascii_case(name)) else { return Ok(()) };
        let mut denied = 0;
        let mut asked = vec![];
        for &pid in &g.pids {
            if unsafe { libc::kill(pid as i32, libc::SIGTERM) } == 0 { asked.push((pid, self.prev_procs.get(&pid).map_or(0, |p| p.0))); }
            else if std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH) { denied += 1; }
        }
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(2));
            for (pid, made) in asked {
                let mut r: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
                unsafe { if libc::proc_pid_rusage(pid as i32, libc::RUSAGE_INFO_V2, &mut r as *mut _ as _) == 0 && r.ri_proc_start_abstime == made { libc::kill(pid as i32, libc::SIGKILL); } }
            }
        });
        if denied > 0 { Err("Needs administrator rights".into()) } else { Ok(()) }
    }
}
/// Ending any of these takes the desktop down with it or logs the user out, so they never get an End button.
pub fn protected(name: &str) -> bool {
    const P: [&str; 15] = ["kernel_task", "launchd", "windowserver", "loginwindow", "finder", "dock", "systemuiserver", "controlcenter", "control center", "notificationcenter", "notification center", "windowmanager", "cfprefsd", "sidebar dock", "sidebardock"];
    P.contains(&name.to_lowercase().as_str())
}
pub fn path_of(pid: u32) -> String {
    let mut b = vec![0u8; 4096];
    let n = unsafe { libc::proc_pidpath(pid as i32, b.as_mut_ptr() as _, b.len() as u32) };
    if n <= 0 { String::new() } else { String::from_utf8_lossy(&b[..n as usize]).into_owned() }
}
/// The name a process goes by, and its app's folder when it has one: the outermost ".app" in its path, so a browser's
/// helpers count as the browser. Anything else goes by its file name.
pub fn name_of(path: &str) -> (String, Option<&str>) {
    if let Some(i) = path.find(".app/") {
        let app = &path[..i + 4];
        return (app.rsplit('/').next().unwrap_or(app).trim_end_matches(".app").to_string(), Some(app));
    }
    (path.rsplit('/').next().unwrap_or(path).to_string(), None)
}
/// The interface that has this address, and the bytes it has received and sent.
fn counters(ip: &str) -> Option<(String, u32, u32)> {
    unsafe {
        let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut list) != 0 { return None; }
        let all = || std::iter::successors((!list.is_null()).then(|| &*list), |i| (!i.ifa_next.is_null()).then(|| &*i.ifa_next)).filter(|i| !i.ifa_addr.is_null());
        let name = |i: &libc::ifaddrs| CStr::from_ptr(i.ifa_name).to_string_lossy().into_owned();
        let who = all().find(|i| (*i.ifa_addr).sa_family as i32 == libc::AF_INET && std::net::Ipv4Addr::from(u32::from_be((*(i.ifa_addr as *const libc::sockaddr_in)).sin_addr.s_addr)).to_string() == ip).map(name);
        let out = who.and_then(|w| all().find(|i| (*i.ifa_addr).sa_family as i32 == libc::AF_LINK && !i.ifa_data.is_null() && name(i) == w).map(|i| { let d = &*(i.ifa_data as *const libc::if_data); (w, d.ifi_ibytes, d.ifi_obytes) }));
        libc::freeifaddrs(list);
        out
    }
}
/// The physical disk under a volume such as "disk1s5": macOS keeps its running totals there. 0 when there is none.
fn disk_of(dev: &str) -> u32 {
    let Ok(c) = CString::new(dev) else { return 0 };
    unsafe {
        let mut e = IOServiceGetMatchingService(0, IOBSDNameMatching(0, 0, c.as_ptr()));
        for _ in 0..24 {
            if e == 0 { return 0; }
            if disk_bytes(e).is_some() { return e; }
            let mut up = 0;
            let r = IORegistryEntryGetParentEntry(e, c"IOService".as_ptr(), &mut up);
            IOObjectRelease(e);
            e = if r == 0 { up } else { 0 };
        }
        if e != 0 { IOObjectRelease(e); }
        0
    }
}
fn disk_bytes(io: u32) -> Option<(i64, i64)> {
    if io == 0 { return None; }
    let s = property(io, "Statistics")?;
    Some((number_of(get(s.0, "Bytes (Read)"))? as i64, number_of(get(s.0, "Bytes (Write)"))? as i64))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn helpers_belong_to_their_app() {
        assert_eq!(name_of("/Applications/Google Chrome.app/Contents/Frameworks/X.framework/Helpers/Google Chrome Helper (GPU).app/Contents/MacOS/Google Chrome Helper (GPU)"), ("Google Chrome".into(), Some("/Applications/Google Chrome.app")));
        assert_eq!(name_of("/usr/sbin/cfprefsd"), ("cfprefsd".into(), None));
    }
    #[test]
    fn readings_are_sane() {
        let mut d = Data::new(true);
        d.tick(false, true);
        std::thread::sleep(std::time::Duration::from_millis(400));
        d.read_cpu(); d.read_mem(); d.read_net(); d.read_drives(); d.read_procs(false);
        println!("{} | {} threads {:.0}% {:.2} GHz | {} of {} MB | net {} {:?} | gpu {:?}", d.cpu_name, d.cores.len(), d.cpu, d.ghz, d.mem_used >> 20, d.mem_total >> 20, d.online, d.net.as_ref().map(|n| (&n.0, n.1, n.2)), d.gpu.as_ref().map(|g| (g.load, g.deg)));
        for v in &d.drives { println!("{} {} total {} free {} disk {:?}", v.path, v.name, v.total, v.free, v.prev.map(|p| (p.0, p.1))); }
        for g in d.groups.iter().take(5) { println!("{} x{} {:.1}% {} MB", g.name, g.pids.len(), g.cpu, g.mem >> 20); }
        assert!(!d.cores.is_empty() && !d.cpu_name.is_empty());
        assert!(d.mem_used > 200 << 20 && d.mem_used < d.mem_total);
        assert!(d.drives.first().is_some_and(|v| v.path == "/" && v.total > v.free && v.free > 0 && v.io != 0), "the main disk, with its counters");
        assert!(d.groups.iter().any(|g| g.mem > 0));
    }
    #[test]
    fn ends_only_the_named_process() {
        let exe = std::env::temp_dir().join("dock-end-test");
        std::fs::copy("/bin/sleep", &exe).unwrap();
        let mut c = std::process::Command::new(&exe).arg("60").spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let mut d = Data::new(false);
        d.read_procs(false);
        let was = d.groups.len();
        assert!(d.groups.iter().any(|g| g.name == "dock-end-test"));
        d.end("dock-end-test").unwrap();
        c.wait().unwrap();
        d.read_procs(false);
        assert!(!d.groups.iter().any(|g| g.name == "dock-end-test"));
        assert!(d.groups.len() + 5 > was);
        assert!(d.end("Finder").is_err());
        let _ = std::fs::remove_file(exe);
    }
}
