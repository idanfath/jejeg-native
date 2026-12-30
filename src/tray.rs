use crate::{config::{self, Config}, die, posture::State, remind::{Reminder, Reminders}, stats::Stats, watcher::{calibrate, Watcher}};
use ksni::{blocking::TrayMethods, menu::StandardItem, MenuItem};
use std::{collections::HashMap, sync::mpsc::{channel, RecvTimeoutError, Sender}, thread, time::{Duration, Instant}};
use futures_util::StreamExt;
use zbus::{block_on, fdo::{DBusProxy, RequestNameFlags, RequestNameReply}, Connection, OwnedObjectPath, Proxy, Variant};

enum Cmd { Pause, Locked(bool), Calibrate, Quit }

const GREY: [u8; 3] = [150, 150, 150];

struct Icon { colour: [u8; 3], state: String, today: String, paused: bool, tx: Sender<Cmd> }

impl ksni::Tray for Icon {
    fn id(&self) -> String { "jejeg".into() }
    fn title(&self) -> String { format!("Jejeg: {}", self.state) }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        const N: i32 = 32;
        let [r, g, b] = self.colour;
        let data = (0..N * N).flat_map(|i| {
            let (x, y) = ((i % N) as f32 - 15.5, (i / N) as f32 - 15.5);
            [((12.5 - x.hypot(y)).clamp(0.0, 1.0) * 255.0) as u8, r, g, b]
        }).collect();
        vec![ksni::Icon { width: N, height: N, data }]
    }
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

pub fn run() {
    let (cfg, bad) = Config::load();
    let bus = block_on(Connection::session()).unwrap_or_else(|e| die(format!("no desktop session: {e}")));
    let owner = block_on(async { Ok::<_, zbus::Error>(DBusProxy::new(&bus).await?.request_name("com.zidanbox.Jejeg".try_into()?, RequestNameFlags::DO_NOT_QUEUE).await?) });
    if !matches!(owner, Ok(RequestNameReply::PrimaryOwner)) { die("already running, look for the dot in the top bar"); }
    let proxy = Proxy::new(&bus, "org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications");
    let proxy = block_on(proxy).ok();
    let mut notes = Notifier { proxy, ids: HashMap::new() };
    if !bad.is_empty() { notes.show("config", "Some settings were ignored", &bad.join("\n")); }

    let (tx, rx) = channel();
    let mut stats = Stats::new();
    let tray = Icon { colour: GREY, state: "Starting".into(), today: stats.day.summary(), paused: false, tx: tx.clone() }
        .assume_sni_available(true).spawn().unwrap_or_else(|e| die(format!("no tray: {e}")));
    thread::spawn(move || if let Err(e) = block_on(watch_lock(tx)) { eprintln!("can't tell when the screen is locked: {e}"); });

    let mut shown = (String::new(), String::new(), false);
    let mut show = |state: &str, colour: [u8; 3], today: String, paused: bool| {
        let now = (state.to_string(), today, paused);
        if now == shown { return; }
        shown = now.clone();
        tray.update(|t| { t.colour = colour; t.state = now.0; t.today = now.1; t.paused = now.2; });
    };

    let (mut paused, mut locked, mut retry, mut asked) = (false, false, Duration::ZERO, false);
    let mut watcher: Option<Watcher> = None;
    let (mut remind, mut saved, mut blinks) = (Reminders::new(), Instant::now(), (0, 0.0));
    loop {
        let idle = paused || locked;
        if idle {
            if watcher.take().is_some() { stats.save(); notes.close("posture"); }
            remind = Reminders::new();
            show(if paused { "Paused" } else { "Screen locked" }, GREY, stats.day.summary(), paused);
        }
        let wait = if idle { Duration::MAX } else { watcher.as_ref().map_or(retry, |w| w.pause(None)) };
        let cmd = if idle { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { rx.recv_timeout(wait) };
        match cmd {
            Ok(Cmd::Pause) => { paused = !paused; retry = Duration::ZERO; continue; }
            Ok(Cmd::Locked(l)) => { locked = l; retry = Duration::ZERO; continue; }
            Ok(Cmd::Calibrate) => {
                watcher = None;
                paused = false;
                show("Calibrating", GREY, stats.day.summary(), paused);
                notes.show("calibrate", "Sit up straight", "Look at the screen for 8 seconds.");
                let done = config::pick_webcam(None, &cfg.camera).and_then(|c| { let b = calibrate(&c.path, |_, _, _| {})?; config::save_calibration(&c, &b); Ok(()) });
                match done {
                    Ok(()) => notes.show("calibrate", "Calibrated", "This is now your straight position."),
                    Err(e) => notes.show("calibrate", "Calibration failed", &e),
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
                    Ok(Some(w)) => { blinks = (0, 0.0); watcher.insert(w) }
                    Ok(None) => {
                        show("Not calibrated yet", GREY, stats.day.summary(), paused);
                        if !asked { asked = true; notes.show("calibrate", "Jejeg needs a calibration", "Sit up straight, then choose Calibrate from the dot in the top bar."); }
                        continue;
                    }
                    Err(e) => { show(&format!("No picture: {e}"), GREY, stats.day.summary(), paused); continue; }
                }
            }
        };
        let look = match w.check() {
            Ok(Some(l)) => l,
            Ok(None) => continue,
            Err(e) => { eprintln!("{e}"); show(&format!("No picture: {e}"), GREY, stats.day.summary(), paused); watcher = None; continue; }
        };
        let dt = look.dt.min(5.0);
        let state = w.session.tracker.state;
        let (count, secs, rate) = w.session.blinks.as_ref().map_or((0, 0.0, None), |b| (b.times.len(), b.watched, b.rate()));
        stats.add(dt, state, (count - blinks.0) as f32, secs - blinks.1);
        blinks = (count, secs);
        for r in remind.step(dt, state, rate, &cfg) {
            match r {
                Reminder::Slouch => notes.show("posture", "Sit up straight", "You've been slouching for a while."),
                Reminder::Tilt => notes.show("posture", "Straighten your head", "It's been tilted to one side for a while."),
                Reminder::Blink => notes.show("blink", "Blink more", &format!("About {:.0} blinks per minute lately.", rate.unwrap_or(0.0))),
                Reminder::Twenty => notes.show("twenty", "Rest your eyes", "Look at something 6 metres away for 20 seconds."),
            }
        }
        if state == State::Upright { notes.close("posture"); }
        if saved.elapsed().as_secs() >= 60 { stats.save(); saved = Instant::now(); }
        let (name, colour) = match state {
            State::Upright => ("Upright", [70, 190, 90]),
            State::Slouch => ("Slouching", [225, 70, 60]),
            State::Lean => ("Tilted", [230, 175, 40]),
            State::Away => ("Away", GREY),
        };
        show(name, colour, stats.day.summary(), paused);
    }
    stats.save();
    notes.close("posture");
    tray.shutdown().wait();
}
