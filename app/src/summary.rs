use crate::{format::*, *};
use jejeg::{settings::config::Config, stats};
use slint::SharedString;

pub fn show_summary(ui: &App, c: &Config, today: Option<&stats::Day>) {
    let t = c.text();
    let mut week = stats::week();
    if let (Some(last), Some(d)) = (week.last_mut(), today) {
        last.2 = Some(d.clone());
    }
    if let Some((_, _, day)) = week.last() {
        let d = day.clone().unwrap_or_default();
        ui.set_today_names(list(
            [t.upright_col, t.slouching_row, t.tilted_row, t.blinks]
                .map(big)
                .into(),
        ));
        let values = [
            percent(&d).map_or_else(dash, |p| format!("{p:.0}%")),
            stats::time(d.slouch, t),
            stats::time(d.tilted, t),
            if d.blink_secs >= 60.0 {
                format!("{:.0} {}", d.blinks / d.blink_secs * 60.0, t.per_min)
            } else {
                dash()
            },
        ];
        ui.set_today_values(list(values.map(SharedString::from).into()));
    }
    let n = week.len();
    ui.set_week(list(
        week.iter()
            .enumerate()
            .map(|(i, (wday, mday, d))| {
                let p = d.as_ref().and_then(percent);
                DayRow {
                    name: format!("{} {mday}", t.days[*wday]).into(),
                    percent: p.map_or(-1, |p| p.round() as i32),
                    watched: p
                        .map_or(String::new(), |_| {
                            stats::time(d.as_ref().unwrap().seen(), t)
                        })
                        .into(),
                    today: i + 1 == n,
                }
            })
            .collect(),
    ));
    let (runs, hours) = timeline(&stats::timeline());
    ui.set_runs(list(runs));
    ui.set_hours(list(hours));
}

fn timeline(line: &[u8]) -> (Vec<Run>, Vec<Hour>) {
    let watched = |m: &u8| *m != b'.';
    let (Some(first), Some(last)) = (
        line.iter().position(watched),
        line.iter().rposition(watched),
    ) else {
        return Default::default();
    };
    let fit = |label: usize| (first / label * label, (last / label + 1) * label);
    let label = [15, 30, 60, 120, 180]
        .into_iter()
        .find(|l| {
            let (a, b) = fit(*l);
            (b - a) / l <= 9
        })
        .unwrap_or(180);
    let (from, to) = fit(label);
    let at = |m: usize| (m - from) as f32 / (to - from) as f32;
    let mut runs = Vec::new();
    let mut m = from;
    while m < to {
        let end = (m..to).find(|i| line[*i] != line[m]).unwrap_or(to);
        if let Some(kind) = b"usa".iter().position(|c| *c == line[m]) {
            runs.push(Run {
                from: at(m),
                to: at(end),
                kind: kind as i32,
            });
        }
        m = end;
    }
    (
        runs,
        (from..to)
            .step_by(label)
            .map(|m| Hour {
                at: at(m),
                name: format!("{:02}:{:02}", m / 60, m % 60).into(),
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeline_covers_the_watched_part() {
        let mut d = vec![b'.'; 1440];
        assert!(timeline(&d).0.is_empty());
        d[9 * 60..10 * 60].fill(b'u');
        d[9 * 60 + 30..9 * 60 + 45].fill(b's');
        let (r, h) = timeline(&d);
        assert_eq!(
            r.iter().map(|r| (r.from, r.to, r.kind)).collect::<Vec<_>>(),
            [(0.0, 0.5, 0), (0.5, 0.75, 1), (0.75, 1.0, 0)]
        );
        assert_eq!((h.len(), h[0].name.as_str()), (4, "09:00"));
        d.fill(b'a');
        assert_eq!(timeline(&d).1.len(), 8);
    }
}
