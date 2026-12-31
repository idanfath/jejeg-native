use crate::{
    config::{self, Config},
    die,
    link::{self, Kind, Status},
    settings::{self, rows, Row},
    stats,
    text::{self, Text},
};
use std::{
    io::{Read, Write},
    os::{fd::AsRawFd, unix::net::UnixStream},
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

type Ink = (u32, u8);
const FLUID: Ink = (0xCFE33B, 185);
const OLIVE: Ink = (0x6B7A00, 64);
const DARK: Ink = (0x1C1B19, 234);
const RIM: Ink = (0x4A4F54, 239);
const BUBBLE: Ink = (0xF6F8E4, 230);
const RED: Ink = (0xC81F18, 160);
const EMPTY: Ink = (0x8A9096, 245);
const TAPE: Ink = (0xF2B705, 214);

#[derive(Clone, Copy)]
struct Look {
    exact: bool,
    light: bool,
    min: bool,
    t: &'static Text,
}

impl Look {
    fn code(&self, layer: u8, (rgb, near): Ink) -> String {
        if self.exact {
            format!("{layer};2;{};{};{}", rgb >> 16, rgb >> 8 & 255, rgb & 255)
        } else {
            format!("{layer};5;{near}")
        }
    }
    fn ink(&self, c: Ink, s: &str) -> String {
        format!("\x1b[{}m{s}\x1b[0m", self.code(38, c))
    }
    fn chip(&self, s: &str) -> String {
        format!(
            "\x1b[1;{};{}m {s} \x1b[0m",
            self.code(48, FLUID),
            self.code(38, DARK)
        )
    }
    fn accent(&self, s: &str) -> String {
        if self.min {
            s.into()
        } else {
            self.ink(if self.light { OLIVE } else { FLUID }, s)
        }
    }
}

fn bold(s: &str) -> String {
    format!("\x1b[1m{s}\x1b[0m")
}
fn grey(s: &str) -> String {
    format!("\x1b[90m{s}\x1b[0m")
}
fn red(s: &str) -> String {
    format!("\x1b[91m{s}\x1b[0m")
}

const DIAL: usize = 36;

fn dial(l: Look, s: &Status) -> Vec<String> {
    let (slump, lean) = s.dev.unwrap_or((0.0, 0.0));
    let (on, out) = (s.dev.is_some(), matches!(s.kind, Kind::Slouch | Kind::Tilt));
    let (mid, limit) = (17.5f32, 8.5);
    let k = 1.5 / lean.hypot(slump).max(1.5);
    let (bx, by) = (mid + lean * k * limit, mid + slump * k * limit);
    let ring: Vec<(i32, i32)> = (0..28)
        .map(|i| {
            let (s, c) = ((i as f32 + 0.5) * std::f32::consts::PI / 14.0).sin_cos();
            (
                (mid + 11.5 * c).round() as i32,
                (mid + 11.5 * s).round() as i32,
            )
        })
        .collect();
    let mark = if out { RED } else { DARK };
    let dot = |x: i32, y: i32| -> Option<Ink> {
        let (dx, dy) = (x as f32 - mid, y as f32 - mid);
        let (r, b) = (dx.hypot(dy), (x as f32 - bx).hypot(y as f32 - by));
        Some(if r > 18.0 {
            return None;
        } else if r > 16.9 {
            RIM
        } else if on && b < 3.1 {
            BUBBLE
        } else if on && b < 4.0 {
            mark
        } else if (dx.abs() < 1.0 || dy.abs() < 1.0) && r > 14.0 {
            DARK
        } else if ring.contains(&(x, y)) {
            mark
        } else if (r - 4.6).abs() < 0.55 {
            DARK
        } else if on {
            FLUID
        } else {
            EMPTY
        })
    };
    (0..DIAL as i32 / 2)
        .map(|row| {
            let (mut o, mut last) = (String::new(), String::new());
            for x in 0..DIAL as i32 {
                let (code, ch) = match (dot(x, row * 2), dot(x, row * 2 + 1)) {
                    (None, None) => ("0".into(), ' '),
                    (Some(a), None) => (format!("0;{}", l.code(38, a)), '▀'),
                    (None, Some(b)) => (format!("0;{}", l.code(38, b)), '▄'),
                    (Some(a), Some(b)) => (format!("0;{};{}", l.code(38, a), l.code(48, b)), '▀'),
                };
                if code != last {
                    o += &format!("\x1b[{code}m");
                    last = code;
                }
                o.push(ch);
            }
            o + "\x1b[0m"
        })
        .collect()
}

fn bar(l: Look, v: f32) -> String {
    let n = (v.clamp(0.0, 2.0) * 10.0).round() as usize;
    let (full, empty) = if l.min { ("━", "─") } else { ("█", "·") };
    let fill = |n: usize| {
        let s = full.repeat(n);
        if v > 1.0 {
            red(&s)
        } else {
            l.accent(&s)
        }
    };
    format!(
        "{}{}{}{}{}",
        fill(n.min(10)),
        grey(&empty.repeat(10 - n.min(10))),
        bold("┃"),
        fill(n.saturating_sub(11)),
        grey(&empty.repeat(9 - n.saturating_sub(11).min(9)))
    )
}

fn monitor(l: Look, s: &Status) -> Vec<String> {
    let name = if l.min {
        s.label.clone()
    } else {
        s.label.to_uppercase()
    };
    let name = match s.kind {
        Kind::Slouch | Kind::Tilt => red(&bold(&name).replace("\x1b[0m", "")),
        Kind::Upright => format!("\x1b[1m{}", l.accent(&name)),
        Kind::Away | Kind::Paused => grey(&name),
        Kind::Other => bold(&name),
    };
    let (slouch, tilt) = match s.dev {
        None => (grey("—"), grey("—")),
        Some((slump, lean)) => (
            format!(
                "{} {}",
                bar(l, slump),
                grey(if slump > 1.0 { l.t.past_limit } else { l.t.ok })
            ),
            if s.side {
                grey(l.t.no_tilt)
            } else {
                format!(
                    "{} {}",
                    bar(l, lean.abs()),
                    grey(&format!("{:.0}°", lean.abs() * 12.0))
                )
            },
        ),
    };
    let seen = s.day.seen();
    let row = |k: &str, v: String| format!("{}{v}", grey(&format!("{k:16}")));
    vec![
        name,
        grey(&s.why),
        String::new(),
        format!("{:8}{slouch}", l.t.slouch),
        format!("{:8}{tilt}", l.t.tilt),
        String::new(),
        row(l.t.blinks, s.blinks.clone()),
        row(
            l.t.upright_today,
            if seen < 60.0 {
                "—".into()
            } else {
                format!("{:.0}%", s.day.upright / seen * 100.0)
            },
        ),
        row(
            l.t.next_break,
            s.rest.map_or("—".into(), |r| {
                format!("{}:{:02}", r as u32 / 60, r as u32 % 60)
            }),
        ),
    ]
}

type Week = Vec<(usize, i32, Option<stats::Day>)>;

fn timeline(l: Look, line: &[u8], w: usize) -> [String; 2] {
    let watched = |m: &u8| *m != b'.';
    let (Some(first), Some(last)) = (
        line.iter().position(watched),
        line.iter().rposition(watched),
    ) else {
        return [grey(l.t.nothing_yet), String::new()];
    };
    let fit = [(1, 15), (2, 30), (5, 60), (10, 120), (15, 180), (30, 360)].map(|(step, label)| {
        (
            step,
            label,
            first / label * label,
            (last / label + 1) * label,
        )
    });
    let (step, label, from, to) = *fit
        .iter()
        .find(|(step, _, from, to)| (to - from) / step <= w)
        .unwrap_or(&fit[5]);
    let (mut track, mut hours) = (String::new(), String::new());
    for m in (from..to).step_by(step) {
        let n = |c: u8| line[m..m + step].iter().filter(|x| **x == c).count();
        let (up, bent, away) = (n(b'u'), n(b's'), n(b'a'));
        let (solid, thin) = if l.min {
            ("━", "─")
        } else {
            ("▆", "▁")
        };
        track += &match () {
            _ if up + bent + away == 0 => " ".into(),
            _ if bent * 3 >= up + bent + away => red(solid),
            _ if up < away => grey(thin),
            _ if l.min => solid.into(),
            _ => l.ink(TAPE, solid),
        };
        if m % label == 0 {
            hours += &format!(
                "{:w$}",
                format!("{:02}:{:02}", m / 60, m % 60),
                w = label / step
            );
        }
    }
    [track, grey(hours.trim_end())]
}

fn summary(l: Look, week: &Week, line: &[u8], w: usize) -> Vec<String> {
    let mut o = Vec::new();
    if let Some((_, _, Some(d))) = week.last() {
        let row = |k: &str, v: String| format!("{} {v}", grey(k));
        o.push(format!(
            "{}   {}   {}",
            bold(l.t.today),
            row(l.t.slouching_row, stats::time(d.slouch, l.t)),
            row(l.t.tilted_row, stats::time(d.tilted, l.t))
        ));
        if d.blink_secs >= 60.0 {
            o.push(row(
                l.t.blinks,
                format!("{:.0} {}", d.blinks / d.blink_secs * 60.0, l.t.per_min),
            ));
        }
    } else {
        o.push(bold(l.t.today));
    }
    o.extend(timeline(l, line, w));
    o.push(String::new());
    o.push(grey(&format!(
        "{:8}{:29}{}",
        l.t.day, l.t.upright_col, l.t.watched
    )));
    for (i, (wday, mday, day)) in week.iter().enumerate() {
        let name = format!("{:8}", format!("{} {mday}", l.t.days[*wday]));
        let name = if i + 1 == week.len() {
            bold(&name)
        } else {
            name
        };
        o.push(match day.as_ref().filter(|d| d.seen() >= 60.0) {
            None => format!(
                "{name}{}",
                grey(&format!(
                    "{}    —",
                    if l.min { "─" } else { "·" }.repeat(20)
                ))
            ),
            Some(d) => {
                let up = d.upright / d.seen();
                let n = (up * 20.0).round() as usize;
                let bar = if l.min {
                    format!("{}{}", "━".repeat(n), grey(&"─".repeat(20 - n)))
                } else {
                    l.ink(TAPE, &"▆".repeat(n)) + &red(&"▆".repeat(20 - n))
                };
                format!(
                    "{name}{bar}  {:>3.0}%    {}",
                    up * 100.0,
                    grey(&stats::time(d.seen(), l.t))
                )
            }
        });
    }
    o
}

fn settings(l: Look, rows: &[Row], at: usize, note: &str) -> Vec<String> {
    let mut o: Vec<String> = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let here = i == at;
            let name = format!("{:19}", r.name);
            let mut s = if here {
                format!("{} {}", l.accent("›"), bold(&name))
            } else {
                format!("  {}", grey(&name))
            };
            for (j, (label, _)) in r.choices.iter().enumerate() {
                s += &match (j == r.at, l.min) {
                    (false, _) => grey(&format!(" {label} ")),
                    (true, true) => bold(&format!("[{label}]")),
                    (true, false) if here => l.chip(label),
                    (true, false) => format!("\x1b[1m{}", l.accent(&format!(" {label} "))),
                };
            }
            s
        })
        .collect();
    o.extend([
        String::new(),
        format!(
            "  {}",
            if note.is_empty() {
                grey(rows[at].help)
            } else {
                red(note)
            }
        ),
    ]);
    o
}

#[derive(PartialEq, Debug)]
enum Click {
    Nothing,
    Key(char),
    Setting(usize, Option<usize>),
}

struct Ui {
    look: Look,
    s: Option<Status>,
    page: usize,
    rows: Vec<Row>,
    at: usize,
    week: Week,
    line: Vec<u8>,
    note: String,
}

impl Ui {
    fn dial_fits(&self, w: usize, h: usize) -> (bool, bool) {
        let beside = !self.look.min && w >= DIAL + 40 && h >= DIAL / 2 + 4;
        (
            beside,
            !self.look.min && !beside && w >= DIAL && h >= DIAL / 2 + 14,
        )
    }

    fn frame(&self, w: usize, h: usize) -> (usize, usize, usize, usize) {
        let wide = w.min(if self.look.min { 60 } else { 78 });
        let tall = match self.dial_fits(w, h) {
            (true, _) => DIAL / 2,
            (_, true) => DIAL / 2 + 10,
            _ => 13,
        }
        .min(h.saturating_sub(4));
        ((w - wide) / 2, h.saturating_sub(tall + 4) / 2, wide, tall)
    }

    fn draw(&self, w: usize, h: usize) -> Vec<String> {
        let l = self.look;
        let mut o = vec![if l.min {
            bold("Jejeg")
        } else {
            l.chip("Jejeg")
        }];
        for (i, p) in self.look.t.pages.iter().enumerate() {
            let t = format!("{} {p}", i + 1);
            o[0] += &format!(
                "   {}",
                if i == self.page {
                    format!(
                        "\x1b[1m{}",
                        if l.min { t + "\x1b[0m" } else { l.accent(&t) }
                    )
                } else {
                    grey(&t)
                }
            );
        }
        let (left, top, wide, tall) = self.frame(w, h);
        let rule = grey(&"─".repeat(wide));
        o.push(rule.clone());
        let (beside, above) = self.dial_fits(w, h);
        let mut body = match (self.page, &self.s) {
            (0, None) => vec![grey(l.t.starting)],
            (0, Some(s)) => {
                let (side, text) = (dial(l, s), monitor(l, s));
                if beside {
                    side.iter()
                        .enumerate()
                        .map(|(i, d)| {
                            format!("{d}   {}", text.get(i.wrapping_sub(1)).map_or("", |t| t))
                        })
                        .collect()
                } else if above {
                    [side, vec![String::new()], text].concat()
                } else {
                    text
                }
            }
            (1, _) => summary(l, &self.week, &self.line, wide),
            _ => settings(l, &self.rows, self.at, &self.note),
        };
        body.resize(tall, String::new());
        o.extend(body);
        o.push(rule);
        o.truncate(h.saturating_sub(1));
        o.push(grey(&self.keys().join("   ")));
        let mut all = vec![String::new(); top];
        all.extend(o.into_iter().map(|t| {
            if t.is_empty() {
                t
            } else {
                " ".repeat(left) + &t
            }
        }));
        all.truncate(h);
        all.resize(h, String::new());
        all
    }

    fn keys(&self) -> Vec<&'static str> {
        let t = self.look.t;
        let pause = if self
            .s
            .as_ref()
            .is_some_and(|s| [text::EN.paused, text::ID.paused].contains(&s.label.as_str()))
        {
            t.k_resume
        } else {
            t.k_pause
        };
        let keys: &[&str] = match self.page {
            0 => &[t.k_calibrate, pause],
            2 => &[t.k_choose, t.k_change],
            _ => &[],
        };
        [&[t.k_close, t.k_stop], keys].concat()
    }

    fn click(&self, x: usize, y: usize, w: usize, h: usize) -> Click {
        let (left, top, ..) = self.frame(w, h);
        let on_keys = self.draw(w, h).iter().rposition(|t| !t.is_empty()) == Some(y);
        let (Some(x), Some(y)) = (x.checked_sub(left), y.checked_sub(top)) else {
            return Click::Nothing;
        };
        let find = |mut at: usize, gap: usize, labels: &[String]| {
            labels.iter().position(|t| {
                let n = t.chars().count();
                let hit = (at..at + n).contains(&x);
                at += n + gap;
                hit
            })
        };
        if y == 0 {
            let start = if self.look.min { 8 } else { 10 };
            let pages: Vec<String> = self.look.t.pages.iter().map(|p| format!("0 {p}")).collect();
            return find(start, 3, &pages)
                .map_or(Click::Nothing, |i| Click::Key((b'1' + i as u8) as char));
        }
        if on_keys {
            let keys: Vec<String> = self.keys().iter().map(|k| k.to_string()).collect();
            return match find(0, 3, &keys).and_then(|i| keys[i].chars().next()) {
                Some(c) if c.is_ascii() => Click::Key(c),
                _ => Click::Nothing,
            };
        }
        match self.rows.get(y.wrapping_sub(2)) {
            Some(r) if self.page == 2 => {
                let choices: Vec<String> =
                    r.choices.iter().map(|(t, _)| format!(" {t} ")).collect();
                Click::Setting(y - 2, find(21, 0, &choices))
            }
            _ => Click::Nothing,
        }
    }

    fn refresh(&mut self) {
        let c = Config::load().0;
        (self.look.min, self.look.t) = (c.minimalist, c.text());
        self.rows = rows(
            &c,
            &config::webcams()
                .into_iter()
                .map(|w| w.name)
                .collect::<Vec<_>>(),
            config::starts_at_login(),
        );
        self.at = self.at.min(self.rows.len() - 1);
    }

    fn change(&mut self, by: isize, bg: &UnixStream) {
        let r = &self.rows[self.at];
        self.choose(
            (r.at as isize + by).rem_euclid(r.choices.len() as isize) as usize,
            bg,
        );
    }

    fn choose(&mut self, i: usize, bg: &UnixStream) {
        let r = &self.rows[self.at];
        if i == r.at {
            return;
        }
        self.note = settings::choose(r, i)
            .err()
            .map_or(String::new(), |e| format!("{}: {e}", self.look.t.not_saved));
        link::send(bg, "reload");
        self.refresh();
    }
}

static LEAVE: AtomicBool = AtomicBool::new(false);
extern "C" fn on_leave(_: i32) {
    LEAVE.store(true, Ordering::Relaxed);
}
extern "C" fn on_resize(_: i32) {}

struct Term(libc::termios);

impl Term {
    fn open() -> Term {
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
    fn size() -> (usize, usize) {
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
    fn is_light() -> bool {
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

fn light(answer: &str) -> bool {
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

fn put(s: &str) {
    let mut o = std::io::stdout().lock();
    let _ = o.write_all(s.as_bytes()).and_then(|_| o.flush());
}
fn pollfd(fd: i32) -> libc::pollfd {
    libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    }
}
fn ready(p: &mut [libc::pollfd], ms: i32) -> bool {
    unsafe { libc::poll(p.as_mut_ptr(), p.len() as _, ms) > 0 }
}

#[derive(PartialEq, Debug)]
enum Key {
    Char(char),
    Up,
    Down,
    Left,
    Right,
    Click(usize, usize),
}

fn keys(b: &[u8]) -> Vec<Key> {
    let (mut o, mut i) = (Vec::new(), 0);
    while i < b.len() {
        if b[i] == 27 && matches!(b.get(i + 1), Some(b'[' | b'O')) {
            let end = (i + 2..b.len())
                .find(|&j| b[j] >= 0x40)
                .unwrap_or(b.len() - 1);
            if end == i + 2 {
                o.extend(match b[end] {
                    b'A' => Some(Key::Up),
                    b'B' => Some(Key::Down),
                    b'C' => Some(Key::Right),
                    b'D' => Some(Key::Left),
                    _ => None,
                });
            } else if b[i + 2] == b'<' && b[end] == b'M' {
                let v: Vec<usize> = String::from_utf8_lossy(&b[i + 3..end])
                    .split(';')
                    .filter_map(|n| n.parse().ok())
                    .collect();
                o.extend(match v[..] {
                    [0, x, y] if x > 0 && y > 0 => Some(Key::Click(x - 1, y - 1)),
                    [64, ..] => Some(Key::Up),
                    [65, ..] => Some(Key::Down),
                    _ => None,
                });
            }
            i = end + 1;
        } else {
            o.push(Key::Char(b[i] as char));
            i += 1;
        }
    }
    o
}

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

#[cfg(test)]
mod tests {
    use super::*;
    fn bare(s: &str) -> String {
        let (mut o, mut c) = (String::new(), s.chars());
        while let Some(x) = c.next() {
            if x == '\x1b' {
                for y in c.by_ref() {
                    if y.is_ascii_alphabetic() {
                        break;
                    }
                }
            } else {
                o.push(x);
            }
        }
        o
    }
    fn ui(min: bool, page: usize, s: Status) -> Ui {
        ui_in("en", min, page, s)
    }
    fn ui_in(language: &str, min: bool, page: usize, s: Status) -> Ui {
        let c = Config::parse(&format!(
            "slouch_after = 45\ncamera = HD: HD\nlanguage = {language}"
        ))
        .0;
        Ui {
            look: Look {
                exact: true,
                light: false,
                min,
                t: c.text(),
            },
            s: Some(s),
            page,
            rows: rows(&c, &["HD: HD".into()], false),
            at: 0,
            week: stats::week(),
            line: stats::timeline(),
            note: String::new(),
        }
    }
    fn status(slump: f32, side: bool) -> Status {
        let day = stats::Day {
            date: "2026-12-31".into(),
            upright: 5400.0,
            slouch: 1800.0,
            ..Default::default()
        };
        Status {
            kind: if slump > 1.0 {
                Kind::Slouch
            } else {
                Kind::Upright
            },
            label: "Word".into(),
            why: "Why".into(),
            dev: Some((slump, 0.25)),
            side,
            blinks: "off".into(),
            rest: Some(75.0),
            day,
        }
    }

    #[test]
    fn every_page_fits_every_terminal() {
        for (min, page, w, h) in (0..3).flat_map(|p| {
            [
                (174, 42),
                (80, 24),
                (40, 40),
                (40, 31),
                (60, 15),
                (10, 2),
                (1, 1),
            ]
            .into_iter()
            .flat_map(move |(w, h)| [(true, p, w, h), (false, p, w, h)])
        }) {
            for s in [
                status(0.2, false),
                status(9.0, true),
                Status {
                    dev: None,
                    ..status(0.0, false)
                },
            ] {
                let id = ui_in("id", min, page, s.clone()).draw(w, h);
                assert!(
                    id.len() == h && (w != 80 || id.iter().all(|l| bare(l).chars().count() <= 80)),
                    "{min} {page} too wide in Indonesian"
                );
                let o = ui(min, page, s).draw(w, h);
                assert_eq!(o.len(), h, "{min} {page} {w}x{h}");
                if w > 1 {
                    assert!(
                        o.iter()
                            .any(|l| l.contains(if page == 0 { "p pause" } else { "q close" })),
                        "{min} {page} {w}x{h} keys"
                    );
                }
                if w == 80 {
                    assert!(
                        o.iter().all(|l| bare(l).chars().count() <= 80),
                        "{min} {page} too wide"
                    );
                }
            }
        }
    }

    #[test]
    fn monitor_shows_the_level_the_limits_and_the_side_view() {
        let o = ui(false, 0, status(1.5, true))
            .draw(80, 24)
            .iter()
            .map(|l| bare(l))
            .collect::<Vec<_>>()
            .join("\n");
        println!("{o}");
        for t in [
            "▀▀▀",
            "WORD",
            "past limit",
            "can't be judged from the side",
            "75%",
            "1:15",
            "p pause",
        ] {
            assert!(o.contains(t), "{t}");
        }
        assert!(!ui(true, 0, status(0.1, false))
            .draw(80, 24)
            .concat()
            .contains('▀'));
        let l = Look {
            exact: true,
            light: false,
            min: true,
            t: &text::EN,
        };
        for v in [-1.0, 0.0, 0.5, 1.0, 1.05, 1.1, 1.5, 2.0, 9.0] {
            assert_eq!(bare(&bar(l, v)).chars().count(), 20, "{v}");
        }
    }

    #[test]
    fn settings_show_values_written_by_hand() {
        let o = ui(true, 2, status(0.0, false))
            .draw(80, 24)
            .iter()
            .map(|l| bare(l))
            .collect::<Vec<_>>()
            .join("\n");
        println!("{o}");
        assert!(
            o.contains("[45 s]")
                && o.contains("[HD]")
                && o.contains("[Normal]")
                && o.contains("› Theme")
        );
    }

    #[test]
    fn tabs_and_keys_stay_put() {
        for (min, w, h) in [
            (false, 80, 24),
            (true, 80, 24),
            (false, 174, 42),
            (true, 174, 42),
            (false, 60, 40),
            (false, 60, 15),
        ] {
            let at = |page, t: &str| {
                ui(min, page, status(0.1, false))
                    .draw(w, h)
                    .iter()
                    .map(|l| bare(l))
                    .enumerate()
                    .find_map(|(y, l)| Some((l.find(t)?, y)))
                    .unwrap()
            };
            for t in ["1 Monitor", "q close", "Q stop"] {
                assert!((1..3).all(|p| at(p, t) == at(0, t)), "{t} moves at {w}x{h}");
            }
        }
    }

    #[test]
    fn both_languages_fit_their_columns_and_use_the_same_keys() {
        let all = |l| ui_in(l, true, 2, status(0.0, false));
        for u in [all("en"), all("id")] {
            for r in &u.rows {
                assert!(
                    r.name.chars().count() <= 18 && r.help.chars().count() <= 58,
                    "{}: {}",
                    r.name,
                    r.help
                );
            }
            for k in [u.look.t.slouch, u.look.t.tilt] {
                assert!(k.len() < 8, "{k}");
            }
            for k in [u.look.t.blinks, u.look.t.upright_today, u.look.t.next_break] {
                assert!(k.len() < 16, "{k}");
            }
        }
        let keys = |t: &Text| {
            [t.k_close, t.k_stop, t.k_calibrate, t.k_pause, t.k_resume].map(|k| k.as_bytes()[0])
        };
        assert_eq!(keys(&text::EN), keys(&text::ID));
        assert_eq!(keys(&text::EN), *b"qQcpp");
    }

    #[test]
    fn timeline_fits_and_lines_up_with_its_hours() {
        let l = Look {
            exact: true,
            light: false,
            min: true,
            t: &text::EN,
        };
        let mut day = vec![b'.'; 1440];
        assert_eq!(bare(&timeline(l, &day, 60)[0]), "nothing yet");
        day[9 * 60 + 20..11 * 60].fill(b'u');
        day[10 * 60..10 * 60 + 10].fill(b's');
        day[10 * 60 + 30..10 * 60 + 50].fill(b'a');
        let [track, hours] = timeline(l, &day, 60);
        assert_eq!(
            bare(&hours),
            "09:00          09:30          10:00          10:30"
        );
        assert_eq!(
            bare(&track),
            " ".repeat(10) + &"━".repeat(35) + &"─".repeat(10) + &"━".repeat(5)
        );
        assert_eq!(track.matches("\x1b[91m").count(), 5);
        day.fill(b'u');
        for w in [48, 60, 78] {
            assert!(bare(&timeline(l, &day, w)[0]).chars().count() <= w);
        }
        let full = stats::Day {
            upright: 9e4,
            slouch: 9e4,
            tilted: 9e4,
            blinks: 900.0,
            blink_secs: 900.0,
            ..Default::default()
        };
        let page = summary(
            Look { t: &text::ID, ..l },
            &vec![(0, 31, Some(full)); 7],
            &day,
            60,
        );
        assert!(
            page.len() <= 13 && page.iter().all(|l| bare(l).chars().count() <= 60),
            "{page:?}"
        );
    }

    #[test]
    fn clicks_land_on_what_is_drawn() {
        for (min, w, h) in [
            (false, 80, 24),
            (true, 80, 24),
            (false, 174, 42),
            (true, 174, 42),
            (false, 60, 40),
        ] {
            for page in 0..3 {
                let u = ui(min, page, status(0.1, false));
                let lines: Vec<String> = u.draw(w, h).iter().map(|l| bare(l)).collect();
                let line = |t: &str| {
                    lines
                        .iter()
                        .position(|l| l.contains(t))
                        .unwrap_or_else(|| panic!("{t} not drawn"))
                };
                let click = |t: &str| {
                    let y = line(t);
                    u.click(
                        lines[y][..lines[y].find(t).unwrap()].chars().count(),
                        y,
                        w,
                        h,
                    )
                };
                assert_eq!(
                    (click("1 Monitor"), click("3 Settings")),
                    (Click::Key('1'), Click::Key('3'))
                );
                assert_eq!(
                    (
                        click("q close"),
                        click("Q stop"),
                        u.click(w - 1, line("q close"), w, h),
                        u.click(0, 0, w, h)
                    ),
                    (
                        Click::Key('q'),
                        Click::Key('Q'),
                        Click::Nothing,
                        Click::Nothing
                    )
                );
                if page == 0 {
                    assert_eq!(
                        (click("c cal"), click("upright today")),
                        (Click::Key('c'), Click::Nothing)
                    );
                }
                if page < 2 {
                    continue;
                }
                assert_eq!(
                    (click("↑↓"), click("Theme")),
                    (Click::Nothing, Click::Setting(0, None))
                );
                for (i, r) in u.rows.iter().enumerate() {
                    let y = line(r.name);
                    let start = u.frame(w, h).0 + 21;
                    for (j, (t, _)) in r.choices.iter().enumerate() {
                        let from = lines[y].char_indices().nth(start).unwrap().0;
                        let at = start + lines[y][from..].find(t.as_str()).unwrap();
                        assert_eq!(
                            u.click(at, y, w, h),
                            Click::Setting(i, Some(j)),
                            "{} {t}",
                            r.name
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn keys_and_terminal_answers() {
        assert_eq!(
            keys(b"\x1b[<0;12;3M\x1b[<0;12;3m\x1b[<65;1;1Mq"),
            [Key::Click(11, 2), Key::Down, Key::Char('q')]
        );
        assert_eq!(
            keys(b"q\x1b[A\x1bOB\x1b[1;5C\x1b[3~\x1b3"),
            [
                Key::Char('q'),
                Key::Up,
                Key::Down,
                Key::Char('\x1b'),
                Key::Char('3')
            ]
        );
        assert!(
            light("\x1b]11;rgb:ffff/ffff/dddd\x07\x1b[?62c")
                && !light("\x1b]11;rgb:1e/1e/1e\x1b\\")
                && !light("\x1b[?6c")
        );
    }
}
