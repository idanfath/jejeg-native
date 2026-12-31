pub mod background;
pub mod camera;
pub mod install;
pub mod link;
pub mod posture;
pub mod settings;
pub mod stats;
pub mod terminal;
pub mod text;
pub mod vision;

pub fn die(e: impl std::fmt::Display) -> ! {
    eprintln!("jejeg: {e}");
    std::process::exit(1)
}

pub fn cpu_time() -> f32 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut t) };
    t.tv_sec as f32 + t.tv_nsec as f32 / 1e9
}

pub fn ram_mb() -> f32 {
    let pages = std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|s| s.split(' ').nth(1)?.parse::<f32>().ok())
        .unwrap_or(0.0);
    pages * unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as f32 / 1048576.0
}
