use crate::die;
use std::{
    io::{Read, Write},
    sync::atomic::{AtomicBool, Ordering},
};

pub static LEAVE: AtomicBool = AtomicBool::new(false);

pub extern "C" fn on_leave(_: i32) {
    LEAVE.store(true, Ordering::Relaxed);
}

pub extern "C" fn on_resize(_: i32) {}

pub struct Term(libc::termios);

impl Term {
    pub fn open() -> Term {
        unsafe {
            let mut old = std::mem::zeroed();
            if libc::tcgetattr(0, &mut old) != 0 {
                die("this needs a terminal");
            }
            let mut raw: libc::termios = old;
            libc::cfmakeraw(&mut raw);
            libc::tcsetattr(0, libc::TCSAFLUSH, &raw);
            for s in [libc::SIGTERM, libc::SIGHUP] {
                libc::signal(s, on_leave as extern "C" fn(i32) as libc::sighandler_t);
            }
            libc::signal(
                libc::SIGWINCH,
                on_resize as extern "C" fn(i32) as libc::sighandler_t,
            );
            put("\x1b[?1049h\x1b[?25l\x1b[?7l\x1b[?1000h\x1b[?1006h");
            let hook = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |p| {
                drop(Term(old));
                hook(p);
            }));
            Term(old)
        }
    }
    pub fn size() -> (usize, usize) {
        let mut z: libc::winsize = unsafe { std::mem::zeroed() };
        let ok = unsafe {
            libc::ioctl(1, libc::TIOCGWINSZ, &mut z) == 0 && z.ws_col > 0 && z.ws_row > 0
        };
        if ok {
            (z.ws_col as usize, z.ws_row as usize)
        } else {
            (80, 24)
        }
    }
    pub fn is_light() -> bool {
        put("\x1b]11;?\x07\x1b[c");
        let mut got = Vec::new();
        while !(got.contains(&b'c') && got.windows(3).any(|w| w == b"\x1b[?"))
            || got.last() != Some(&b'c')
        {
            if !ready(&mut [pollfd(0)], 300) {
                break;
            }
            let mut b = [0; 64];
            match std::io::stdin().lock().read(&mut b) {
                Ok(n) if n > 0 => got.extend(&b[..n]),
                _ => break,
            }
        }
        light(&String::from_utf8_lossy(&got))
    }
}

pub fn light(answer: &str) -> bool {
    let Some((_, rgb)) = answer.split_once("rgb:") else {
        return false;
    };
    let v: Vec<f32> = rgb
        .split(['/', '\x07', '\x1b'])
        .take(3)
        .filter_map(|h| {
            Some(u32::from_str_radix(h, 16).ok()? as f32 / (16f32.powi(h.len() as i32) - 1.0))
        })
        .collect();
    matches!(v[..], [r, g, b] if 0.3 * r + 0.6 * g + 0.1 * b > 0.5)
}

impl Drop for Term {
    fn drop(&mut self) {
        put("\x1b[0m\x1b[?1006l\x1b[?1000l\x1b[?7h\x1b[?25h\x1b[?1049l");
        unsafe {
            libc::tcsetattr(0, libc::TCSAFLUSH, &self.0);
        }
    }
}

pub fn put(s: &str) {
    let mut o = std::io::stdout().lock();
    let _ = o.write_all(s.as_bytes()).and_then(|_| o.flush());
}

pub fn pollfd(fd: i32) -> libc::pollfd {
    libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    }
}

pub fn ready(p: &mut [libc::pollfd], ms: i32) -> bool {
    unsafe { libc::poll(p.as_mut_ptr(), p.len() as _, ms) > 0 }
}
