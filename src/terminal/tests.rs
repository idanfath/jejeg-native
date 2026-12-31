use super::{
    keys::{keys, Key},
    look::Look,
    monitor::bar,
    pages::{Click, Ui},
    summary::{summary, timeline},
    tty::light,
};
use crate::{
    link::{Kind, Status},
    settings::{choices::rows, config::Config},
    stats,
    text::{self, Text},
};

fn bare(s: &str) -> String {
    let (mut o, mut c) = (String::new(), s.chars());
    while let Some(x) = c.next() {
        if x == '\x1b' {
            for y in c.by_ref() {
                if y.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            o.push(x);
        }
    }
    o
}
fn ui(min: bool, page: usize, s: Status) -> Ui {
    ui_in("en", min, page, s)
}
fn ui_in(language: &str, min: bool, page: usize, s: Status) -> Ui {
    let c = Config::parse(&format!(
        "slouch_after = 45\ncamera = HD: HD\nlanguage = {language}"
    ))
    .0;
    Ui {
        look: Look {
            exact: true,
            light: false,
            min,
            t: c.text(),
        },
        s: Some(s),
        page,
        rows: rows(&c, &["HD: HD".into()], false),
        at: 0,
        week: stats::week(),
        line: stats::timeline(),
        note: String::new(),
    }
}
fn status(slump: f32, side: bool) -> Status {
    let day = stats::Day {
        date: "2026-12-31".into(),
        upright: 5400.0,
        slouch: 1800.0,
        ..Default::default()
    };
    Status {
        kind: if slump > 1.0 {
            Kind::Slouch
        } else {
            Kind::Upright
        },
        label: "Word".into(),
        why: "Why".into(),
        dev: Some((slump, 0.25)),
        side,
        blinks: "off".into(),
        rest: Some(75.0),
        day,
    }
}

#[test]
fn every_page_fits_every_terminal() {
    for (min, page, w, h) in (0..3).flat_map(|p| {
        [
            (174, 42),
            (80, 24),
            (40, 40),
            (40, 31),
            (60, 15),
            (10, 2),
            (1, 1),
        ]
        .into_iter()
        .flat_map(move |(w, h)| [(true, p, w, h), (false, p, w, h)])
    }) {
        for s in [
            status(0.2, false),
            status(9.0, true),
            Status {
                dev: None,
                ..status(0.0, false)
            },
        ] {
            let id = ui_in("id", min, page, s.clone()).draw(w, h);
            assert!(
                id.len() == h && (w != 80 || id.iter().all(|l| bare(l).chars().count() <= 80)),
                "{min} {page} too wide in Indonesian"
            );
            let o = ui(min, page, s).draw(w, h);
            assert_eq!(o.len(), h, "{min} {page} {w}x{h}");
            if w > 1 {
                assert!(
                    o.iter()
                        .any(|l| l.contains(if page == 0 { "p pause" } else { "q close" })),
                    "{min} {page} {w}x{h} keys"
                );
            }
            if w == 80 {
                assert!(
                    o.iter().all(|l| bare(l).chars().count() <= 80),
                    "{min} {page} too wide"
                );
            }
        }
    }
}

#[test]
fn monitor_shows_the_level_the_limits_and_the_side_view() {
    let o = ui(false, 0, status(1.5, true))
        .draw(80, 24)
        .iter()
        .map(|l| bare(l))
        .collect::<Vec<_>>()
        .join("\n");
    println!("{o}");
    for t in [
        "▀▀▀",
        "WORD",
        "past limit",
        "can't be judged from the side",
        "75%",
        "1:15",
        "p pause",
    ] {
        assert!(o.contains(t), "{t}");
    }
    assert!(!ui(true, 0, status(0.1, false))
        .draw(80, 24)
        .concat()
        .contains('▀'));
    let l = Look {
        exact: true,
        light: false,
        min: true,
        t: &text::EN,
    };
    for v in [-1.0, 0.0, 0.5, 1.0, 1.05, 1.1, 1.5, 2.0, 9.0] {
        assert_eq!(bare(&bar(l, v)).chars().count(), 20, "{v}");
    }
}

#[test]
fn settings_show_values_written_by_hand() {
    let o = ui(true, 2, status(0.0, false))
        .draw(80, 24)
        .iter()
        .map(|l| bare(l))
        .collect::<Vec<_>>()
        .join("\n");
    println!("{o}");
    assert!(
        o.contains("[45 s]")
            && o.contains("[HD]")
            && o.contains("[Normal]")
            && o.contains("› Theme")
    );
}

#[test]
fn tabs_and_keys_stay_put() {
    for (min, w, h) in [
        (false, 80, 24),
        (true, 80, 24),
        (false, 174, 42),
        (true, 174, 42),
        (false, 60, 40),
        (false, 60, 15),
    ] {
        let at = |page, t: &str| {
            ui(min, page, status(0.1, false))
                .draw(w, h)
                .iter()
                .map(|l| bare(l))
                .enumerate()
                .find_map(|(y, l)| Some((l.find(t)?, y)))
                .unwrap()
        };
        for t in ["1 Monitor", "q close", "Q stop"] {
            assert!((1..3).all(|p| at(p, t) == at(0, t)), "{t} moves at {w}x{h}");
        }
    }
}

#[test]
fn both_languages_fit_their_columns_and_use_the_same_keys() {
    let all = |l| ui_in(l, true, 2, status(0.0, false));
    for u in [all("en"), all("id")] {
        for r in &u.rows {
            assert!(
                r.name.chars().count() <= 18 && r.help.chars().count() <= 58,
                "{}: {}",
                r.name,
                r.help
            );
        }
        for k in [u.look.t.slouch, u.look.t.tilt] {
            assert!(k.len() < 8, "{k}");
        }
        for k in [u.look.t.blinks, u.look.t.upright_today, u.look.t.next_break] {
            assert!(k.len() < 16, "{k}");
        }
    }
    let keys = |t: &Text| {
        [t.k_close, t.k_stop, t.k_calibrate, t.k_pause, t.k_resume].map(|k| k.as_bytes()[0])
    };
    assert_eq!(keys(&text::EN), keys(&text::ID));
    assert_eq!(keys(&text::EN), *b"qQcpp");
}

#[test]
fn timeline_fits_and_lines_up_with_its_hours() {
    let l = Look {
        exact: true,
        light: false,
        min: true,
        t: &text::EN,
    };
    let mut day = vec![b'.'; 1440];
    assert_eq!(bare(&timeline(l, &day, 60)[0]), "nothing yet");
    day[9 * 60 + 20..11 * 60].fill(b'u');
    day[10 * 60..10 * 60 + 10].fill(b's');
    day[10 * 60 + 30..10 * 60 + 50].fill(b'a');
    let [track, hours] = timeline(l, &day, 60);
    assert_eq!(
        bare(&hours),
        "09:00          09:30          10:00          10:30"
    );
    assert_eq!(
        bare(&track),
        " ".repeat(10) + &"━".repeat(35) + &"─".repeat(10) + &"━".repeat(5)
    );
    assert_eq!(track.matches("\x1b[91m").count(), 5);
    day.fill(b'u');
    for w in [48, 60, 78] {
        assert!(bare(&timeline(l, &day, w)[0]).chars().count() <= w);
    }
    let full = stats::Day {
        upright: 9e4,
        slouch: 9e4,
        tilted: 9e4,
        blinks: 900.0,
        blink_secs: 900.0,
        ..Default::default()
    };
    let page = summary(
        Look { t: &text::ID, ..l },
        &vec![(0, 31, Some(full)); 7],
        &day,
        60,
    );
    assert!(
        page.len() <= 13 && page.iter().all(|l| bare(l).chars().count() <= 60),
        "{page:?}"
    );
}

#[test]
fn clicks_land_on_what_is_drawn() {
    for (min, w, h) in [
        (false, 80, 24),
        (true, 80, 24),
        (false, 174, 42),
        (true, 174, 42),
        (false, 60, 40),
    ] {
        for page in 0..3 {
            let u = ui(min, page, status(0.1, false));
            let lines: Vec<String> = u.draw(w, h).iter().map(|l| bare(l)).collect();
            let line = |t: &str| {
                lines
                    .iter()
                    .position(|l| l.contains(t))
                    .unwrap_or_else(|| panic!("{t} not drawn"))
            };
            let click = |t: &str| {
                let y = line(t);
                u.click(
                    lines[y][..lines[y].find(t).unwrap()].chars().count(),
                    y,
                    w,
                    h,
                )
            };
            assert_eq!(
                (click("1 Monitor"), click("3 Settings")),
                (Click::Key('1'), Click::Key('3'))
            );
            assert_eq!(
                (
                    click("q close"),
                    click("Q stop"),
                    u.click(w - 1, line("q close"), w, h),
                    u.click(0, 0, w, h)
                ),
                (
                    Click::Key('q'),
                    Click::Key('Q'),
                    Click::Nothing,
                    Click::Nothing
                )
            );
            if page == 0 {
                assert_eq!(
                    (click("c cal"), click("upright today")),
                    (Click::Key('c'), Click::Nothing)
                );
            }
            if page < 2 {
                continue;
            }
            assert_eq!(
                (click("↑↓"), click("Theme")),
                (Click::Nothing, Click::Setting(0, None))
            );
            for (i, r) in u.rows.iter().enumerate() {
                let y = line(r.name);
                let start = u.frame(w, h).0 + 21;
                for (j, (t, _)) in r.choices.iter().enumerate() {
                    let from = lines[y].char_indices().nth(start).unwrap().0;
                    let at = start + lines[y][from..].find(t.as_str()).unwrap();
                    assert_eq!(
                        u.click(at, y, w, h),
                        Click::Setting(i, Some(j)),
                        "{} {t}",
                        r.name
                    );
                }
            }
        }
    }
}

#[test]
fn keys_and_terminal_answers() {
    assert_eq!(
        keys(b"\x1b[<0;12;3M\x1b[<0;12;3m\x1b[<65;1;1Mq"),
        [Key::Click(11, 2), Key::Down, Key::Char('q')]
    );
    assert_eq!(
        keys(b"q\x1b[A\x1bOB\x1b[1;5C\x1b[3~\x1b3"),
        [
            Key::Char('q'),
            Key::Up,
            Key::Down,
            Key::Char('\x1b'),
            Key::Char('3')
        ]
    );
    assert!(
        light("\x1b]11;rgb:ffff/ffff/dddd\x07\x1b[?62c")
            && !light("\x1b]11;rgb:1e/1e/1e\x1b\\")
            && !light("\x1b[?6c")
    );
}
