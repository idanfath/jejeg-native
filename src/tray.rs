use crate::{
    config::{self, Config},
    die,
    link::{self, Cmd, Kind, Status},
    posture::{slouch_reason, State},
    remind::{Reminder, Reminders},
    sound,
    stats::{Day, Stats},
    text::Text,
    watcher::{self, calibrate, Look, Watcher},
};
use futures_util::StreamExt;
use ksni::{
    blocking::{Handle, TrayMethods},
    menu::StandardItem,
    MenuItem,
};
use std::{
    collections::HashMap,
    io::Write,
    os::unix::net::UnixStream,
    sync::mpsc::{channel, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};
use zbus::{
    block_on,
    fdo::{DBusProxy, RequestNameFlags, RequestNameReply},
    Connection, OwnedObjectPath, Proxy, Variant,
};

struct Icon {
    kind: Kind,
    min: bool,
    state: String,
    today: String,
    paused: bool,
    t: &'static Text,
    tx: Sender<Cmd>,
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

struct Notifier {
    proxy: Option<Proxy<'static>>,
    ids: HashMap<&'static str, (u32, Instant)>,
}

impl Notifier {
    fn show(&mut self, key: &'static str, title: &str, body: &str) {
        self.send(key, title, body, false);
    }

    fn send(&mut self, key: &'static str, title: &str, body: &str, urgent: bool) {
        println!("{title}: {body}");
        let Some(p) = &self.proxy else { return };
        let old = self.ids.get(key).map_or(0, |i| i.0);
        let hints: HashMap<&str, Variant> = if urgent {
            [("urgency", Variant::from(2u8))].into()
        } else {
            HashMap::new()
        };
        let r: zbus::Result<u32> = block_on(p.call(
            "Notify",
            &(
                "Jejeg",
                old,
                "",
                title,
                body,
                Vec::<&str>::new(),
                hints,
                -1i32,
            ),
        ));
        match r {
            Ok(id) => {
                self.ids.insert(key, (id, Instant::now()));
            }
            Err(e) => eprintln!("notification failed: {e}"),
        }
    }
    fn close(&mut self, key: &'static str) {
        if let (Some(p), Some((id, _))) = (&self.proxy, self.ids.remove(key)) {
            let _: zbus::Result<()> = block_on(p.call("CloseNotification", &(id,)));
        }
    }
    fn close_after(&mut self, key: &'static str, secs: u64) {
        if self
            .ids
            .get(key)
            .is_some_and(|i| i.1.elapsed().as_secs() >= secs)
        {
            self.close(key);
        }
    }
}

async fn watch_lock(tx: Sender<Cmd>) -> zbus::Result<()> {
    let bus = Connection::system().await?;
    let user = Proxy::new(
        &bus,
        "org.freedesktop.login1",
        "/org/freedesktop/login1/user/self",
        "org.freedesktop.login1.User",
    )
    .await?;
    let (_, session): (String, OwnedObjectPath) = user.get_property("Display").await?;
    let session = Proxy::new(
        &bus,
        "org.freedesktop.login1",
        session,
        "org.freedesktop.login1.Session",
    )
    .await?;
    let mut changes = session.receive_property_changed::<bool>("LockedHint").await;
    let _ = tx.send(Cmd::Locked(session.get_property("LockedHint").await?));
    while let Some(c) = changes.next().await {
        if tx.send(Cmd::Locked(c.get().await?)).is_err() {
            break;
        }
    }
    Ok(())
}

struct Viewer {
    id: usize,
    to: UnixStream,
    picture: bool,
    window: bool,
}

struct Out {
    tray: Handle<Icon>,
    min: bool,
    t: &'static Text,
    shown: (String, String, bool, bool, &'static str),
    viewers: Vec<Viewer>,
    pushed: Instant,
}

impl Out {
    fn show(&mut self, s: &Status, paused: bool) {
        let label = if s.kind == Kind::Other && s.label == self.t.no_picture {
            format!("{}: {}", s.label, s.why)
        } else {
            s.label.clone()
        };
        let now = (label, s.day.summary(self.t), paused, self.min, self.t.quit);
        let changed = now != self.shown;
        if changed {
            self.shown = now.clone();
            let (kind, text) = (s.kind, self.t);
            self.tray.update(|t| {
                t.t = text;
                t.kind = kind;
                t.state = now.0;
                t.today = now.1;
                t.paused = now.2;
                t.min = now.3;
            });
        }
        if changed || self.pushed.elapsed().as_millis() >= 190 {
            self.push(s);
        }
    }
    fn push(&mut self, s: &Status) {
        if self.viewers.is_empty() {
            return;
        }
        self.pushed = Instant::now();
        let line = s.line();
        self.viewers
            .retain_mut(|v| v.to.write_all(line.as_bytes()).is_ok());
    }
    fn wants_picture(&self) -> bool {
        self.viewers.iter().any(|v| v.picture)
    }
    fn picture(&mut self, rgb: &[u8], marks: Option<[f32; 3]>) {
        let [x, y, base] = marks.unwrap_or([-1.0; 3]);
        let mut line = format!("P {x:.3} {y:.3} {base:.3}\n").into_bytes();
        line.extend(rgb);
        self.viewers
            .retain_mut(|v| !v.picture || v.to.write_all(&line).is_ok());
    }
}

fn plain(kind: Kind, label: &str, why: &str, day: &Day) -> Status {
    Status {
        kind,
        label: label.into(),
        why: why.into(),
        dev: None,
        side: false,
        blinks: "—".into(),
        rest: None,
        day: day.clone(),
    }
}

fn describe(
    w: &Watcher,
    look: &Look,
    held: f32,
    remind: &Reminders,
    cfg: &Config,
    day: &Day,
) -> Status {
    let (tr, x, f) = (&w.session.tracker, cfg.text(), look.f.as_ref());
    let side = f.is_some_and(|f| f.facing < 0.5);
    let lasted = |why: &str| {
        format!(
            "{why} {} {}:{:02}",
            x.lasting,
            held as u32 / 60,
            held as u32 % 60
        )
    };
    let (kind, label, why) = match tr.state {
        State::Upright => (
            Kind::Upright,
            x.upright,
            if side { x.side } else { x.at_zero }.to_string(),
        ),
        State::Slouch => (
            Kind::Slouch,
            x.slouching,
            lasted(slouch_reason(f, &w.session.base, x)),
        ),
        State::Lean => (
            Kind::Tilt,
            x.tilted,
            lasted(if tr.smooth.is_some_and(|s| s.lean > 0.0) {
                x.tilt_right
            } else {
                x.tilt_left
            }),
        ),
        State::Away => (Kind::Away, x.away, x.no_face.to_string()),
    };
    let blinks = match &w.session.blinks {
        None => x.blinks_off.into(),
        Some(_) if side || f.is_none() => "—".into(),
        Some(b) => b
            .rate()
            .map_or(x.measuring.into(), |r| format!("{r:.0} {}", x.per_min)),
    };
    Status {
        kind,
        label: label.into(),
        why,
        dev: tr.smooth.map(|s| (s.slump, s.lean)),
        side,
        blinks,
        rest: cfg.twenty.then(|| remind.until_break()),
        day: day.clone(),
    }
}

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
                let done = config::pick_webcam(None, &cfg.camera, t).and_then(|c| {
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
                    config::save_calibration(&c, &b);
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
                let opened = config::pick_webcam(None, &cfg.camera, t).and_then(|c| {
                    let Some(b) = config::load_calibration(&c) else {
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
