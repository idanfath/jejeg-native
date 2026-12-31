use crate::{die, stats::Day};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Write},
    os::unix::{
        net::{UnixListener, UnixStream},
        process::CommandExt,
    },
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc::Sender,
    thread,
    time::Duration,
};

pub enum Cmd {
    Pause,
    Locked(bool),
    Calibrate,
    Quit,
    Reload,
    Viewer(usize, UnixStream),
    Picture(usize, bool),
    Window(usize, u32),
    Closed,
}

pub fn window_program() -> Option<PathBuf> {
    crate::config::program()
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

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Upright,
    Slouch,
    Tilt,
    Away,
    Paused,
    Other,
}
const KINDS: [Kind; 6] = [
    Kind::Upright,
    Kind::Slouch,
    Kind::Tilt,
    Kind::Away,
    Kind::Paused,
    Kind::Other,
];

#[derive(Clone, PartialEq, Debug)]
pub struct Status {
    pub kind: Kind,
    pub label: String,
    pub why: String,
    pub dev: Option<(f32, f32)>,
    pub side: bool,
    pub blinks: String,
    pub rest: Option<f32>,
    pub day: Day,
}

impl Status {
    pub fn line(&self) -> String {
        let clean = |s: &str| s.replace(['\t', '\n'], " ");
        let num = |v: Option<f32>| v.map_or("-".into(), |v| format!("{v:.3}"));
        [
            KINDS
                .iter()
                .position(|k| *k == self.kind)
                .unwrap()
                .to_string(),
            clean(&self.label),
            clean(&self.why),
            num(self.dev.map(|d| d.0)),
            num(self.dev.map(|d| d.1)),
            (self.side as u8).to_string(),
            clean(&self.blinks),
            num(self.rest),
            self.day.line(),
        ]
        .join("\t")
            + "\n"
    }
    pub fn parse(l: &str) -> Option<Status> {
        let v: Vec<&str> = l.trim_end_matches('\n').split('\t').collect();
        let [kind, label, why, slump, lean, side, blinks, rest, day] = v[..] else {
            return None;
        };
        let num = |s: &str| s.parse::<f32>().ok();
        Some(Status {
            kind: *KINDS.get(kind.parse::<usize>().ok()?)?,
            label: label.into(),
            why: why.into(),
            dev: num(slump).zip(num(lean)),
            side: side == "1",
            blinks: blinks.into(),
            rest: num(rest),
            day: Day::parse(day)?,
        })
    }
}

pub fn serve(tx: Sender<Cmd>) -> io::Result<()> {
    let _ = fs::remove_file(socket());
    let l = UnixListener::bind(socket())?;
    thread::spawn(move || {
        for (id, s) in l.incoming().flatten().enumerate() {
            let (Ok(copy), tx) = (s.try_clone(), tx.clone()) else {
                continue;
            };
            let _ = s.set_write_timeout(Some(Duration::from_millis(50)));
            if tx.send(Cmd::Viewer(id, s)).is_err() {
                return;
            }
            thread::spawn(move || {
                for l in BufReader::new(copy).lines().map_while(Result::ok) {
                    let c = match l.as_str() {
                        "pause" => Cmd::Pause,
                        "calibrate" => Cmd::Calibrate,
                        "reload" => Cmd::Reload,
                        "quit" => Cmd::Quit,
                        "closed" => Cmd::Closed,
                        "picture on" => Cmd::Picture(id, true),
                        "picture off" => Cmd::Picture(id, false),
                        l => match l.strip_prefix("window ").and_then(|n| n.parse().ok()) {
                            Some(n) => Cmd::Window(id, n),
                            None => continue,
                        },
                    };
                    if tx.send(c).is_err() {
                        return;
                    }
                }
            });
        }
    });
    Ok(())
}

pub fn unserve() {
    let _ = fs::remove_file(socket());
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
        crate::config::program()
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_status_survives_the_socket() {
        let day = Day {
            date: "2026-12-31".into(),
            upright: 90.0,
            ..Day::default()
        };
        let s = Status {
            kind: Kind::Tilt,
            label: "Tilted".into(),
            why: "a\tb\nc".into(),
            dev: Some((0.25, -1.5)),
            side: true,
            blinks: "14 per min".into(),
            rest: None,
            day,
        };
        assert_eq!(
            Status::parse(&s.line()),
            Some(Status {
                why: "a b c".into(),
                ..s
            })
        );
        assert_eq!(Status::parse("from another version"), None);
    }
}
