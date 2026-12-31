use crate::stats::Day;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Upright,
    Slouch,
    Tilt,
    Away,
    Paused,
    Other,
}

const KINDS: [Kind; 6] = [
    Kind::Upright,
    Kind::Slouch,
    Kind::Tilt,
    Kind::Away,
    Kind::Paused,
    Kind::Other,
];

#[derive(Clone, PartialEq, Debug)]
pub struct Status {
    pub kind: Kind,
    pub label: String,
    pub why: String,
    pub dev: Option<(f32, f32)>,
    pub side: bool,
    pub blinks: String,
    pub rest: Option<f32>,
    pub day: Day,
}

impl Status {
    pub fn line(&self) -> String {
        let clean = |s: &str| s.replace(['\t', '\n'], " ");
        let num = |v: Option<f32>| v.map_or("-".into(), |v| format!("{v:.3}"));
        [
            KINDS
                .iter()
                .position(|k| *k == self.kind)
                .unwrap()
                .to_string(),
            clean(&self.label),
            clean(&self.why),
            num(self.dev.map(|d| d.0)),
            num(self.dev.map(|d| d.1)),
            (self.side as u8).to_string(),
            clean(&self.blinks),
            num(self.rest),
            self.day.line(),
        ]
        .join("\t")
            + "\n"
    }
    pub fn parse(l: &str) -> Option<Status> {
        let v: Vec<&str> = l.trim_end_matches('\n').split('\t').collect();
        let [kind, label, why, slump, lean, side, blinks, rest, day] = v[..] else {
            return None;
        };
        let num = |s: &str| s.parse::<f32>().ok();
        Some(Status {
            kind: *KINDS.get(kind.parse::<usize>().ok()?)?,
            label: label.into(),
            why: why.into(),
            dev: num(slump).zip(num(lean)),
            side: side == "1",
            blinks: blinks.into(),
            rest: num(rest),
            day: Day::parse(day)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_status_survives_the_socket() {
        let day = Day {
            date: "2026-12-31".into(),
            upright: 90.0,
            ..Day::default()
        };
        let s = Status {
            kind: Kind::Tilt,
            label: "Tilted".into(),
            why: "a\tb\nc".into(),
            dev: Some((0.25, -1.5)),
            side: true,
            blinks: "14 per min".into(),
            rest: None,
            day,
        };
        assert_eq!(
            Status::parse(&s.line()),
            Some(Status {
                why: "a b c".into(),
                ..s
            })
        );
        assert_eq!(Status::parse("from another version"), None);
    }
}
