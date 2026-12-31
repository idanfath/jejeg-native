use crate::{config::{self, Config}, die, link::{self, Cmd, Kind, Status}, posture::{slouch_reason, State}, remind::{Reminder, Reminders}, stats::{Day, Stats}, text, watcher::{calibrate, Look, Watcher}};
use ksni::{blocking::{Handle, TrayMethods}, menu::StandardItem, MenuItem};
use std::{collections::HashMap, io::Write, os::unix::net::UnixStream, sync::mpsc::{channel, RecvTimeoutError, Sender}, thread, time::{Duration, Instant}};
use futures_util::StreamExt;
use zbus::{block_on, fdo::{DBusProxy, RequestNameFlags, RequestNameReply}, Connection, OwnedObjectPath, Proxy, Variant};

struct Icon { kind: Kind, min: bool, state: String, today: String, paused: bool, tx: Sender<Cmd> }

impl ksni::Tray for Icon {
    fn id(&self) -> String { "jejeg".into() }
    fn title(&self) -> String { format!("Jejeg: {}", self.state) }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> { vec![picture(self.kind, self.min)] }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        let info = |label: String| StandardItem { label, enabled: false, ..Default::default() }.into();
        let item = |label: &str, cmd: fn() -> Cmd| StandardItem { label: label.into(), activate: Box::new(move |t: &mut Self, _| { let _ = t.tx.send(cmd()); }), ..Default::default() }.into();
        vec![
            info(self.state.clone()),
            info(format!("Today: {}", self.today)),
            MenuItem::Separator,
            item(if self.paused { "Resume" } else { "Pause" }, || Cmd::Pause),
            item("Calibrate", || Cmd::Calibrate),
            MenuItem::Separator,
            item("Quit", || Cmd::Quit),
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
    let data = (0..N * N).flat_map(|i| {
        let (x, y) = ((i % N) as f32 - 31.5, (i / N) as f32 - 31.5);
        let far = x.hypot(y);
        let g = if min { inside(29.0 - far) * inside(far - 23.0) } else { inside(29.0 - far) };
        let b = match kind {
            Kind::Upright => inside(11.0 - far),
            Kind::Slouch => inside(10.0 - x.hypot(y - if min { 11.0 } else { 15.0 })),
            Kind::Tilt => inside(10.0 - (x - if min { 11.0 } else { 15.0 }).hypot(y)),
            Kind::Paused => inside(3.5 - (x.abs() - 7.5).abs()) * inside(11.0 - y.abs()),
            Kind::Away | Kind::Other => 0.0,
        };
        let c = |k: usize| (glass[k] as f32 * (1.0 - b) + bubble[k] as f32 * b) as u8;
        [(g.max(b) * if faint { 150.0 } else { 255.0 }) as u8, c(0), c(1), c(2)]
    }).collect();
    ksni::Icon { width: N, height: N, data }
}

struct Notifier { proxy: Option<Proxy<'static>>, ids: HashMap<&'static str, u32> }

impl Notifier {
    fn show(&mut self, key: &'static str, title: &str, body: &str) {
        println!("{title}: {body}");
        let Some(p) = &self.proxy else { return };
        let old = self.ids.get(key).copied().unwrap_or(0);
        let r: zbus::Result<u32> = block_on(p.call("Notify", &("Jejeg", old, "", title, body, Vec::<&str>::new(), HashMap::<&str, Variant>::new(), -1i32)));
        match r { Ok(id) => { self.ids.insert(key, id); } Err(e) => eprintln!("notification failed: {e}") }
    }
    fn close(&mut self, key: &'static str) {
        if let (Some(p), Some(id)) = (&self.proxy, self.ids.remove(key)) { let _: zbus::Result<()> = block_on(p.call("CloseNotification", &(id,))); }
    }
}

async fn watch_lock(tx: Sender<Cmd>) -> zbus::Result<()> {
    let bus = Connection::system().await?;
    let user = Proxy::new(&bus, "org.freedesktop.login1", "/org/freedesktop/login1/user/self", "org.freedesktop.login1.User").await?;
    let (_, session): (String, OwnedObjectPath) = user.get_property("Display").await?;
    let session = Proxy::new(&bus, "org.freedesktop.login1", session, "org.freedesktop.login1.Session").await?;
    let mut changes = session.receive_property_changed::<bool>("LockedHint").await;
    let _ = tx.send(Cmd::Locked(session.get_property("LockedHint").await?));
    while let Some(c) = changes.next().await { if tx.send(Cmd::Locked(c.get().await?)).is_err() { break; } }
    Ok(())
}

struct Out { tray: Handle<Icon>, min: bool, shown: (String, String, bool, bool), viewers: Vec<UnixStream>, pushed: Instant }

impl Out {
    fn show(&mut self, s: &Status, paused: bool) {
        let label = if s.kind == Kind::Other && s.label == text::NO_PICTURE { format!("{}: {}", s.label, s.why) } else { s.label.clone() };
        let now = (label, s.day.summary(), paused, self.min);
        let changed = now != self.shown;
        if changed {
            self.shown = now.clone();
            let kind = s.kind;
            self.tray.update(|t| { t.kind = kind; t.state = now.0; t.today = now.1; t.paused = now.2; t.min = now.3; });
        }
        if changed || self.pushed.elapsed().as_millis() >= 190 { self.push(s); }
    }
    fn push(&mut self, s: &Status) {
        if self.viewers.is_empty() { return; }
        self.pushed = Instant::now();
        let line = s.line();
        self.viewers.retain_mut(|v| v.write_all(line.as_bytes()).is_ok());
    }
}

fn plain(kind: Kind, label: &str, why: &str, day: &Day) -> Status {
    Status { kind, label: label.into(), why: why.into(), dev: None, side: false, blinks: "—".into(), rest: None, day: day.clone() }
}

fn describe(w: &Watcher, look: &Look, held: f32, remind: &Reminders, cfg: &Config, day: &Day) -> Status {
    let (t, f) = (&w.session.tracker, look.f.as_ref());
    let side = f.is_some_and(|f| f.facing < 0.5);
    let lasted = |why: &str| format!("{why} for {}:{:02}", held as u32 / 60, held as u32 % 60);
    let (kind, label, why) = match t.state {
        State::Upright => (Kind::Upright, text::UPRIGHT, if side { text::SIDE } else { text::AT_ZERO }.to_string()),
        State::Slouch => (Kind::Slouch, text::SLOUCHING, lasted(slouch_reason(f, &w.session.base))),
        State::Lean => (Kind::Tilt, text::TILTED, lasted(if t.smooth.is_some_and(|s| s.lean > 0.0) { text::TILT_RIGHT } else { text::TILT_LEFT })),
        State::Away => (Kind::Away, text::AWAY, text::NO_FACE.to_string()),
    };
    let blinks = match &w.session.blinks { None => text::OFF.into(), Some(_) if side || f.is_none() => "—".into(), Some(b) => b.rate().map_or(text::MEASURING.into(), |r| format!("{r:.0} per min")) };
    Status { kind, label: label.into(), why, dev: t.smooth.map(|s| (s.slump, s.lean)), side, blinks, rest: cfg.twenty.then(|| remind.until_break()), day: day.clone() }
}

pub fn run() {
    let (mut cfg, bad) = Config::load();
    let bus = block_on(Connection::session()).unwrap_or_else(|e| die(format!("no desktop session: {e}")));
    let owner = block_on(async { Ok::<_, zbus::Error>(DBusProxy::new(&bus).await?.request_name("com.zidanbox.Jejeg".try_into()?, RequestNameFlags::DO_NOT_QUEUE).await?) });
    if !matches!(owner, Ok(RequestNameReply::PrimaryOwner)) { die("already running, look for the dot in the top bar"); }
    let proxy = Proxy::new(&bus, "org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications");
    let proxy = block_on(proxy).ok();
    let mut notes = Notifier { proxy, ids: HashMap::new() };
    if !bad.is_empty() { notes.show("config", text::N_SETTINGS, &bad.join("\n")); }

    let (tx, rx) = channel();
    let mut stats = Stats::new();
    let tray = Icon { kind: Kind::Other, min: cfg.minimalist, state: text::STARTING.into(), today: stats.day.summary(), paused: false, tx: tx.clone() }
        .assume_sni_available(true).spawn().unwrap_or_else(|e| die(format!("no tray: {e}")));
    let mut out = Out { tray, min: cfg.minimalist, shown: Default::default(), viewers: Vec::new(), pushed: Instant::now() };
    if let Err(e) = link::serve(tx.clone()) { die(format!("can't open the connection for the terminal screen: {e}")); }
    thread::spawn(move || if let Err(e) = block_on(watch_lock(tx)) { eprintln!("can't tell when the screen is locked: {e}"); });

    let (mut paused, mut locked, mut retry, mut asked) = (false, false, Duration::ZERO, false);
    let mut watcher: Option<Watcher> = None;
    let (mut remind, mut saved, mut blinks) = (Reminders::new(), Instant::now(), (0, 0.0));
    let started = Instant::now();
    let mut held = (State::Away, 0.0);
    let mut now = plain(Kind::Other, text::STARTING, "", &stats.day);
    loop {
        let idle = paused || locked;
        if idle {
            if watcher.take().is_some() { stats.save(); notes.close("posture"); }
            remind = Reminders::new();
            now = plain(Kind::Paused, if paused { text::PAUSED } else { text::LOCKED }, text::WEBCAM_OFF, &stats.day);
            out.show(&now, paused);
        }
        let fps = (!out.viewers.is_empty()).then_some(5.0);
        let wait = if idle { Duration::MAX } else { watcher.as_ref().map_or(retry, |w| w.pause(fps)) };
        let cmd = if idle { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { rx.recv_timeout(wait) };
        match cmd {
            Ok(Cmd::Viewer(v)) => { out.viewers.push(v); out.push(&now); continue; }
            Ok(Cmd::Pause) => { paused = !paused; retry = Duration::ZERO; continue; }
            Ok(Cmd::Locked(l)) => { locked = l; retry = Duration::ZERO; continue; }
            Ok(Cmd::Reload) => {
                let new = Config::load().0;
                if (&new.camera, &new.blink) != (&cfg.camera, &cfg.blink) { watcher = None; retry = Duration::ZERO; }
                if let Some(w) = &mut watcher { w.session.sensitivity = new.sensitivity; }
                cfg = new;
                out.min = cfg.minimalist;
                out.show(&now, paused);
                continue;
            }
            Ok(Cmd::Calibrate) => {
                watcher = None;
                paused = false;
                let watched = !out.viewers.is_empty();
                if !watched { notes.show("calibrate", text::N_GET_READY.0, text::N_GET_READY.1); }
                let done = config::pick_webcam(None, &cfg.camera).and_then(|c| {
                    let b = calibrate(&c.path, |left, measuring, face| {
                        let why = if measuring { text::HOLD_STILL } else { text::GET_READY };
                        let why = format!("{why}, {:.0}{}", left.ceil(), if face { String::new() } else { format!(" ({})", text::NO_FACE.to_lowercase()) });
                        out.show(&plain(Kind::Other, text::CALIBRATING, &why, &stats.day), false);
                    })?;
                    config::save_calibration(&c, &b);
                    Ok(())
                });
                match done {
                    Ok(()) if watched => {}
                    Ok(()) => notes.show("calibrate", text::N_CALIBRATED.0, text::N_CALIBRATED.1),
                    Err(e) => notes.show("calibrate", text::N_CALIBRATION_FAILED, &e),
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
                let opened = config::pick_webcam(None, &cfg.camera).and_then(|c| {
                    let Some(b) = config::load_calibration(&c) else { return Ok(None) };
                    Watcher::new(&c.path, b, cfg.sensitivity, cfg.blink.clone()).map(Some)
                });
                match opened {
                    Ok(Some(w)) => { blinks = (0, 0.0); held.1 = 0.0; watcher.insert(w) }
                    Ok(None) => {
                        now = plain(Kind::Other, text::UNCALIBRATED, text::HOW_TO_CALIBRATE, &stats.day);
                        out.show(&now, paused);
                        if started.elapsed().as_secs() < 2 { retry = Duration::from_secs(2); }
                        else if !asked && out.viewers.is_empty() { asked = true; notes.show("calibrate", text::N_UNCALIBRATED.0, text::N_UNCALIBRATED.1); }
                        continue;
                    }
                    Err(e) => { now = plain(Kind::Other, text::NO_PICTURE, &e, &stats.day); out.show(&now, paused); continue; }
                }
            }
        };
        let look = match w.check() {
            Ok(Some(l)) => l,
            Ok(None) => continue,
            Err(e) => { eprintln!("{e}"); now = plain(Kind::Other, text::NO_PICTURE, &e, &stats.day); out.show(&now, paused); watcher = None; continue; }
        };
        let dt = look.dt.min(5.0);
        let state = w.session.tracker.state;
        held = (state, if state == held.0 { held.1 + dt } else { 0.0 });
        let (count, secs, rate) = w.session.blinks.as_ref().map_or((0, 0.0, None), |b| (b.times.len(), b.watched, b.rate()));
        stats.add(dt, state, (count - blinks.0) as f32, secs - blinks.1);
        blinks = (count, secs);
        for r in remind.step(dt, state, rate, &cfg) {
            match r {
                Reminder::Slouch => notes.show("posture", text::N_SLOUCH.0, text::N_SLOUCH.1),
                Reminder::Tilt => notes.show("posture", text::N_TILT.0, text::N_TILT.1),
                Reminder::Blink => notes.show("blink", text::N_BLINK, &format!("About {:.0} blinks per minute lately.", rate.unwrap_or(0.0))),
                Reminder::Twenty => notes.show("twenty", text::N_TWENTY.0, text::N_TWENTY.1),
            }
        }
        if state == State::Upright { notes.close("posture"); }
        if saved.elapsed().as_secs() >= 60 { stats.save(); saved = Instant::now(); }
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
            let all: Vec<_> = [Kind::Upright, Kind::Slouch, Kind::Tilt, Kind::Away, Kind::Paused].iter().map(|k| picture(*k, min).data).collect();
            for (i, a) in all.iter().enumerate() {
                assert!(a.len() == 64 * 64 * 4 && !all[..i].contains(a));
                if let Ok(d) = std::env::var("JEJEG_ICONS") { std::fs::write(format!("{d}/{}{i}.argb", if min { "m" } else { "j" }), a).unwrap(); }
            }
        }
    }
}
