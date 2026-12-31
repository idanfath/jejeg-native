use crate::{
    config::data_dir,
    posture::State,
    text::{Text, EN},
};
use std::{fs, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Day {
    pub date: String,
    pub upright: f32,
    pub slouch: f32,
    pub tilted: f32,
    pub away: f32,
    pub blinks: f32,
    pub blink_secs: f32,
}

impl Day {
    pub fn parse(l: &str) -> Option<Day> {
        let mut p = l.split(' ');
        let date = p.next()?.to_string();
        let v: Vec<f32> = p.map(|x| x.parse().ok()).collect::<Option<_>>()?;
        match v[..] {
            [upright, slouch, tilted, away, blinks, blink_secs] => Some(Day {
                date,
                upright,
                slouch,
                tilted,
                away,
                blinks,
                blink_secs,
            }),
            _ => None,
        }
    }
    pub fn line(&self) -> String {
        format!(
            "{} {:.0} {:.0} {:.0} {:.0} {:.0} {:.0}",
            self.date,
            self.upright,
            self.slouch,
            self.tilted,
            self.away,
            self.blinks,
            self.blink_secs
        )
    }
    pub fn seen(&self) -> f32 {
        self.upright + self.slouch + self.tilted
    }

    pub fn summary(&self, t: &Text) -> String {
        if self.seen() < 60.0 {
            return t.nothing_yet.into();
        }
        format!(
            "{}, {:.0}% {}",
            time(self.seen(), t),
            self.upright / self.seen() * 100.0,
            t.upright_col
        )
    }
}

pub fn time(s: f32, t: &Text) -> String {
    let m = (s / 60.0) as u32;
    if m < 60 {
        format!("{m} {}", t.minute)
    } else {
        format!("{} {} {:02} {}", m / 60, t.hour, m % 60, t.minute)
    }
}

fn today() -> String {
    date(0).0
}

fn date(ago: i32) -> (String, usize, i32) {
    unsafe {
        let (now, mut t) = (libc::time(std::ptr::null_mut()), std::mem::zeroed());
        libc::localtime_r(&now, &mut t);
        (t.tm_mday, t.tm_hour) = (t.tm_mday - ago, 12);
        libc::mktime(&mut t);
        (
            format!(
                "{:04}-{:02}-{:02}",
                t.tm_year + 1900,
                t.tm_mon + 1,
                t.tm_mday
            ),
            t.tm_wday as usize,
            t.tm_mday,
        )
    }
}

pub fn week() -> Vec<(usize, i32, Option<Day>)> {
    let all = load();
    (0..7)
        .rev()
        .map(|ago| {
            let (d, wday, mday) = date(ago);
            (wday, mday, all.iter().find(|x| x.date == d).cloned())
        })
        .collect()
}

fn path() -> PathBuf {
    data_dir().join("days")
}
fn load() -> Vec<Day> {
    fs::read_to_string(path())
        .unwrap_or_default()
        .lines()
        .filter_map(Day::parse)
        .collect()
}

const MINUTES: usize = 1440;

fn timeline_path() -> PathBuf {
    data_dir().join("today")
}

pub fn timeline() -> Vec<u8> {
    let text = fs::read_to_string(timeline_path()).unwrap_or_default();
    match text.trim_end().split_once(' ') {
        Some((d, t)) if d == today() && t.len() == MINUTES => t.into(),
        _ => vec![b'.'; MINUTES],
    }
}

fn minute() -> usize {
    unsafe {
        let (now, mut t) = (libc::time(std::ptr::null_mut()), std::mem::zeroed());
        libc::localtime_r(&now, &mut t);
        (t.tm_hour * 60 + t.tm_min) as usize
    }
}

fn write(p: PathBuf, text: String) {
    let tmp = p.with_extension("new");
    if let Err(e) = fs::create_dir_all(data_dir())
        .and_then(|_| fs::write(&tmp, text))
        .and_then(|_| fs::rename(&tmp, &p))
    {
        eprintln!("statistics not saved: {e}");
    }
}

pub struct Stats {
    pub day: Day,
    line: Vec<u8>,
    minute: usize,
    now: (f32, f32, f32),
}

impl Stats {
    pub fn new() -> Self {
        let d = today();
        Stats {
            day: load().into_iter().find(|x| x.date == d).unwrap_or(Day {
                date: d,
                ..Day::default()
            }),
            line: timeline(),
            minute: 0,
            now: Default::default(),
        }
    }

    pub fn add(&mut self, dt: f32, state: State, blinks: f32, blink_secs: f32) {
        *match state {
            State::Upright => &mut self.day.upright,
            State::Slouch => &mut self.day.slouch,
            State::Lean => &mut self.day.tilted,
            State::Away => &mut self.day.away,
        } += dt;
        self.day.blinks += blinks;
        self.day.blink_secs += blink_secs;
        self.mark(minute(), dt, state);
    }

    fn mark(&mut self, minute: usize, dt: f32, state: State) {
        if minute < self.minute {
            self.save();
        }
        if minute != self.minute {
            (self.minute, self.now) = (minute, Default::default());
        }
        let (up, bent, away) = &mut self.now;
        *match state {
            State::Upright => up,
            State::Slouch | State::Lean => bent,
            State::Away => away,
        } += dt;
        self.line[minute] = if self.now.1 >= 20.0 {
            b's'
        } else if self.now.0 >= self.now.2 {
            b'u'
        } else {
            b'a'
        };
    }

    pub fn save(&mut self) {
        let mut all = load();
        match all.iter_mut().find(|d| d.date == self.day.date) {
            Some(d) => *d = self.day.clone(),
            None => all.push(self.day.clone()),
        }
        write(path(), all.iter().map(|d| d.line() + "\n").collect());
        write(
            timeline_path(),
            format!(
                "{} {}\n",
                self.day.date,
                String::from_utf8_lossy(&self.line)
            ),
        );
        if self.day.date != today() {
            *self = Stats::new();
        }
    }
}

pub fn print() {
    let all = load();
    if all.is_empty() {
        return println!("No statistics yet. They are collected by `jejeg run`.");
    }
    println!(
        "{:12}{:>13}{:>10}{:>13}{:>13}{:>14}",
        "day", "watched", "upright", "slouching", "tilted", "blinks/min"
    );
    for d in &all[all.len().saturating_sub(7)..] {
        let up = if d.seen() > 0.0 {
            format!("{:.0}%", d.upright / d.seen() * 100.0)
        } else {
            "-".into()
        };
        let blinks = if d.blink_secs >= 60.0 {
            format!("{:.0}", d.blinks / d.blink_secs * 60.0)
        } else {
            "-".into()
        };
        println!(
            "{:12}{:>13}{:>10}{:>13}{:>13}{:>14}",
            d.date,
            time(d.seen(), &EN),
            up,
            time(d.slouch, &EN),
            time(d.tilted, &EN),
            blinks
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_day_survives_the_file() {
        let d = Day {
            date: "2026-12-31".into(),
            upright: 3600.0,
            slouch: 1200.0,
            tilted: 0.0,
            away: 60.0,
            blinks: 40.0,
            blink_secs: 300.0,
        };
        assert_eq!(Day::parse(&d.line()), Some(d.clone()));
        assert_eq!(
            (d.summary(&EN), d.summary(&crate::text::ID)),
            (
                "1 h 20 min, 75% upright".into(),
                "1 jam 20 mnt, 75% tegak".into()
            )
        );
        let mut s = Stats {
            day: d,
            line: vec![b'.'; MINUTES],
            minute: 0,
            now: Default::default(),
        };
        for (m, secs, state) in [
            (600, 41.0, State::Upright),
            (600, 19.0, State::Slouch),
            (601, 40.0, State::Upright),
            (601, 20.0, State::Lean),
            (603, 9.0, State::Away),
        ] {
            s.mark(m, secs, state);
        }
        assert_eq!(&s.line[599..605], b".us.a.");
        assert_eq!(Day::parse("2026-12-31 1 2"), None);
        let (a, b) = (date(0), date(1));
        assert!((b.1 + 1) % 7 == a.1 && b.0 < a.0);
    }
}
