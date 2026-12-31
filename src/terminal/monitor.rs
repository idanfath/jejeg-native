use super::look::*;
use crate::link::{Kind, Status};

pub fn bar(l: Look, v: f32) -> String {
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

pub fn monitor(l: Look, s: &Status) -> Vec<String> {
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
