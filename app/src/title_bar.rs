use slint::SharedString;

pub fn buttons(layout: &str) -> [Vec<SharedString>; 2] {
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
}
