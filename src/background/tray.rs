use crate::{
    link::{self, Cmd, Kind},
    text::Text,
};
use ksni::{menu::StandardItem, MenuItem};
use std::sync::mpsc::Sender;

pub struct Icon {
    pub kind: Kind,
    pub min: bool,
    pub state: String,
    pub today: String,
    pub paused: bool,
    pub t: &'static Text,
    pub tx: Sender<Cmd>,
}

impl ksni::Tray for Icon {
    fn id(&self) -> String {
        "jejeg".into()
    }
    fn title(&self) -> String {
        format!("Jejeg: {}", self.state)
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![picture(self.kind, self.min)]
    }
    fn activate(&mut self, _: i32, _: i32, token: Option<String>) {
        link::open_window(token);
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        let info = |label: String| {
            StandardItem {
                label,
                enabled: false,
                ..Default::default()
            }
            .into()
        };
        let item = |label: &str, cmd: fn() -> Cmd| {
            StandardItem {
                label: label.into(),
                activate: Box::new(move |t: &mut Self, _| {
                    let _ = t.tx.send(cmd());
                }),
                ..Default::default()
            }
            .into()
        };
        let open = StandardItem {
            label: self.t.open.into(),
            activate: Box::new(|_: &mut Self, _| {
                link::open_window(None);
            }),
            visible: link::window_program().is_some(),
            ..Default::default()
        }
        .into();
        vec![
            open,
            info(self.state.clone()),
            info(format!("{}: {}", self.t.today, self.today)),
            MenuItem::Separator,
            item(
                if self.paused {
                    self.t.resume
                } else {
                    self.t.pause
                },
                || Cmd::Pause,
            ),
            item(self.t.calibrate, || Cmd::Calibrate),
            MenuItem::Separator,
            item(self.t.quit, || Cmd::Quit),
        ]
    }
}

fn picture(kind: Kind, min: bool) -> ksni::Icon {
    const N: i32 = 64;
    let (glass, bubble): ([u8; 3], [u8; 3]) = match kind {
        Kind::Slouch if min => ([255, 107, 102], [255, 107, 102]),
        _ if min => ([224, 224, 224], [224, 224, 224]),
        Kind::Upright => ([207, 227, 59], [28, 27, 25]),
        Kind::Slouch => ([225, 60, 50], [255, 255, 255]),
        Kind::Tilt => ([242, 183, 5], [28, 27, 25]),
        _ => ([138, 144, 150], [28, 27, 25]),
    };
    let faint = min && matches!(kind, Kind::Away | Kind::Paused | Kind::Other);
    let inside = |d: f32| (d + 0.5).clamp(0.0, 1.0);
    let data = (0..N * N)
        .flat_map(|i| {
            let (x, y) = ((i % N) as f32 - 31.5, (i / N) as f32 - 31.5);
            let far = x.hypot(y);
            let g = if min {
                inside(29.0 - far) * inside(far - 23.0)
            } else {
                inside(29.0 - far)
            };
            let b = match kind {
                Kind::Upright => inside(11.0 - far),
                Kind::Slouch => inside(10.0 - x.hypot(y - if min { 11.0 } else { 15.0 })),
                Kind::Tilt => inside(10.0 - (x - if min { 11.0 } else { 15.0 }).hypot(y)),
                Kind::Paused => inside(3.5 - (x.abs() - 7.5).abs()) * inside(11.0 - y.abs()),
                Kind::Away | Kind::Other => 0.0,
            };
            let c = |k: usize| (glass[k] as f32 * (1.0 - b) + bubble[k] as f32 * b) as u8;
            [
                (g.max(b) * if faint { 150.0 } else { 255.0 }) as u8,
                c(0),
                c(1),
                c(2),
            ]
        })
        .collect();
    ksni::Icon {
        width: N,
        height: N,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_state_has_its_own_icon() {
        for min in [false, true] {
            let all: Vec<_> = [
                Kind::Upright,
                Kind::Slouch,
                Kind::Tilt,
                Kind::Away,
                Kind::Paused,
            ]
            .iter()
            .map(|k| picture(*k, min).data)
            .collect();
            for (i, a) in all.iter().enumerate() {
                assert!(a.len() == 64 * 64 * 4 && !all[..i].contains(a));
                if let Ok(d) = std::env::var("JEJEG_ICONS") {
                    std::fs::write(format!("{d}/{}{i}.argb", if min { "m" } else { "j" }), a)
                        .unwrap();
                }
            }
        }
    }
}
