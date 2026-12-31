use crate::*;
use jejeg::settings::{choices::Row, config::Config};
use slint::VecModel;
use std::{cell::RefCell, rc::Rc, time::Instant};

pub struct State {
    pub config: Config,
    pub rows: Vec<Row>,
    pub shown: Rc<VecModel<Setting>>,
    pub read: Instant,
    pub seen: Instant,
    pub camera_off: bool,
}

thread_local! { pub static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }

pub fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with_borrow_mut(|s| f(s.as_mut().unwrap()))
}
