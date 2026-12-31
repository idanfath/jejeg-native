use jejeg::{
    background::watcher::{Look, Watcher},
    cpu_time, die,
    posture::Baseline,
    ram_mb,
    terminal::preview,
};
use std::{
    io::{IsTerminal, Write},
    thread::sleep,
    time::Instant,
};

pub fn watch(mut w: Watcher, base: Baseline, fps: Option<f32>, picture: bool, seconds: f32) {
    let tty = std::io::stdout().is_terminal();
    let start = Instant::now();
    let (mut drawn, mut shown, mut was_closed) = (false, 0.0, false);
    let (mut cpu, mut cpu_at, mut cpu_pct) = (cpu_time(), Instant::now(), 0.0);
    while start.elapsed().as_secs_f32() < seconds {
        sleep(w.pause(fps));
        let Some(Look { f, size, .. }) = w.check().unwrap_or_else(|e| die(e)) else {
            continue;
        };
        let (state, smooth, blinks) = (
            w.session.tracker.state,
            w.session.tracker.smooth,
            w.session.blinks.as_ref(),
        );
        if w.blinking() {
            let (t, closed) = (
                start.elapsed().as_secs_f32(),
                blinks.is_some_and(|b| b.closed()),
            );
            if t - shown < 0.19 && closed == was_closed {
                continue;
            }
            (shown, was_closed) = (t, closed);
        }
        if cpu_at.elapsed().as_secs_f32() > 3.0 {
            let now = cpu_time();
            cpu_pct = (now - cpu) / cpu_at.elapsed().as_secs_f32() * 100.0;
            (cpu, cpu_at) = (now, Instant::now());
        }
        let stats = format!("RAM {:.1} MB   CPU {:.1}%", ram_mb(), cpu_pct);
        if picture && fits() {
            let up = if drawn {
                format!("\x1b[{}A\r", preview::ROWS)
            } else {
                String::new()
            };
            print!(
                "{up}{}",
                preview::draw(size, f.as_ref(), &base, state, smooth, blinks, &stats)
            );
            let _ = std::io::stdout().flush();
            drawn = true;
            continue;
        }
        let (name, colour) = state.label();
        let detail = match (smooth, f) {
            (Some(s), Some(f)) if f.facing < 0.5 => format!(
                "slouch {:5.2}   tilt can't be judged from the side",
                s.slump
            ),
            (Some(s), Some(_)) => format!("slouch {:5.2}   tilt {:5.1}°", s.slump, s.lean * 12.0),
            _ => "no face visible".into(),
        } + &blinks
            .map_or(String::new(), |b| format!("   {}", preview::blink_text(b)));
        if tty {
            drawn = false;
            print!("\r\x1b[K\x1b[1;{colour}m{name}\x1b[0m  {detail}   |  {stats}");
            let _ = std::io::stdout().flush();
        } else {
            println!("{name}  {detail}   |  {stats}");
        }
    }
    if tty {
        println!();
    }
}

fn fits() -> bool {
    let mut z: libc::winsize = unsafe { std::mem::zeroed() };
    unsafe {
        libc::ioctl(1, libc::TIOCGWINSZ, &mut z) == 0
            && z.ws_row as usize > preview::ROWS
            && z.ws_col as usize >= preview::COLS
    }
}
