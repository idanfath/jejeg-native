use jejeg::{
    config::{self, Config},
    link::{self, Kind, Status},
    settings::{self, Row},
    stats,
    text::Text,
    watcher::PICTURE,
};
use slint::{Image, Model, ModelRc, Rgb8Pixel, SharedPixelBuffer, SharedString, VecModel};
use std::{
    cell::RefCell,
    io::{BufRead, BufReader, Read},
    os::unix::net::UnixStream,
    process::Command,
    rc::Rc,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

slint::include_modules!();

struct State {
    config: Config,
    rows: Vec<Row>,
    shown: Rc<VecModel<Setting>>,
    read: Instant,
    seen: Instant,
    camera_off: bool,
}
thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }
fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with_borrow_mut(|s| f(s.as_mut().unwrap()))
}

type Link = Arc<Mutex<UnixStream>>;
fn send(l: &Link, cmd: &str) {
    link::send(&l.lock().unwrap(), cmd);
}

fn big(s: &str) -> SharedString {
    let mut c = s.chars();
    c.next()
        .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
        .into()
}
fn list<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}
fn dash() -> String {
    "—".into()
}
fn percent(d: &stats::Day) -> Option<f32> {
    (d.seen() >= 60.0).then(|| d.upright / d.seen() * 100.0)
}

fn dress(ui: &App, c: &Config) {
    let t: &Text = c.text();
    ui.set_minimalist(c.minimalist);
    ui.set_colours(c.colours as i32);
    ui.set_titlebar(c.titlebar);
    ui.set_pages(list(
        t.pages
            .iter()
            .chain([&t.about])
            .map(|p| SharedString::from(*p))
            .collect(),
    ));
    ui.set_slouch_name(big(t.slouch));
    ui.set_tilt_name(big(t.tilt));
    ui.set_blinks_name(big(t.blinks));
    ui.set_upright_name(big(t.upright_today));
    ui.set_break_name(big(t.next_break));
    ui.set_calibrate_text(t.calibrate.into());
    ui.set_pause_texts(list(vec![t.pause.into(), t.resume.into()]));
    ui.set_camera_texts(list(
        [
            t.show_camera,
            if c.minimalist {
                t.hide_camera
            } else {
                t.show_level
            },
        ]
        .map(SharedString::from)
        .into(),
    ));
    if ui.get_state().is_empty() {
        ui.set_state(t.starting.into());
        ui.set_pause_text(t.pause.into());
        for set in [
            App::set_slouch_note,
            App::set_tilt_note,
            App::set_blinks,
            App::set_upright,
            App::set_break,
        ] {
            set(ui, dash().into());
        }
    }
    ui.set_camera_off(t.webcam_off.into());
    ui.set_camera_legend(t.camera_legend.into());
    camera_text(ui, c);
    ui.set_today_name(t.today.into());
    ui.set_nothing_yet(t.nothing_yet.into());
    ui.set_week_name(t.last_week.into());
    ui.set_about_text(t.about_text.into());
    ui.set_version(format!("{} {}", t.version, env!("CARGO_PKG_VERSION")).into());
    ui.set_font_credit(t.font_credit.into());
}

fn camera_text(ui: &App, c: &Config) {
    let t = c.text();
    ui.set_camera_text(
        if !ui.get_camera() {
            t.show_camera
        } else if c.minimalist {
            t.hide_camera
        } else {
            t.show_level
        }
        .into(),
    );
}

fn rows(c: &Config) -> Vec<Row> {
    let mut r = settings::rows(
        c,
        &config::webcams()
            .into_iter()
            .map(|w| w.name)
            .collect::<Vec<_>>(),
        config::starts_at_login(),
    );
    let window = settings::window_rows(c);
    r.splice(1..1, window);
    r
}

fn show_rows(s: &mut State) {
    s.rows = rows(&s.config);
    let new: Vec<Setting> = s
        .rows
        .iter()
        .map(|r| Setting {
            name: r.name.into(),
            help: r.help.into(),
            choices: list(r.choices.iter().map(|c| c.0.as_str().into()).collect()),
            at: r.at as i32,
            list: r.key == "camera",
        })
        .collect();
    if s.shown.row_count() != new.len() {
        s.shown.set_vec(new);
        return;
    }
    for (i, mut n) in new.into_iter().enumerate() {
        let old = s.shown.row_data(i).unwrap();
        if old.choices.iter().eq(n.choices.iter()) {
            n.choices = old.choices.clone();
        }
        if (&old.name, &old.help, old.at, &old.choices) != (&n.name, &n.help, n.at, &n.choices) {
            s.shown.set_row_data(i, n);
        }
    }
}

fn show_summary(ui: &App, c: &Config, today: Option<&stats::Day>) {
    let t = c.text();
    let mut week = stats::week();
    if let (Some(last), Some(d)) = (week.last_mut(), today) {
        last.2 = Some(d.clone());
    }
    if let Some((_, _, day)) = week.last() {
        let d = day.clone().unwrap_or_default();
        ui.set_today_names(list(
            [t.upright_col, t.slouching_row, t.tilted_row, t.blinks]
                .map(big)
                .into(),
        ));
        let values = [
            percent(&d).map_or_else(dash, |p| format!("{p:.0}%")),
            stats::time(d.slouch, t),
            stats::time(d.tilted, t),
            if d.blink_secs >= 60.0 {
                format!("{:.0} {}", d.blinks / d.blink_secs * 60.0, t.per_min)
            } else {
                dash()
            },
        ];
        ui.set_today_values(list(values.map(SharedString::from).into()));
    }
    let n = week.len();
    ui.set_week(list(
        week.iter()
            .enumerate()
            .map(|(i, (wday, mday, d))| {
                let p = d.as_ref().and_then(percent);
                DayRow {
                    name: format!("{} {mday}", t.days[*wday]).into(),
                    percent: p.map_or(-1, |p| p.round() as i32),
                    watched: p
                        .map_or(String::new(), |_| {
                            stats::time(d.as_ref().unwrap().seen(), t)
                        })
                        .into(),
                    today: i + 1 == n,
                }
            })
            .collect(),
    ));
    let (runs, hours) = timeline(&stats::timeline());
    ui.set_runs(list(runs));
    ui.set_hours(list(hours));
}

fn timeline(line: &[u8]) -> (Vec<Run>, Vec<Hour>) {
    let watched = |m: &u8| *m != b'.';
    let (Some(first), Some(last)) = (
        line.iter().position(watched),
        line.iter().rposition(watched),
    ) else {
        return Default::default();
    };
    let fit = |label: usize| (first / label * label, (last / label + 1) * label);
    let label = [15, 30, 60, 120, 180]
        .into_iter()
        .find(|l| {
            let (a, b) = fit(*l);
            (b - a) / l <= 9
        })
        .unwrap_or(180);
    let (from, to) = fit(label);
    let at = |m: usize| (m - from) as f32 / (to - from) as f32;
    let mut runs = Vec::new();
    let mut m = from;
    while m < to {
        let end = (m..to).find(|i| line[*i] != line[m]).unwrap_or(to);
        if let Some(kind) = b"usa".iter().position(|c| *c == line[m]) {
            runs.push(Run {
                from: at(m),
                to: at(end),
                kind: kind as i32,
            });
        }
        m = end;
    }
    (
        runs,
        (from..to)
            .step_by(label)
            .map(|m| Hour {
                at: at(m),
                name: format!("{:02}:{:02}", m / 60, m % 60).into(),
            })
            .collect(),
    )
}

fn show(ui: &App, s: &Status) {
    let new = Config::load().0;
    with(|st| {
        if st.config != new {
            st.config = new;
            dress(ui, &st.config);
            show_rows(st);
        }
    });
    let c = with(|st| st.config.clone());
    let t = c.text();
    ui.set_state(s.label.as_str().into());
    ui.set_why(
        if s.why == t.how_to_calibrate {
            t.how_to_click
        } else {
            &s.why
        }
        .into(),
    );
    ui.set_out(matches!(s.kind, Kind::Slouch | Kind::Tilt));
    ui.set_on(s.dev.is_some());
    ui.set_side(s.side && s.dev.is_some());
    let (slump, lean) = s.dev.unwrap_or_default();
    let k = 1.5 / lean.hypot(slump).max(1.5);
    ui.set_slump(slump * k);
    ui.set_lean(lean * k);
    ui.set_slouch_note(
        if s.dev.is_none() {
            dash()
        } else {
            if slump > 1.0 { t.past_limit } else { t.ok }.to_string()
        }
        .into(),
    );
    ui.set_tilt_note(
        if s.dev.is_none() || s.side {
            dash()
        } else {
            format!("{:.0}°", lean.abs() * 12.0)
        }
        .into(),
    );
    ui.set_blinks(s.blinks.as_str().into());
    ui.set_upright(
        percent(&s.day)
            .map_or_else(dash, |p| format!("{p:.0}%"))
            .into(),
    );
    ui.set_break(
        s.rest
            .map_or_else(dash, |r| format!("{}:{:02}", r as u32 / 60, r as u32 % 60))
            .into(),
    );
    ui.set_pause_text(
        if s.kind == Kind::Paused {
            t.resume
        } else {
            t.pause
        }
        .into(),
    );
    if s.kind == Kind::Paused || with(|st| st.seen.elapsed().as_secs() >= 2) {
        ui.set_has_picture(false);
        ui.set_picture(Image::default());
    }
    if ui.get_page() == 1
        && with(|st| {
            let due = st.read.elapsed().as_secs() >= 5;
            if due {
                st.read = Instant::now();
            }
            due
        })
    {
        show_summary(ui, &c, Some(&s.day));
    }
}

fn listen(ui: slint::Weak<App>, l: Link, mut bg: UnixStream) {
    let mut rgb = vec![0; PICTURE.0 * PICTURE.1 * 3];
    loop {
        let mut from = BufReader::new(&bg);
        let mut line = String::new();
        while {
            line.clear();
            from.read_line(&mut line).is_ok_and(|n| n > 0)
        } {
            let done = if let Some(marks) = line.strip_prefix("P ") {
                if from.read_exact(&mut rgb).is_err() {
                    break;
                }
                let m: Vec<f32> = marks
                    .split_whitespace()
                    .filter_map(|x| x.parse().ok())
                    .collect();
                let picture = SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(
                    &rgb,
                    PICTURE.0 as u32,
                    PICTURE.1 as u32,
                );
                ui.upgrade_in_event_loop(move |ui| {
                    if !ui.get_camera() || with(|s| s.camera_off) {
                        return;
                    }
                    with(|s| s.seen = Instant::now());
                    ui.set_picture(Image::from_rgb8(picture));
                    if let [x, y, base] = m[..] {
                        ui.set_eye_x(x);
                        ui.set_eye_y(y);
                        ui.set_eye_base(base);
                    }
                    ui.set_has_picture(true);
                })
            } else if let Some(pid) = line.strip_prefix("W ") {
                if pid.trim() == std::process::id().to_string() {
                    continue;
                }
                std::process::exit(0);
            } else {
                let Some(s) = Status::parse(&line) else { break };
                ui.upgrade_in_event_loop(move |ui| show(&ui, &s))
            };
            if done.is_err() {
                return;
            }
        }
        thread::sleep(Duration::from_millis(100));
        let Some(again) = link::connect() else {
            let _ = slint::quit_event_loop();
            return;
        };
        *l.lock().unwrap() = again.try_clone().unwrap_or_else(|e| jejeg::die(e));
        bg = again;
        let l = l.clone();
        let _ = ui.upgrade_in_event_loop(move |ui| {
            if ui.get_camera() {
                send(&l, "picture on");
            }
        });
    }
}

fn buttons(layout: &str) -> [Vec<SharedString>; 2] {
    let (l, r) = layout
        .trim()
        .trim_matches('\'')
        .split_once(':')
        .unwrap_or(("", ""));
    let known = |s: &str| {
        s.split(',')
            .filter(|b| ["close", "minimize", "maximize"].contains(b))
            .map(SharedString::from)
            .collect::<Vec<_>>()
    };
    let both = [known(l), known(r)];
    if both.iter().all(|b| b.is_empty()) {
        [
            vec![],
            ["minimize", "maximize", "close"]
                .map(SharedString::from)
                .into(),
        ]
    } else {
        both
    }
}

fn main() {
    let bg = link::connect().unwrap_or_else(link::start);
    let _ = slint::set_xdg_app_id("jejeg");
    let ui = App::new().unwrap_or_else(|e| jejeg::die(format!("can't open a window: {e}")));
    let layout = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.wm.preferences", "button-layout"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let [left, right] = buttons(&layout);
    ui.set_left_buttons(list(left));
    ui.set_right_buttons(list(right));
    let l: Link = Arc::new(Mutex::new(bg.try_clone().unwrap_or_else(|e| jejeg::die(e))));
    let mut state = State {
        config: Config::load().0,
        rows: Vec::new(),
        shown: Rc::new(VecModel::default()),
        read: Instant::now(),
        seen: Instant::now(),
        camera_off: false,
    };
    dress(&ui, &state.config);
    show_rows(&mut state);
    ui.set_settings(state.shown.clone().into());
    STATE.set(Some(state));

    let to = l.clone();
    ui.on_pause(move || send(&to, "pause"));
    let to = l.clone();
    ui.on_calibrate(move || send(&to, "calibrate"));
    let (to, weak) = (l.clone(), ui.as_weak());
    ui.on_toggle_camera(move || {
        let ui = weak.unwrap();
        let on = !ui.get_camera();
        ui.set_camera(on);
        if !on {
            ui.set_has_picture(false);
            ui.set_picture(Image::default());
        }
        send(&to, if on { "picture on" } else { "picture off" });
        with(|s| camera_text(&ui, &s.config));
    });
    let (to, weak) = (l.clone(), ui.as_weak());
    ui.on_turned(move |page| {
        let ui = weak.unwrap();
        with(|s| s.camera_off = page != 0);
        if ui.get_camera() {
            ui.set_has_picture(false);
            send(
                &to,
                if page == 0 {
                    "picture on"
                } else {
                    "picture off"
                },
            );
        }
        if page == 1 {
            show_summary(&ui, &with(|s| s.config.clone()), None);
        }
        if page == 2 {
            with(show_rows);
        }
    });
    let (to, weak) = (l.clone(), ui.as_weak());
    ui.on_choose(move |row, i| {
        let ui = weak.unwrap();
        with(|s| {
            let r = &s.rows[row as usize];
            if r.at == i as usize {
                return;
            }
            let done = settings::choose(r, i as usize);
            s.config = Config::load().0;
            ui.set_note(
                done.err()
                    .map_or(String::new(), |e| {
                        format!("{}: {e}", s.config.text().not_saved)
                    })
                    .into(),
            );
            dress(&ui, &s.config);
            show_rows(s);
        });
        send(&to, "reload");
    });
    let weak = ui.as_weak();
    ui.on_window_button(move |b| {
        let ui = weak.unwrap();
        let w = ui.window();
        match b.as_str() {
            "close" => {
                let _ = slint::quit_event_loop();
            }
            "minimize" => w.set_minimized(true),
            _ => w.set_maximized(!w.is_maximized()),
        }
    });

    send(&l, &format!("window {}", std::process::id()));
    let (weak, to) = (ui.as_weak(), l.clone());
    thread::spawn(move || listen(weak, to, bg));
    if let Err(e) = ui.run() {
        jejeg::die(e);
    }
    if !Config::load().0.tray {
        link::stop();
        return;
    }
    let told = config::data_dir().join("told-about-tray");
    if !told.exists()
        && std::fs::create_dir_all(config::data_dir())
            .and_then(|_| std::fs::write(&told, ""))
            .is_ok()
    {
        send(&l, "closed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn buttons_go_where_the_desktop_wants_them() {
        let names = |l: &str| buttons(l).map(|v| v.join(","));
        assert_eq!(
            names("'close,minimize,maximize:'\n"),
            ["close,minimize,maximize", ""]
        );
        assert_eq!(names("'appmenu:close'"), ["", "close"]);
        assert_eq!(names(""), ["", "minimize,maximize,close"]);
    }

    #[test]
    fn timeline_covers_the_watched_part() {
        let mut d = vec![b'.'; 1440];
        assert!(timeline(&d).0.is_empty());
        d[9 * 60..10 * 60].fill(b'u');
        d[9 * 60 + 30..9 * 60 + 45].fill(b's');
        let (r, h) = timeline(&d);
        assert_eq!(
            r.iter().map(|r| (r.from, r.to, r.kind)).collect::<Vec<_>>(),
            [(0.0, 0.5, 0), (0.5, 0.75, 1), (0.75, 1.0, 0)]
        );
        assert_eq!((h.len(), h[0].name.as_str()), (4, "09:00"));
        d.fill(b'a');
        assert_eq!(timeline(&d).1.len(), 8);
    }
}
