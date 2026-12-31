use super::folders::{self, home};
use crate::die;
use std::{fs, path::PathBuf};

fn file() -> PathBuf {
    home("XDG_CONFIG_HOME", ".config").join("autostart/jejeg.desktop")
}

pub fn is_on() -> bool {
    file().exists()
}

pub fn set(on: bool) -> std::io::Result<()> {
    let p = file();
    if !on {
        return if p.exists() {
            fs::remove_file(&p)
        } else {
            Ok(())
        };
    }
    start(&folders::program()?)
}

pub fn start(program: &std::path::Path) -> std::io::Result<()> {
    let p = file();
    let text = format!("[Desktop Entry]\nType=Application\nName=Jejeg\nComment=Posture reminders\nExec=\"{}\" run\n", program.display());
    fs::create_dir_all(p.parent().unwrap())?;
    fs::write(&p, text)
}

pub fn autostart(arg: Option<String>) {
    match arg.as_deref() {
        Some(a @ ("on" | "off")) => {
            set(a == "on").unwrap_or_else(|e| die(e));
            if a == "on" {
                println!("Jejeg will start when you log in ({})", file().display());
            } else {
                println!("Jejeg won't start when you log in");
            }
        }
        _ => println!(
            "start at login: {}\nchange it with: jejeg autostart on|off",
            if is_on() { "on" } else { "off" }
        ),
    }
}
