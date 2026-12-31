mod keys;
mod level;
mod look;
mod monitor;
mod pages;
pub mod preview;
mod settings;
mod summary;
#[cfg(test)]
mod tests;
mod tty;

use crate::{
    die,
    link::{self, Status},
    settings::config::Config,
    stats, text,
};
use keys::{keys, Key};
use look::Look;
use pages::{Click, Ui};
use std::{io::Read, os::fd::AsRawFd, sync::atomic::Ordering, time::Instant};
use tty::{pollfd, put, ready, Term, LEAVE};

enum End {
    Close,
    Stop,
    Gone,
}

pub fn run(first: Option<&str>) {
    let mut bg = link::connect().unwrap_or_else(link::start);
    if let Some(c) = first {
        link::send(&bg, c);
    }
    let term = Term::open();
    let exact = std::env::var("COLORTERM").is_ok_and(|v| v == "truecolor" || v == "24bit");
    let mut ui = Ui {
        look: Look {
            exact,
            light: Term::is_light(),
            min: false,
            t: &text::EN,
        },
        s: None,
        page: 0,
        rows: Vec::new(),
        at: 0,
        week: stats::week(),
        line: stats::timeline(),
        note: String::new(),
    };
    ui.refresh();
    let (mut got, mut shown) = (Vec::new(), Vec::new());
    let mut read = Instant::now();
    let end = 'main: loop {
        let (w, h) = Term::size();
        let now = ui.draw(w, h);
        if now != shown {
            put(&format!(
                "\x1b[?2026h\x1b[H{}\x1b[K\x1b[?2026l",
                now.join("\x1b[K\r\n")
            ));
            shown = now;
        }
        let mut p = [pollfd(0), pollfd(bg.as_raw_fd())];
        let any = ready(&mut p, -1);
        if LEAVE.load(Ordering::Relaxed) {
            break End::Close;
        }
        if !any {
            shown.clear();
            continue;
        }
        let mut b = [0; 4096];
        if p[1].revents != 0 {
            let n = bg.read(&mut b).unwrap_or(0);
            if n == 0 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                let Some(again) = link::connect() else {
                    break End::Gone;
                };
                bg = again;
                got.clear();
                continue;
            }
            got.extend(&b[..n]);
            while let Some(i) = got.iter().position(|c| *c == b'\n') {
                let line: Vec<u8> = got.drain(..=i).collect();
                let Some(s) = Status::parse(&String::from_utf8_lossy(&line)) else {
                    drop(term);
                    die("another version of Jejeg is running in the background; `jejeg stop`, then try again");
                };
                if let Some(d) = ui.week.last_mut() {
                    if d.2.as_ref().is_some_and(|d| d.date != s.day.date) {
                        ui.week = stats::week();
                    }
                    if let Some(d) = ui.week.last_mut() {
                        d.2 = Some(s.day.clone());
                    }
                }
                if ui.page == 1 && read.elapsed().as_secs() >= 5 {
                    (ui.line, read) = (stats::timeline(), Instant::now());
                }
                ui.s = Some(s);
            }
        }
        if p[0].revents == 0 {
            continue;
        }
        let n = std::io::stdin().lock().read(&mut b).unwrap_or(0);
        if n == 0 {
            break End::Close;
        }
        for mut k in keys(&b[..n]) {
            if let Key::Click(x, y) = k {
                match ui.click(x, y, w, h) {
                    Click::Nothing => continue,
                    Click::Key(c) => k = Key::Char(c),
                    Click::Setting(row, choice) => {
                        ui.at = row;
                        ui.note.clear();
                        if let Some(i) = choice {
                            ui.choose(i, &bg);
                        }
                        continue;
                    }
                }
            }
            match k {
                Key::Char('q' | '\x03') => break 'main End::Close,
                Key::Char('Q') => break 'main End::Stop,
                Key::Char(c @ '1'..='3') => {
                    ui.page = c as usize - '1' as usize;
                    ui.line = stats::timeline();
                }
                Key::Char('\t') => {
                    ui.page = (ui.page + 1) % 3;
                    ui.line = stats::timeline();
                }
                Key::Char('p') if ui.page == 0 => {
                    link::send(&bg, "pause");
                }
                Key::Char('c') if ui.page == 0 => {
                    link::send(&bg, "calibrate");
                }
                Key::Up if ui.page == 2 => {
                    ui.at = (ui.at + ui.rows.len() - 1) % ui.rows.len();
                    ui.note.clear();
                }
                Key::Down if ui.page == 2 => {
                    ui.at = (ui.at + 1) % ui.rows.len();
                    ui.note.clear();
                }
                Key::Left if ui.page == 2 => ui.change(-1, &bg),
                Key::Right if ui.page == 2 => ui.change(1, &bg),
                _ => {}
            }
        }
    };
    drop(term);
    let t = ui.look.t;
    let stay = matches!(end, End::Close) && Config::load().0.tray;
    drop(bg);
    if !stay {
        link::stop();
    }
    put(&format!(
        "{}\n",
        if stay { t.still_running } else { t.stopped }
    ));
}
