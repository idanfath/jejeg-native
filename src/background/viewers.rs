use super::tray::Icon;
use crate::{
    link::{Kind, Status},
    text::Text,
};
use ksni::blocking::Handle;
use std::{io::Write, os::unix::net::UnixStream, time::Instant};

pub struct Viewer {
    pub id: usize,
    pub to: UnixStream,
    pub picture: bool,
    pub window: bool,
}

pub struct Out {
    pub tray: Handle<Icon>,
    pub min: bool,
    pub t: &'static Text,
    pub shown: (String, String, bool, bool, &'static str),
    pub viewers: Vec<Viewer>,
    pub pushed: Instant,
}

impl Out {
    pub fn show(&mut self, s: &Status, paused: bool) {
        let label = if s.kind == Kind::Other && s.label == self.t.no_picture {
            format!("{}: {}", s.label, s.why)
        } else {
            s.label.clone()
        };
        let now = (label, s.day.summary(self.t), paused, self.min, self.t.quit);
        let changed = now != self.shown;
        if changed {
            self.shown = now.clone();
            let (kind, text) = (s.kind, self.t);
            self.tray.update(|t| {
                t.t = text;
                t.kind = kind;
                t.state = now.0;
                t.today = now.1;
                t.paused = now.2;
                t.min = now.3;
            });
        }
        if changed || self.pushed.elapsed().as_millis() >= 190 {
            self.push(s);
        }
    }
    pub fn push(&mut self, s: &Status) {
        if self.viewers.is_empty() {
            return;
        }
        self.pushed = Instant::now();
        let line = s.line();
        self.viewers
            .retain_mut(|v| v.to.write_all(line.as_bytes()).is_ok());
    }
    pub fn wants_picture(&self) -> bool {
        self.viewers.iter().any(|v| v.picture)
    }
    pub fn picture(&mut self, rgb: &[u8], marks: Option<[f32; 3]>) {
        let [x, y, base] = marks.unwrap_or([-1.0; 3]);
        let mut line = format!("P {x:.3} {y:.3} {base:.3}\n").into_bytes();
        line.extend(rgb);
        self.viewers
            .retain_mut(|v| !v.picture || v.to.write_all(&line).is_ok());
    }
}
