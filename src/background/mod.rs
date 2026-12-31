mod lock;
mod notifications;
mod remind;
pub mod sound;
mod status;
mod tray;
mod viewers;
pub mod watcher;

use crate::{
    background::remind::{Reminder, Reminders},
    camera::webcams,
    die,
    link::{self, Cmd, Kind},
    posture::State,
    settings::{calibration, config::Config},
    stats::Stats,
};
use ksni::blocking::TrayMethods;
use lock::watch_lock;
use notifications::Notifier;
use status::{describe, plain};
use std::{
    collections::HashMap,
    io::Write,
    sync::mpsc::{channel, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};
use tray::Icon;
use viewers::{Out, Viewer};
use watcher::{calibrate, Watcher};
use zbus::{
    block_on,
    fdo::{DBusProxy, RequestNameFlags, RequestNameReply},
    Connection, Proxy,
};

pub fn run() {
    let (mut cfg, bad) = Config::load();
    let mut t = cfg.text();
    let bus =
        block_on(Connection::session()).unwrap_or_else(|e| die(format!("no desktop session: {e}")));
    let owner = block_on(async {
        Ok::<_, zbus::Error>(
            DBusProxy::new(&bus)
                .await?
                .request_name(
                    "com.zidanbox.Jejeg".try_into()?,
                    RequestNameFlags::DO_NOT_QUEUE,
                )
                .await?,
        )
    });
    if !matches!(owner, Ok(RequestNameReply::PrimaryOwner)) {
        die("already running, look for the dot in the top bar");
    }
    let proxy = Proxy::new(
        &bus,
        "org.freedesktop.Notifications",
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
    );
    let proxy = block_on(proxy).ok();
    let mut notes = Notifier {
        proxy,
        ids: HashMap::new(),
    };
    if !bad.is_empty() {
        notes.show("config", t.n_settings, &bad.join("\n"));
    }

    let (tx, rx) = channel();
    let mut stats = Stats::new();
    let tray = Icon {
        kind: Kind::Other,
        min: cfg.minimalist,
        state: t.starting.into(),
        today: stats.day.summary(t),
        paused: false,
        t,
        tx: tx.clone(),
    }
    .assume_sni_available(true)
    .spawn()
    .unwrap_or_else(|e| die(format!("no tray: {e}")));
    let mut out = Out {
        tray,
        t,
        min: cfg.minimalist,
        shown: Default::default(),
        viewers: Vec::new(),
        pushed: Instant::now(),
    };
    if let Err(e) = link::serve(tx.clone()) {
        die(format!(
            "can't open the connection for the terminal screen: {e}"
        ));
    }
    thread::spawn(move || {
        if let Err(e) = block_on(watch_lock(tx)) {
            eprintln!("can't tell when the screen is locked: {e}");
        }
    });

    let (mut paused, mut locked, mut retry, mut asked) = (false, false, Duration::ZERO, false);
    let mut watcher: Option<Watcher> = None;
    let (mut remind, mut saved, mut blinks) = (Reminders::new(), Instant::now(), (0, 0.0));
    let started = Instant::now();
    let mut held = (State::Away, 0.0);
    let mut now = plain(Kind::Other, t.starting, "", &stats.day);
    loop {
        let idle = paused || locked;
        if idle {
            now = plain(
                Kind::Paused,
                if paused { t.paused } else { t.locked },
                t.webcam_off,
                &stats.day,
            );
            out.show(&now, paused);
            if watcher.take().is_some() {
                stats.save();
                for k in ["posture", "blink", "twenty"] {
                    notes.close(k);
                }
            }
            remind = Reminders::new();
        }
        let fps = if out.wants_picture() {
            Some(15.0)
        } else {
            (!out.viewers.is_empty()).then_some(5.0)
        };
        if let Some(w) = &mut watcher {
            w.show = out.wants_picture();
        }
        let wait = if idle {
            Duration::MAX
        } else {
            watcher.as_ref().map_or(retry, |w| w.pause(fps))
        };
        let cmd = if idle {
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            rx.recv_timeout(wait)
        };
        match cmd {
            Ok(Cmd::Viewer(id, to)) => {
                out.viewers.push(Viewer {
                    id,
                    to,
                    picture: false,
                    window: false,
                });
                out.push(&now);
                continue;
            }
            Ok(Cmd::Picture(id, on)) => {
                for v in out.viewers.iter_mut().filter(|v| v.id == id) {
                    v.picture = on;
                }
                continue;
            }
            Ok(Cmd::Window(id, pid)) => {
                for v in &mut out.viewers {
                    v.window |= v.id == id;
                }
                let line = format!("W {pid}\n");
                out.viewers
                    .retain_mut(|v| !v.window || v.to.write_all(line.as_bytes()).is_ok());
                continue;
            }
            Ok(Cmd::Closed) => {
                notes.show("tray", t.n_tray.0, t.n_tray.1);
                continue;
            }
            Ok(Cmd::Pause) => {
                paused = !paused;
                retry = Duration::ZERO;
                if !paused && !locked {
                    now = plain(Kind::Other, t.starting, "", &stats.day);
                    out.show(&now, false);
                }
                continue;
            }
            Ok(Cmd::Locked(l)) => {
                locked = l;
                retry = Duration::ZERO;
                continue;
            }
            Ok(Cmd::Reload) => {
                let new = Config::load().0;
                if (&new.camera, &new.blink) != (&cfg.camera, &cfg.blink) {
                    watcher = None;
                    retry = Duration::ZERO;
                }
                if let Some(w) = &mut watcher {
                    w.session.sensitivity = new.sensitivity;
                }
                if new.indonesian != cfg.indonesian {
                    retry = Duration::ZERO;
                }
                cfg = new;
                t = cfg.text();
                out.t = t;
                out.min = cfg.minimalist;
                out.show(&now, paused);
                continue;
            }
            Ok(Cmd::Calibrate) => {
                paused = false;
                out.show(
                    &plain(Kind::Other, t.calibrating, t.get_ready, &stats.day),
                    false,
                );
                watcher = None;
                let watched = !out.viewers.is_empty();
                if !watched {
                    notes.show("calibrate", t.n_get_ready.0, t.n_get_ready.1);
                }
                let done = webcams::pick(None, &cfg.camera, t).and_then(|c| {
                    let b = calibrate(&c.path, t, |left, measuring, face, frame| {
                        let why = if !face {
                            t.no_face
                        } else if measuring {
                            t.hold_still
                        } else {
                            t.get_ready
                        };
                        let why = format!("{why}, {:.0}", left.ceil());
                        if out.wants_picture() {
                            out.picture(&watcher::picture(frame), None);
                        }
                        out.show(&plain(Kind::Other, t.calibrating, &why, &stats.day), false);
                    })?;
                    calibration::save(&c, &b);
                    Ok(())
                });
                match done {
                    Ok(()) if watched => {}
                    Ok(()) => notes.show("calibrate", t.n_calibrated.0, t.n_calibrated.1),
                    Err(e) => notes.show("calibrate", t.n_calibration_failed, &e),
                }
                retry = Duration::ZERO;
                continue;
            }
            Ok(Cmd::Quit) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }

        let w = match &mut watcher {
            Some(w) => w,
            None => {
                retry = Duration::from_secs(10);
                let opened = webcams::pick(None, &cfg.camera, t).and_then(|c| {
                    let Some(b) = calibration::load(&c) else {
                        return Ok(None);
                    };
                    Watcher::new(&c.path, b, cfg.sensitivity, cfg.blink.clone()).map(Some)
                });
                match opened {
                    Ok(Some(w)) => {
                        blinks = (0, 0.0);
                        held.1 = 0.0;
                        watcher.insert(w)
                    }
                    Ok(None) => {
                        now = plain(Kind::Other, t.uncalibrated, t.how_to_calibrate, &stats.day);
                        out.show(&now, paused);
                        if started.elapsed().as_secs() < 2 {
                            retry = Duration::from_secs(2);
                        } else if !asked && out.viewers.is_empty() {
                            asked = true;
                            notes.show("calibrate", t.n_uncalibrated.0, t.n_uncalibrated.1);
                        }
                        continue;
                    }
                    Err(e) => {
                        now = plain(Kind::Other, t.no_picture, &e, &stats.day);
                        out.show(&now, paused);
                        continue;
                    }
                }
            }
        };
        let look = match w.check() {
            Ok(Some(l)) => l,
            Ok(None) => continue,
            Err(e) => {
                eprintln!("{e}");
                now = plain(Kind::Other, t.no_picture, &e, &stats.day);
                out.show(&now, paused);
                watcher = None;
                continue;
            }
        };
        if let Some(p) = &look.picture {
            let (w_, h) = look.size;
            out.picture(
                p,
                look.f
                    .as_ref()
                    .map(|f| [1.0 - f.cx / w_, f.cy / h, w.session.base.cy / h]),
            );
        }
        let dt = look.dt.min(5.0);
        let state = w.session.tracker.state;
        held = (state, if state == held.0 { held.1 + dt } else { 0.0 });
        let (count, secs, rate) = w
            .session
            .blinks
            .as_ref()
            .map_or((0, 0.0, None), |b| (b.times.len(), b.watched, b.rate()));
        stats.add(dt, state, (count - blinks.0) as f32, secs - blinks.1);
        blinks = (count, secs);
        let due = remind.step(dt, state, rate, &cfg);
        if !due.is_empty() {
            sound::play(cfg.sound);
        }
        for r in due {
            match r {
                Reminder::Slouch => notes.send("posture", t.n_slouch.0, t.n_slouch.1, cfg.dnd),
                Reminder::Tilt => notes.send("posture", t.n_tilt.0, t.n_tilt.1, cfg.dnd),
                Reminder::Blink => notes.send(
                    "blink",
                    t.n_blink.0,
                    &format!("{}{:.0}", t.n_blink.1, rate.unwrap_or(0.0)),
                    cfg.dnd,
                ),
                Reminder::Twenty => notes.send("twenty", t.n_twenty.0, t.n_twenty.1, cfg.dnd),
            }
        }
        if state == State::Upright {
            notes.close("posture");
        }
        if cfg.dnd {
            for k in ["blink", "twenty"] {
                notes.close_after(k, 25);
            }
        }
        if saved.elapsed().as_secs() >= 60 {
            stats.save();
            saved = Instant::now();
        }
        now = describe(w, &look, held.1, &remind, &cfg, &stats.day);
        out.show(&now, paused);
    }
    stats.save();
    notes.close("posture");
    link::unserve();
    out.tray.shutdown().wait();
}
