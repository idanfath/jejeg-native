use crate::{format::*, settings::show_rows, state::*, summary::show_summary, texts::dress, *};
use jejeg::{
    link::{Kind, Status},
    settings::config::Config,
};
use slint::Image;
use std::{io::Read, time::Instant};

pub fn show(ui: &App, s: &Status) {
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
