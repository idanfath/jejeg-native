use crate::{format::*, *};
use jejeg::{settings::config::Config, text::Text};
use slint::SharedString;

pub fn dress(ui: &App, c: &Config) {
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

pub fn camera_text(ui: &App, c: &Config) {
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
