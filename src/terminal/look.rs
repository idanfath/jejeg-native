use crate::text::Text;

pub type Ink = (u32, u8);

pub const FLUID: Ink = (0xCFE33B, 185);

pub const OLIVE: Ink = (0x6B7A00, 64);

pub const DARK: Ink = (0x1C1B19, 234);

pub const RIM: Ink = (0x4A4F54, 239);

pub const BUBBLE: Ink = (0xF6F8E4, 230);

pub const RED: Ink = (0xC81F18, 160);

pub const EMPTY: Ink = (0x8A9096, 245);

pub const TAPE: Ink = (0xF2B705, 214);

#[derive(Clone, Copy)]
pub struct Look {
    pub exact: bool,
    pub light: bool,
    pub min: bool,
    pub t: &'static Text,
}

impl Look {
    pub fn code(&self, layer: u8, (rgb, near): Ink) -> String {
        if self.exact {
            format!("{layer};2;{};{};{}", rgb >> 16, rgb >> 8 & 255, rgb & 255)
        } else {
            format!("{layer};5;{near}")
        }
    }
    pub fn ink(&self, c: Ink, s: &str) -> String {
        format!("\x1b[{}m{s}\x1b[0m", self.code(38, c))
    }
    pub fn chip(&self, s: &str) -> String {
        format!(
            "\x1b[1;{};{}m {s} \x1b[0m",
            self.code(48, FLUID),
            self.code(38, DARK)
        )
    }
    pub fn accent(&self, s: &str) -> String {
        if self.min {
            s.into()
        } else {
            self.ink(if self.light { OLIVE } else { FLUID }, s)
        }
    }
}

pub fn bold(s: &str) -> String {
    format!("\x1b[1m{s}\x1b[0m")
}

pub fn grey(s: &str) -> String {
    format!("\x1b[90m{s}\x1b[0m")
}

pub fn red(s: &str) -> String {
    format!("\x1b[91m{s}\x1b[0m")
}
