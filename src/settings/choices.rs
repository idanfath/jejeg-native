use crate::{
    background::sound,
    settings::{
        config::{Blink, Config},
        login,
    },
};

const LOGIN: &str = "login";

pub struct Row {
    pub name: &'static str,
    pub key: &'static str,
    pub help: &'static str,
    pub choices: Vec<(String, String)>,
    pub at: usize,
}

pub fn rows(c: &Config, webcams: &[String], login: bool) -> Vec<Row> {
    let t = c.text();
    let row =
        |(name, help): (&'static str, &'static str), key, choices: &[(&str, &str)], now: String| {
            let mut choices: Vec<(String, String)> = choices
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect();
            let at = choices
                .iter()
                .position(|(_, v)| *v == now)
                .unwrap_or_else(|| {
                    choices.insert(
                        0,
                        (
                            if key == "slouch_after" {
                                format!("{now} {}", t.second)
                            } else {
                                now.clone()
                            },
                            now,
                        ),
                    );
                    0
                });
            Row {
                name,
                key,
                help,
                choices,
                at,
            }
        };
    let on = |b: bool| if b { "on" } else { "off" }.to_string();
    let either: &[(&str, &str)] = &[(t.on, "on"), (t.off, "off")];
    let (s15, s30) = (format!("15 {}", t.second), format!("30 {}", t.second));
    let sounds: Vec<(&str, &str)> = t.sounds.into_iter().zip(sound::NAMES).collect();
    let [relaxed, normal, strict] = t.sensitivities;
    let cams: Vec<(&str, &str)> = webcams
        .iter()
        .map(|w| {
            (
                w.split(": ")
                    .next()
                    .filter(|s| webcams.iter().filter(|o| o.starts_with(*s)).count() == 1)
                    .unwrap_or(w),
                w.as_str(),
            )
        })
        .collect();
    let cam = if c.camera.is_empty() {
        webcams
            .first()
            .cloned()
            .unwrap_or_else(|| t.no_webcam.into())
    } else {
        c.camera.clone()
    };
    let blink = match c.blink {
        Blink::Off => "off".into(),
        Blink::On => "on".into(),
        Blink::Sample(a, b) => format!("{a}/{b}"),
    };
    vec![
        row(
            t.s_theme,
            "theme",
            &[("Jejeg", "jejeg"), (t.minimalist, "minimalist")],
            if c.minimalist { "minimalist" } else { "jejeg" }.into(),
        ),
        row(
            t.s_language,
            "language",
            &[("English", "en"), ("Indonesia", "id")],
            if c.indonesian { "id" } else { "en" }.into(),
        ),
        row(t.s_webcam, "camera", &cams, cam),
        row(
            t.s_sensitivity,
            "sensitivity",
            &[(relaxed, "0.75"), (normal, "1"), (strict, "1.35")],
            c.sensitivity.to_string(),
        ),
        row(
            t.s_after,
            "slouch_after",
            &[(&s15, "15"), (&s30, "30"), (t.one_minute, "60")],
            c.slouch_after.to_string(),
        ),
        row(
            t.s_blink,
            "blink",
            &[(t.off, "off"), (t.sampled, "60/300"), (t.always, "on")],
            blink,
        ),
        row(t.s_breaks, "twenty", either, on(c.twenty)),
        row(t.s_dnd, "dnd", either, on(c.dnd)),
        row(t.s_sound, "sound", &sounds, c.sound.into()),
        row(t.s_tray, "tray", either, on(c.tray)),
        row(t.s_login, LOGIN, either, on(login)),
    ]
}

pub fn window_rows(c: &Config) -> Vec<Row> {
    let t = c.text();
    let row =
        |(name, help): (&'static str, &'static str), key, choices: Vec<(&str, &str)>, at| Row {
            name,
            key,
            help,
            choices: choices
                .into_iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
            at,
        };
    vec![
        row(
            t.s_colours,
            "colours",
            t.colours
                .into_iter()
                .zip(crate::settings::config::COLOURS)
                .collect(),
            c.colours,
        ),
        row(
            t.s_titlebar,
            "titlebar",
            vec![(t.on, "on"), (t.off, "off")],
            !c.titlebar as usize,
        ),
    ]
}

pub fn choose(r: &Row, i: usize) -> std::io::Result<()> {
    if r.key == "sound" {
        sound::play(sound::NAMES[i]);
    }
    let v = &r.choices[i].1;
    if r.key == LOGIN {
        login::set(v == "on")
    } else {
        Config::set(r.key, v)
    }
}
