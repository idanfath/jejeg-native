use super::socket;
use std::{
    fs,
    io::{self, BufRead, BufReader},
    os::unix::net::{UnixListener, UnixStream},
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
