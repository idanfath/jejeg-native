use jejeg::stats;
use slint::{ModelRc, SharedString, VecModel};

pub fn big(s: &str) -> SharedString {
    let mut c = s.chars();
    c.next()
        .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
        .into()
}

pub fn list<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

pub fn dash() -> String {
    "—".into()
}

pub fn percent(d: &stats::Day) -> Option<f32> {
    (d.seen() >= 60.0).then(|| d.upright / d.seen() * 100.0)
}
