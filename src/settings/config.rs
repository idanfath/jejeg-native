use super::folders;
use crate::{
    background::sound,
    text::{self, Text},
};
use std::{fs, path::PathBuf};

pub const COLOURS: [&str; 3] = ["system", "light", "dark"];

#[derive(Clone, Debug, PartialEq)]
pub enum Blink {
    Off,
    On,
    Sample(f32, f32),
}

impl Blink {
    pub fn parse(v: &str) -> Option<Blink> {
        match v {
            "off" => Some(Blink::Off),
            "on" => Some(Blink::On),
            _ => {
                let (a, b) = v.split_once('/')?;
                let (a, b) = (a.parse().ok()?, b.parse().ok()?);
                (a > 0.0 && a < b).then_some(Blink::Sample(a, b))
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub camera: String,
    pub sensitivity: f32,
    pub slouch_after: f32,
    pub twenty: bool,
    pub blink: Blink,
    pub blink_min: f32,
    pub minimalist: bool,
    pub indonesian: bool,
    pub dnd: bool,
    pub sound: &'static str,
    pub colours: usize,
    pub titlebar: bool,
    pub tray: bool,
}

const DEFAULT: &str = "\
# Jejeg settings. Easiest to change in `jejeg`, page 3. After changing them here, stop Jejeg and start it again.

# webcam name from `jejeg cameras`; empty = the first one
camera =
# higher = reminds sooner; 0.75 relaxed, 1 normal, 1.35 strict
sensitivity = 1
# seconds of slouching or tilting before a reminder
slouch_after = 30
# every 20 minutes: look 6 m away for 20 seconds (on / off)
twenty = on
# count blinks: off, on, or 60/300 for 60 of every 300 seconds (lighter)
blink = off
# remind when blinking less often than this per minute
blink_min = 8
# look of the terminal screen: jejeg or minimalist
theme = jejeg
# en, id (Indonesian) or auto (the language of your computer)
language = auto
# show reminders even while Do Not Disturb is on (on / off)
dnd = off
# sound with every reminder: off, knock, bell, marimba or glass
sound = bell
# window: system, light or dark
colours = system
# window: buttons and pages in one bar (on), or the title bar of your desktop (off)
titlebar = on
# keep watching from the tray after the terminal screen is closed (on / off)
tray = on
";

impl Config {
    pub fn text(&self) -> &'static Text {
        if self.indonesian {
            &text::ID
        } else {
            &text::EN
        }
    }

    pub fn parse(text: &str) -> (Config, Vec<String>) {
        let mut c = Config {
            camera: String::new(),
            sensitivity: 1.0,
            slouch_after: 30.0,
            twenty: true,
            blink: Blink::Off,
            blink_min: 8.0,
            minimalist: false,
            indonesian: text::system_is_indonesian(),
            dnd: false,
            sound: "bell",
            colours: 0,
            titlebar: true,
            tray: true,
        };
        let mut bad = Vec::new();
        for line in text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            let (k, v) = line
                .split_once('=')
                .map_or((line, ""), |(k, v)| (k.trim(), v.trim()));
            let num = |lo: f32, hi: f32| v.parse::<f32>().ok().filter(|x| (lo..=hi).contains(x));
            let on = match v {
                "on" => Some(true),
                "off" => Some(false),
                _ => None,
            };
            let ok = match k {
                "camera" => {
                    c.camera = v.into();
                    true
                }
                "sensitivity" => num(0.2, 5.0).map(|x| c.sensitivity = x).is_some(),
                "slouch_after" => num(1.0, 3600.0).map(|x| c.slouch_after = x).is_some(),
                "blink_min" => num(1.0, 60.0).map(|x| c.blink_min = x).is_some(),
                "twenty" => on.map(|x| c.twenty = x).is_some(),
                "tray" => on.map(|x| c.tray = x).is_some(),
                "dnd" => on.map(|x| c.dnd = x).is_some(),
                "titlebar" => on.map(|x| c.titlebar = x).is_some(),
                "colours" => COLOURS
                    .iter()
                    .position(|n| *n == v)
                    .map(|n| c.colours = n)
                    .is_some(),
                "sound" => sound::NAMES
                    .iter()
                    .find(|n| **n == v)
                    .map(|n| c.sound = n)
                    .is_some(),
                "language" => match v {
                    "en" => {
                        c.indonesian = false;
                        true
                    }
                    "id" => {
                        c.indonesian = true;
                        true
                    }
                    "auto" => {
                        c.indonesian = text::system_is_indonesian();
                        true
                    }
                    _ => false,
                },
                "theme" => match v {
                    "jejeg" => {
                        c.minimalist = false;
                        true
                    }
                    "minimalist" => {
                        c.minimalist = true;
                        true
                    }
                    _ => false,
                },
                "blink" => Blink::parse(v).map(|x| c.blink = x).is_some(),
                _ => false,
            };
            if !ok {
                bad.push(line.to_string());
            }
        }
        (c, bad)
    }

    pub fn path() -> PathBuf {
        folders::config().join("config")
    }

    pub fn load() -> (Config, Vec<String>) {
        let p = Self::path();
        if !p.exists() {
            let _ = fs::create_dir_all(folders::config()).and_then(|_| fs::write(&p, DEFAULT));
        }
        Self::parse(&fs::read_to_string(&p).unwrap_or_default())
    }

    pub fn set(key: &str, value: &str) -> std::io::Result<()> {
        Self::load();
        fs::write(
            Self::path(),
            with(&fs::read_to_string(Self::path())?, key, value),
        )
    }
}

fn with(text: &str, key: &str, value: &str) -> String {
    let is = |l: &str| l.split_once('=').is_some_and(|(k, _)| k.trim() == key);
    let (mut out, mut found) = (String::new(), false);
    for l in text.lines() {
        if is(l) {
            if !found {
                out += &format!("{key} = {value}\n");
            }
            found = true;
        } else {
            out += l;
            out.push('\n');
        }
    }
    if !found {
        let all: Vec<&str> = DEFAULT.lines().collect();
        if let Some(i) = all.iter().position(|l| is(l)) {
            out += all[i - 1];
            out.push('\n');
        }
        out += &format!("{key} = {value}\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_file_is_valid_and_mistakes_are_reported() {
        let (c, bad) = Config::parse(DEFAULT);
        assert!(
            bad.is_empty()
                && c.camera.is_empty()
                && c.twenty
                && c.blink == Blink::Off
                && c.slouch_after == 30.0
        );
        let (c, bad) = Config::parse(
            "camera = HD Webcam: HD = x\nblink=60/300\nsensitivity = lots\ntwenty = off\nnope = 1",
        );
        assert_eq!(
            (c.camera.as_str(), c.blink, c.sensitivity, c.twenty),
            ("HD Webcam: HD = x", Blink::Sample(60.0, 300.0), 1.0, false)
        );
        assert_eq!(bad, ["sensitivity = lots", "nope = 1"]);
        assert_eq!(Blink::parse("300/60"), None);
    }

    #[test]
    fn changing_a_setting_keeps_the_rest_of_the_file() {
        assert_eq!(
            with("# mine\nblink=off\n\ncamera = a = b\n", "blink", "on"),
            "# mine\nblink = on\n\ncamera = a = b\n"
        );
        let old = with("# mine\nblink = off", "theme", "minimalist");
        assert!(
            old.starts_with("# mine\nblink = off\n# look")
                && old.ends_with("\ntheme = minimalist\n")
        );
        let (c, bad) = Config::parse(&with(DEFAULT, "tray", "off"));
        assert!(!c.tray && bad.is_empty());
        let (c, bad) =
            Config::parse("language = id\ndnd = on\nlanguage = xx\nsound = glass\nsound = loud");
        assert!(
            c.indonesian && c.dnd && c.sound == "glass" && bad == ["language = xx", "sound = loud"]
        );
    }
}
