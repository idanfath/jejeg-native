use crate::text::Text;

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
