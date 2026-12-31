use crate::{format::*, state::*, *};
use jejeg::{
    camera::webcams,
    settings::{
        choices::{self, Row},
        config::Config,
        login,
    },
};
use slint::Model;

fn rows(c: &Config) -> Vec<Row> {
    let mut r = choices::rows(
        c,
        &webcams::list()
            .into_iter()
            .map(|w| w.name)
            .collect::<Vec<_>>(),
        login::is_on(),
    );
    let window = choices::window_rows(c);
    r.splice(1..1, window);
    r
}

pub fn show_rows(s: &mut State) {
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
