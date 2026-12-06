#[derive(Debug, PartialEq)]
pub enum Mode {
    Live,
    Tooling(Vec<String>),
    E2eWindow,
}

pub fn mode(mut args: Vec<String>) -> Mode {
    // Older Launch Services versions pass a process serial number when opening a bundle.
    if args.first().is_some_and(|arg| arg.starts_with("-psn_")) {
        args.remove(0);
    }
    match args.as_slice() {
        [] => Mode::Live,
        [flag] if flag == "--e2e-window" => Mode::E2eWindow,
        [flag] if flag == "--fixture-audio" => {
            Mode::Tooling(vec!["--tree".into(), "/dev/stdout".into()])
        }
        _ => Mode::Tooling(args),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classify(args: &[&str]) -> Mode {
        mode(args.iter().map(|arg| (*arg).to_owned()).collect())
    }

    #[test]
    fn only_normal_launches_start_the_menu_bar() {
        assert_eq!(classify(&[]), Mode::Live);
        assert_eq!(classify(&["-psn_0_123"]), Mode::Live);
        assert_eq!(classify(&["--e2e-window"]), Mode::E2eWindow);
        for args in [
            &["--window", "picker"][..],
            &["--scene", "settings"],
            &["--native", "--trace", "trace.json"],
            &["--unknown"],
        ] {
            assert!(matches!(classify(args), Mode::Tooling(_)), "{args:?}");
        }
    }

    #[test]
    fn fixtures_and_rune_outputs_use_the_offscreen_factory() {
        assert_eq!(
            classify(&["--fixture-audio"]),
            Mode::Tooling(vec!["--tree".into(), "/dev/stdout".into()])
        );
        let args = [
            "--fixture-audio",
            "--window",
            "picker",
            "--tree",
            "out.json",
        ];
        assert_eq!(
            classify(&args),
            Mode::Tooling(args.map(str::to_owned).into())
        );
    }
}
