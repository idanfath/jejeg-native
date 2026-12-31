use crate::{
    background::{
        remind::Reminders,
        watcher::{Look, Watcher},
    },
    link::{Kind, Status},
    posture::{slouch_reason, State},
    settings::config::Config,
    stats::Day,
};

pub fn plain(kind: Kind, label: &str, why: &str, day: &Day) -> Status {
    Status {
        kind,
        label: label.into(),
        why: why.into(),
        dev: None,
        side: false,
        blinks: "—".into(),
        rest: None,
        day: day.clone(),
    }
}

pub fn describe(
    w: &Watcher,
    look: &Look,
    held: f32,
    remind: &Reminders,
    cfg: &Config,
    day: &Day,
) -> Status {
    let (tr, x, f) = (&w.session.tracker, cfg.text(), look.f.as_ref());
    let side = f.is_some_and(|f| f.facing < 0.5);
    let lasted = |why: &str| {
        format!(
            "{why} {} {}:{:02}",
            x.lasting,
            held as u32 / 60,
            held as u32 % 60
        )
    };
    let (kind, label, why) = match tr.state {
        State::Upright => (
            Kind::Upright,
            x.upright,
            if side { x.side } else { x.at_zero }.to_string(),
        ),
        State::Slouch => (
            Kind::Slouch,
            x.slouching,
            lasted(slouch_reason(f, &w.session.base, x)),
        ),
        State::Lean => (
            Kind::Tilt,
            x.tilted,
            lasted(if tr.smooth.is_some_and(|s| s.lean > 0.0) {
                x.tilt_right
            } else {
                x.tilt_left
            }),
        ),
        State::Away => (Kind::Away, x.away, x.no_face.to_string()),
    };
    let blinks = match &w.session.blinks {
        None => x.blinks_off.into(),
        Some(_) if side || f.is_none() => "—".into(),
        Some(b) => b
            .rate()
            .map_or(x.measuring.into(), |r| format!("{r:.0} {}", x.per_min)),
    };
    Status {
        kind,
        label: label.into(),
        why,
        dev: tr.smooth.map(|s| (s.slump, s.lean)),
        side,
        blinks,
        rest: cfg.twenty.then(|| remind.until_break()),
        day: day.clone(),
    }
}
