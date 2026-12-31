use crate::{
    die, link,
    settings::{
        folders::{self, home},
        login,
    },
};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

struct Files {
    program: PathBuf,
    window: PathBuf,
    entry: PathBuf,
    icon: PathBuf,
}

fn files() -> Files {
    let share = home("XDG_DATA_HOME", ".local/share");
    Files {
        program: home("", ".local/bin/jejeg"),
        window: home("", ".local/bin/jejeg-app"),
        entry: share.join("applications/jejeg.desktop"),
        icon: share.join("icons/hicolor/scalable/apps/jejeg.svg"),
    }
}

fn put(p: &Path, write: impl Fn(&Path) -> io::Result<()>) -> io::Result<()> {
    let new = p.with_extension("new");
    fs::create_dir_all(p.parent().unwrap())?;
    write(&new)?;
    fs::rename(&new, p)
}

fn make_desktop_reread_icons(icon: &Path) -> io::Result<()> {
    let theme = icon.ancestors().nth(3).unwrap();
    fs::File::open(theme)?.set_modified(SystemTime::now())
}

pub fn install() {
    let (f, me) = (files(), folders::program().unwrap_or_else(|e| die(e)));
    let window = link::window_program();
    let (opens, terminal) = if window.is_some() {
        (&f.window, false)
    } else {
        (&f.program, true)
    };
    let entry = format!("[Desktop Entry]\nType=Application\nName=Jejeg\nComment=Posture reminders\nComment[id]=Pengingat postur\nExec=\"{}\"\nIcon=jejeg\nTerminal={terminal}\nStartupWMClass=jejeg\nCategories=Utility;\nKeywords=posture;slouch;eyes;postur;bungkuk;\n", opens.display());
    let done = (|| {
        if me != f.program {
            put(&f.program, |p| fs::copy(&me, p).map(drop))?;
        }
        if let Some(w) = window.as_ref().filter(|w| **w != f.window) {
            put(&f.window, |p| fs::copy(w, p).map(drop))?;
        }
        put(&f.icon, |p| fs::write(p, include_str!("icon.svg")))?;
        make_desktop_reread_icons(&f.icon)?;
        put(&f.entry, |p| fs::write(p, &entry))?;
        if login::is_on() {
            login::start(&f.program)?;
        }
        Ok::<_, io::Error>(())
    })();
    if let Err(e) = done {
        die(format!("not installed: {e}"));
    }
    println!(
        "Installed. Type `jejeg`, or open Jejeg from the app menu. `jejeg uninstall` removes it."
    );
    let dir = f.program.parent().unwrap();
    if !env::var_os("PATH").is_some_and(|p| env::split_paths(&p).any(|d| d == dir)) {
        println!(
            "Your terminal doesn't look in {} yet: log in again, or add it to PATH.",
            dir.display()
        );
    }
    if link::connect().is_some() {
        println!("Jejeg is running: `jejeg stop` and start it again to use this version.");
    }
}

pub fn uninstall() {
    let f = files();
    if !f.program.exists() && !f.entry.exists() {
        return println!("Jejeg isn't installed.");
    }
    link::stop();
    let gone = login::set(false).and_then(|_| {
        [&f.entry, &f.icon, &f.window, &f.program]
            .into_iter()
            .filter(|p| p.exists())
            .try_for_each(fs::remove_file)
    });
    if let Err(e) = gone {
        die(format!("not everything was removed: {e}"));
    }
    println!(
        "Removed. Your settings and statistics are still in {} and {}.",
        folders::config().display(),
        folders::data().display()
    );
}
