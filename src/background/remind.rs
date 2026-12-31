use crate::{posture::State, settings::config::Config};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Reminder {
    Slouch,
    Tilt,
    Blink,
    Twenty,
}

const REPEAT: f32 = 300.0;
const GAP: f32 = 60.0;
const BLINK_COOLDOWN: f32 = 600.0;
const TWENTY_EVERY: f32 = 1200.0;
const AWAY_RESET: f32 = 300.0;

pub struct Reminders {
    bent: f32,
    since_posture: f32,
    told: bool,
    low: f32,
    since_blink: f32,
    screen: f32,
    away: f32,
}

impl Reminders {
    pub fn new() -> Self {
        Reminders {
            bent: 0.0,
            since_posture: f32::MAX,
            told: false,
            low: 0.0,
            since_blink: f32::MAX,
            screen: 0.0,
            away: 0.0,
        }
    }

    pub fn until_break(&self) -> f32 {
        (TWENTY_EVERY - self.screen).max(0.0)
    }

    pub fn step(&mut self, dt: f32, state: State, rate: Option<f32>, c: &Config) -> Vec<Reminder> {
        let mut out = Vec::new();
        self.since_posture += dt;
        self.since_blink += dt;

        if matches!(state, State::Slouch | State::Lean) {
            self.bent += dt;
            if self.bent >= c.slouch_after
                && self.since_posture >= if self.told { REPEAT } else { GAP }
            {
                out.push(if state == State::Slouch {
                    Reminder::Slouch
                } else {
                    Reminder::Tilt
                });
                (self.since_posture, self.told) = (0.0, true);
            }
        } else {
            (self.bent, self.told) = (0.0, false);
        }

        if rate.is_some_and(|r| r < c.blink_min) {
            self.low += dt;
            if self.low >= 60.0 && self.since_blink >= BLINK_COOLDOWN {
                out.push(Reminder::Blink);
                self.since_blink = 0.0;
            }
        } else {
            self.low = 0.0;
        }

        if state == State::Away {
            self.away += dt;
            if self.away >= AWAY_RESET {
                self.screen = 0.0;
            }
        } else {
            self.away = 0.0;
            self.screen += dt;
            if c.twenty && self.screen >= TWENTY_EVERY {
                out.push(Reminder::Twenty);
                self.screen = 0.0;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(
        r: &mut Reminders,
        state: State,
        rate: Option<f32>,
        secs: usize,
    ) -> Vec<(usize, Reminder)> {
        let c = Config::parse("").0;
        (1..=secs)
            .flat_map(|t| {
                r.step(1.0, state, rate, &c)
                    .into_iter()
                    .map(move |k| (t, k))
            })
            .collect()
    }

    #[test]
    fn slouch_waits_repeats_and_never_spams() {
        let mut r = Reminders::new();
        assert_eq!(
            run(&mut r, State::Slouch, None, 400),
            [(30, Reminder::Slouch), (330, Reminder::Slouch)]
        );
        let mut r = Reminders::new();
        run(&mut r, State::Slouch, None, 29);
        assert_eq!(run(&mut r, State::Upright, None, 1), []);
        assert_eq!(
            run(&mut r, State::Slouch, None, 35),
            [(30, Reminder::Slouch)]
        );
        run(&mut r, State::Upright, None, 1);
        assert_eq!(run(&mut r, State::Lean, None, 60), [(54, Reminder::Tilt)]);
    }

    #[test]
    fn twenty_minutes_of_screen_time_reset_by_a_long_walk() {
        let mut r = Reminders::new();
        assert_eq!(
            run(&mut r, State::Upright, None, 1300),
            [(1200, Reminder::Twenty)]
        );
        run(&mut r, State::Away, None, 299);
        assert_eq!(
            run(&mut r, State::Upright, None, 1100),
            [(1100, Reminder::Twenty)]
        );
        run(&mut r, State::Away, None, 300);
        assert_eq!(run(&mut r, State::Upright, None, 1199), []);
    }

    #[test]
    fn low_blink_rate_needs_a_minute_and_has_a_cooldown() {
        let mut r = Reminders::new();
        assert_eq!(
            run(&mut r, State::Upright, Some(4.0), 700),
            [(60, Reminder::Blink), (660, Reminder::Blink)]
        );
        assert_eq!(
            run(&mut Reminders::new(), State::Upright, Some(12.0), 700),
            []
        );
    }
}
