use super::look::*;
use crate::stats;

pub type Week = Vec<(usize, i32, Option<stats::Day>)>;

pub fn timeline(l: Look, line: &[u8], w: usize) -> [String; 2] {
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

pub fn summary(l: Look, week: &Week, line: &[u8], w: usize) -> Vec<String> {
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
