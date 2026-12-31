use crate::text::Text;
use std::fs;

pub struct Webcam {
    pub name: String,
    pub path: String,
}

pub fn list() -> Vec<Webcam> {
    let mut v: Vec<(u32, String)> = fs::read_dir("/sys/class/video4linux")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let read = |f: &str| {
                fs::read_to_string(e.path().join(f))
                    .ok()
                    .map(|s| s.trim().to_string())
            };
            if read("index")? != "0" {
                return None;
            }
            Some((
                e.file_name()
                    .to_str()?
                    .strip_prefix("video")?
                    .parse()
                    .ok()?,
                read("name")?,
            ))
        })
        .collect();
    v.sort();
    let mut out: Vec<Webcam> = Vec::new();
    for (n, name) in v {
        let same = out
            .iter()
            .filter(|w| w.name == name || w.name.starts_with(&format!("{name} #")))
            .count();
        out.push(Webcam {
            name: if same > 0 {
                format!("{name} #{}", same + 1)
            } else {
                name
            },
            path: format!("/dev/video{n}"),
        });
    }
    out
}

pub fn pick(device: Option<&str>, name: &str, t: &Text) -> Result<Webcam, String> {
    let all = list();
    if let Some(d) = device {
        return Ok(all.into_iter().find(|w| w.path == d).unwrap_or(Webcam {
            name: d.into(),
            path: d.into(),
        }));
    }
    if name.is_empty() {
        return all.into_iter().next().ok_or(t.no_webcam.into());
    }
    all.into_iter()
        .find(|w| w.name == name)
        .ok_or(format!("{} {name}", t.not_connected))
}
