mod server;
mod status;

pub use server::{serve, unserve, Cmd};
pub use status::{Kind, Status};

use crate::die;
use std::{
    env, fs,
    io::{self, Write},
    os::unix::{net::UnixStream, process::CommandExt},
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

pub fn window_program() -> Option<PathBuf> {
    crate::settings::folders::program()
        .ok()
        .map(|p| p.with_file_name("jejeg-app"))
        .filter(|p| p.exists())
}

pub fn open_window(token: Option<String>) -> bool {
    let Some(p) = window_program() else {
        return false;
    };
    let mut c = Command::new(p);
    c.current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(t) = token {
        c.env("XDG_ACTIVATION_TOKEN", t);
    }
    unsafe {
        c.pre_exec(|| {
            if libc::setsid() < 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        });
    }
    let Ok(mut child) = c.spawn() else {
        return false;
    };
    thread::spawn(move || child.wait());
    true
}

pub fn dir() -> PathBuf {
    env::var_os("XDG_RUNTIME_DIR").map_or_else(
        || format!("/run/user/{}", unsafe { libc::getuid() }).into(),
        PathBuf::from,
    )
}

fn socket() -> PathBuf {
    dir().join("jejeg.sock")
}

pub fn connect() -> Option<UnixStream> {
    UnixStream::connect(socket()).ok()
}

pub fn send(mut s: &UnixStream, cmd: &str) -> bool {
    s.write_all(format!("{cmd}\n").as_bytes()).is_ok()
}

pub fn start() -> UnixStream {
    let log = dir().join("jejeg.log");
    let err = fs::File::create(&log).unwrap_or_else(|e| die(format!("{}: {e}", log.display())));
    let mut c = Command::new(
        crate::settings::folders::program()
            .unwrap_or_else(|e| die(e))
            .with_file_name("jejeg"),
    );
    c.args(["run", "--foreground"])
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(err);
    unsafe {
        c.pre_exec(|| {
            if libc::setsid() < 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        });
    }
    let mut child = c.spawn().unwrap_or_else(|e| die(e));
    for _ in 0..200 {
        if let Some(s) = connect() {
            return s;
        }
        if let Ok(Some(_)) = child.try_wait() {
            let why = fs::read_to_string(&log).unwrap_or_default();
            die(format!(
                "couldn't start in the background: {}",
                why.trim().trim_start_matches("jejeg: ")
            ));
        }
        thread::sleep(Duration::from_millis(25));
    }
    die(format!(
        "the background process doesn't answer, see {}",
        log.display()
    ))
}

pub fn stop() -> bool {
    let Some(s) = connect() else { return false };
    send(&s, "quit");
    let _ = io::copy(&mut &s, &mut io::sink());
    true
}
