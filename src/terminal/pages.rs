use super::{
    level::{dial, DIAL},
    look::*,
    monitor::monitor,
    settings::settings,
    summary::{summary, Week},
};
use crate::{
    camera::webcams,
    link::{self, Status},
    settings::{
        choices::{self, rows, Row},
        config::Config,
        login,
    },
    text,
};
use std::os::unix::net::UnixStream;

#[derive(PartialEq, Debug)]
pub enum Click {
    Nothing,
    Key(char),
    Setting(usize, Option<usize>),
}

pub struct Ui {
    pub look: Look,
    pub s: Option<Status>,
    pub page: usize,
    pub rows: Vec<Row>,
    pub at: usize,
    pub week: Week,
    pub line: Vec<u8>,
    pub note: String,
}

impl Ui {
    pub fn dial_fits(&self, w: usize, h: usize) -> (bool, bool) {
        let beside = !self.look.min && w >= DIAL + 40 && h >= DIAL / 2 + 4;
        (
            beside,
            !self.look.min && !beside && w >= DIAL && h >= DIAL / 2 + 14,
        )
    }

    pub fn frame(&self, w: usize, h: usize) -> (usize, usize, usize, usize) {
        let wide = w.min(if self.look.min { 60 } else { 78 });
        let tall = match self.dial_fits(w, h) {
            (true, _) => DIAL / 2,
            (_, true) => DIAL / 2 + 10,
            _ => 13,
        }
        .min(h.saturating_sub(4));
        ((w - wide) / 2, h.saturating_sub(tall + 4) / 2, wide, tall)
    }

    pub fn draw(&self, w: usize, h: usize) -> Vec<String> {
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

    pub fn keys(&self) -> Vec<&'static str> {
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

    pub fn click(&self, x: usize, y: usize, w: usize, h: usize) -> Click {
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

    pub fn refresh(&mut self) {
        let c = Config::load().0;
        (self.look.min, self.look.t) = (c.minimalist, c.text());
        self.rows = rows(
            &c,
            &webcams::list()
                .into_iter()
                .map(|w| w.name)
                .collect::<Vec<_>>(),
            login::is_on(),
        );
        self.at = self.at.min(self.rows.len() - 1);
    }

    pub fn change(&mut self, by: isize, bg: &UnixStream) {
        let r = &self.rows[self.at];
        self.choose(
            (r.at as isize + by).rem_euclid(r.choices.len() as isize) as usize,
            bg,
        );
    }

    pub fn choose(&mut self, i: usize, bg: &UnixStream) {
        let r = &self.rows[self.at];
        if i == r.at {
            return;
        }
        self.note = choices::choose(r, i)
            .err()
            .map_or(String::new(), |e| format!("{}: {e}", self.look.t.not_saved));
        link::send(bg, "reload");
        self.refresh();
    }
}
