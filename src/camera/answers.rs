use crate::posture::State;


pub struct Answer {
    pub t: f32,
    pub state: State,
    pub v: Option<[f32; 5]>,
}

impl Answer {
    pub fn line(&self) -> String {
        let v = self
            .v
            .map_or("none".into(), |v| v.map(|x| format!("{x:.4}")).join(" "));
        format!("{:.3} {:?} {v}\n", self.t, self.state)
    }
    pub fn parse(l: &str) -> Option<Answer> {
        let mut p = l.split(' ');
        let t = p.next()?.parse().ok()?;
        let name = p.next()?;
        let state = [State::Upright, State::Slouch, State::Lean, State::Away]
            .into_iter()
            .find(|s| format!("{s:?}") == name)?;
        let v: Option<Vec<f32>> = p.map(|x| x.parse().ok()).collect();
        Some(Answer {
            t,
            state,
            v: v.and_then(|v| v.try_into().ok()),
        })
    }
}

pub fn compare(base: &[Answer], new: &[Answer]) {
    let (mut same, mut lost, mut found, mut n, mut sum, mut max) =
        (0, 0, 0, 0f32, [0f32; 5], [0f32; 5]);
    let mut differ: Vec<(f32, f32, State, State)> = Vec::new();
    let mut open = false;
    for b in base {
        let a = &new[new
            .partition_point(|a| a.t <= b.t + 0.001)
            .saturating_sub(1)];
        if a.state == b.state {
            same += 1;
            open = false;
        } else {
            match differ.last_mut() {
                Some(l) if open && (l.2, l.3) == (b.state, a.state) => l.1 = b.t,
                _ => differ.push((b.t, b.t, b.state, a.state)),
            }
            open = true;
        }
        match (b.v, a.v) {
            (Some(x), Some(y)) => {
                n += 1.0;
                for i in 0..5 {
                    let d = (x[i] - y[i]).abs();
                    sum[i] += d;
                    max[i] = max[i].max(d);
                }
            }
            (Some(_), None) => lost += 1,
            (None, Some(_)) => found += 1,
            _ => {}
        }
    }
    println!(
        "\nCompared with the base:\n  same state         {:.1}% of the time",
        same as f32 / base.len() as f32 * 100.0
    );
    println!(
        "  face lost / newly found   {lost} / {found} of {} checks",
        base.len()
    );
    for (i, name) in [
        "slouch score",
        "tilt (deg)",
        "eye height (px)",
        "face size (px)",
        "nose",
    ]
    .iter()
    .enumerate()
    {
        println!(
            "  {name:18} differs {:.3} on average, {:.3} at most",
            sum[i] / n.max(1.0),
            max[i]
        );
    }
    if !differ.is_empty() {
        println!("  different at:");
    }
    for (a, b, was, now) in differ.iter().take(20) {
        println!("    {a:.1}-{b:.1} s   {was:?} -> {now:?}");
    }
    if differ.len() > 20 {
        println!("    ... and {} more", differ.len() - 20);
    }
}
