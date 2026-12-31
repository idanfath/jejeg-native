use jejeg::{config::Config, link::{self, Kind, Status}, text::Text};
use std::{io::{BufRead, BufReader}, os::unix::net::UnixStream, thread, time::Duration};

slint::include_modules!();

fn big(s: &str) -> slint::SharedString {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect()).into()
}

fn show(ui: &App, s: &Status, c: &Config) {
    let t: &Text = c.text();
    ui.set_minimalist(c.minimalist);
    ui.set_state(s.label.as_str().into());
    ui.set_why(if s.why == t.how_to_calibrate { t.how_to_click } else { &s.why }.into());
    ui.set_out(matches!(s.kind, Kind::Slouch | Kind::Tilt));
    ui.set_on(s.dev.is_some());
    ui.set_side(s.side && s.dev.is_some());
    let (slump, lean) = s.dev.unwrap_or_default();
    let k = 1.5 / lean.hypot(slump).max(1.5);
    ui.set_slump(slump * k);
    ui.set_lean(lean * k);
    let dash = || "—".to_string();
    ui.set_slouch_name(big(t.slouch));
    ui.set_slouch_note(if s.dev.is_none() { dash() } else { if slump > 1.0 { t.past_limit } else { t.ok }.to_string() }.into());
    ui.set_tilt_name(big(t.tilt));
    ui.set_tilt_note(if s.dev.is_none() { dash() } else if s.side { t.no_tilt.to_string() } else { format!("{:.0}°", lean.abs() * 12.0) }.into());
    ui.set_blinks_name(big(t.blinks));
    ui.set_blinks(s.blinks.as_str().into());
    let seen = s.day.seen();
    ui.set_upright_name(big(t.upright_today));
    ui.set_upright(if seen < 60.0 { dash() } else { format!("{:.0}%", s.day.upright / seen * 100.0) }.into());
    ui.set_break_name(big(t.next_break));
    ui.set_break(s.rest.map_or_else(dash, |r| format!("{}:{:02}", r as u32 / 60, r as u32 % 60)).into());
    ui.set_pause_text(if s.kind == Kind::Paused { t.resume } else { t.pause }.into());
    ui.set_calibrate_text(t.calibrate.into());
}

fn listen(ui: slint::Weak<App>, mut bg: UnixStream) {
    loop {
        for l in BufReader::new(&bg).lines().map_while(Result::ok) {
            let Some(s) = Status::parse(&l) else { break };
            let c = Config::load().0;
            if ui.upgrade_in_event_loop(move |ui| show(&ui, &s, &c)).is_err() { return; }
        }
        thread::sleep(Duration::from_millis(100));
        match link::connect() { Some(again) => bg = again, None => { let _ = slint::quit_event_loop(); return; } }
    }
}

fn main() {
    let bg = link::connect().unwrap_or_else(link::start);
    let ui = App::new().unwrap_or_else(|e| jejeg::die(format!("can't open a window: {e}")));
    let send = |cmd: &'static str| move || if let Some(s) = link::connect() { link::send(&s, cmd); };
    ui.on_pause(send("pause"));
    ui.on_calibrate(send("calibrate"));
    let weak = ui.as_weak();
    thread::spawn(move || listen(weak, bg));
    let done = ui.run();
    if let Err(e) = done { jejeg::die(e); }
    if !Config::load().0.tray { link::stop(); }
}
