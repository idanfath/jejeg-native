mod connection;
mod format;
mod monitor;
mod settings;
mod state;
mod summary;
mod texts;
mod title_bar;

use connection::{listen, send, Link};
use format::list;
use jejeg::{
    link,
    settings::{choices, config::Config, folders},
};
use settings::show_rows;
use slint::{Image, VecModel};
use state::{with, State, STATE};
use std::{
    process::Command,
    rc::Rc,
    sync::{Arc, Mutex},
    thread,
    time::Instant,
};
use summary::show_summary;
use texts::{camera_text, dress};
use title_bar::buttons;

slint::include_modules!();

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
            let done = choices::choose(r, i as usize);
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
    let told = folders::data().join("told-about-tray");
    if !told.exists()
        && std::fs::create_dir_all(folders::data())
            .and_then(|_| std::fs::write(&told, ""))
            .is_ok()
    {
        send(&l, "closed");
    }
}
