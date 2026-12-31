use super::look::*;
use crate::settings::choices::Row;

pub fn settings(l: Look, rows: &[Row], at: usize, note: &str) -> Vec<String> {
    let mut o: Vec<String> = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let here = i == at;
            let name = format!("{:19}", r.name);
            let mut s = if here {
                format!("{} {}", l.accent("›"), bold(&name))
            } else {
                format!("  {}", grey(&name))
            };
            for (j, (label, _)) in r.choices.iter().enumerate() {
                s += &match (j == r.at, l.min) {
                    (false, _) => grey(&format!(" {label} ")),
                    (true, true) => bold(&format!("[{label}]")),
                    (true, false) if here => l.chip(label),
                    (true, false) => format!("\x1b[1m{}", l.accent(&format!(" {label} "))),
                };
            }
            s
        })
        .collect();
    o.extend([
        String::new(),
        format!(
            "  {}",
            if note.is_empty() {
                grey(rows[at].help)
            } else {
                red(note)
            }
        ),
    ]);
    o
}
