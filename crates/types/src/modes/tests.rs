use super::fixtures::{FIXTURE_ULTRAWIDE, mode};
use super::*;

const SYNTHETIC_MACBOOK: [ModeInfo; 8] = [
    mode(1, (1147, 745), (2294, 1490), 120_000, 0x3, true),
    mode(2, (1352, 878), (2704, 1756), 120_000, 0x3, true),
    mode(3, (1512, 982), (3024, 1964), 0, 0x200_0007, true),
    mode(4, (1800, 1169), (3600, 2338), 120_000, 0x3, true),
    mode(5, (1800, 1169), (3600, 2338), 0, 0x3, true),
    mode(6, (1512, 945), (3024, 1890), 120_000, 0x3, true),
    mode(7, (3024, 1964), (3024, 1964), 60_000, 0x200_0003, true),
    mode(8, (1512, 982), (3024, 1964), 120_000, 0x200_0003, true),
];

fn dell_mode(id: i32) -> &'static ModeInfo {
    FIXTURE_ULTRAWIDE.iter().find(|mode| mode.id == id).unwrap()
}

#[test]
fn dell_offers_hidpi_and_native_1x() {
    let list = mode_list(&FIXTURE_ULTRAWIDE, Some(dell_mode(120)));
    assert_eq!(
        list.choices
            .iter()
            .map(|choice| choice.target.id)
            .collect::<Vec<_>>(),
        [21, 39, 64, 120, 137, 143, 174]
    );
    assert!(
        list.choices[..6]
            .iter()
            .all(|choice| choice.target.resolution.hidpi())
    );
    assert!(list.choices[6].native);
}

#[test]
fn dell_hides_non_gui_and_other_aspect() {
    for id in [65, 72, 74, 230] {
        assert_eq!(
            find(&FIXTURE_ULTRAWIDE, dell_mode(id).resolution, None),
            None
        );
    }
    for flags in [
        VALID,
        SAFE,
        NEVER_SHOW,
        INTERLACED,
        TELEVISION,
        STRETCHED,
        REQUIRES_PAN,
    ] {
        let mode = ModeInfo {
            flags: flags | if flags <= SAFE { 0 } else { VALID | SAFE },
            ..*dell_mode(120)
        };
        assert!(mode_list(&[mode], None).choices.is_empty());
    }
    assert!(
        mode_list(
            &[ModeInfo {
                desktop: false,
                ..*dell_mode(120)
            }],
            None
        )
        .choices
        .is_empty()
    );
}

#[test]
fn duplicates_collapse() {
    let list = mode_list(&FIXTURE_ULTRAWIDE, Some(dell_mode(119)));
    assert_eq!(list.current_choice().unwrap().target.id, 120);
    assert_eq!(list.choices[0].target.id, 21);
    let list = mode_list(&FIXTURE_ULTRAWIDE, Some(dell_mode(22)));
    assert_eq!(list.current_choice().unwrap().target.id, 22);
}

#[test]
fn keeps_current_refresh() {
    let list = mode_list(&FIXTURE_ULTRAWIDE, Some(dell_mode(123)));
    let choice = list.current_choice().unwrap();
    assert_eq!(choice.target.resolution, dell_mode(120).resolution);
    assert_eq!(choice.target.id, 123);
    assert_eq!(choice.target.refresh_mhz, 60_000);
    assert!(choice.default);

    let current = ModeInfo {
        refresh_mhz: 59_940,
        ..*dell_mode(123)
    };
    let list = mode_list(&FIXTURE_ULTRAWIDE, Some(&current));
    let choice = list.current_choice().unwrap();
    assert_eq!(choice.target.id, 123);
    assert_eq!(choice.target.refresh_mhz, 59_940);
    assert!(choice.default);
    assert_eq!(
        find(
            &FIXTURE_ULTRAWIDE,
            dell_mode(137).resolution,
            Some(&current)
        ),
        Some(*dell_mode(140))
    );
    assert_eq!(
        find(
            &FIXTURE_ULTRAWIDE,
            dell_mode(143).resolution,
            Some(&current)
        ),
        Some(*dell_mode(143))
    );
}

#[test]
fn current_off_list_is_kept() {
    let current = dell_mode(74);
    let list = mode_list(&FIXTURE_ULTRAWIDE, Some(current));
    let choice = list.current_choice().unwrap();
    assert_eq!(choice.target, (*current).into());
    assert!(choice.low_resolution);
}

#[test]
fn builtin_drops_below_notch() {
    let list = mode_list(&SYNTHETIC_MACBOOK, Some(&SYNTHETIC_MACBOOK[2]));
    assert_eq!(
        list.choices
            .iter()
            .map(|choice| choice.target.resolution.width)
            .collect::<Vec<_>>(),
        [1147, 1352, 1512, 1800, 3024]
    );
    assert_eq!(list.current_choice().unwrap().target.id, 3);
    assert!(list.choices.last().unwrap().native);
}

#[test]
fn zero_refresh_is_valid() {
    let current = &SYNTHETIC_MACBOOK[2];
    assert_eq!(
        find(
            &SYNTHETIC_MACBOOK,
            SYNTHETIC_MACBOOK[4].resolution,
            Some(current)
        )
        .unwrap()
        .refresh_mhz,
        0
    );
    assert_eq!(refresh_label(0), "Variable");
    assert_eq!(refresh_label(120_000), "120 Hz");
    assert_eq!(refresh_label(59_940), "59.94 Hz");
    assert_eq!(refresh_label(59_999), "59.999 Hz");
}

#[test]
fn non_hidpi_keeps_1x() {
    let modes = [*dell_mode(65), *dell_mode(174)];
    let list = mode_list(&modes, None);
    assert_eq!(list.choices.len(), 2);
    assert!(
        list.choices
            .iter()
            .all(|choice| !choice.native && !choice.low_resolution)
    );

    let modes = [*dell_mode(65), *dell_mode(72), *dell_mode(137)];
    let list = mode_list(&modes, None);
    assert_eq!(list.choices.len(), 1);
    assert_eq!(list.choices[0].target.id, 137);
}

#[test]
fn sorted_by_width() {
    let mut modes = FIXTURE_ULTRAWIDE;
    modes.reverse();
    let list = mode_list(&modes, Some(dell_mode(74)));
    assert!(list.choices.windows(2).all(|pair| {
        let first = pair[0].target.resolution;
        let second = pair[1].target.resolution;
        (first.width, first.height) <= (second.width, second.height)
    }));
}

#[test]
fn find_matches_mode_list_representative() {
    for current in &FIXTURE_ULTRAWIDE {
        for choice in mode_list(&FIXTURE_ULTRAWIDE, Some(current)).choices {
            assert_eq!(
                find(&FIXTURE_ULTRAWIDE, choice.target.resolution, Some(current)).map(Into::into),
                Some(choice.target)
            );
        }
    }
}

#[test]
fn resolution_id_round_trip_and_rejects_garbage() {
    let resolution = dell_mode(120).resolution;
    assert_eq!(resolution.id(), "3072x1280@6144x2560");
    assert_eq!(Resolution::parse(&resolution.id()), Some(resolution));
    for bad in [
        "",
        "3072x1280",
        "-1x2@3x4",
        "1x2@3x4@5x6",
        "1x2@3x0",
        "+1x2@3x4",
        "1x2@3x4294967296",
    ] {
        assert_eq!(Resolution::parse(bad), None);
    }
}

#[test]
fn titles() {
    let list = mode_list(&FIXTURE_ULTRAWIDE, Some(dell_mode(74)));
    let title = |id| {
        list.choices
            .iter()
            .find(|choice| choice.target.resolution == dell_mode(id).resolution)
            .unwrap()
            .title()
    };
    assert_eq!(title(120), "3072 × 1280 — Default");
    assert_eq!(title(174), "6144 × 2560 — Native");
    assert_eq!(title(74), "1920 × 1080 — Low Resolution");
    assert_eq!(title(137), "3360 × 1400");
}

#[test]
fn empty() {
    assert_eq!(mode_list(&[], None), ModeList::default());
    let current = dell_mode(120);
    assert_eq!(
        mode_list(&[], Some(current)),
        ModeList {
            choices: vec![],
            current: Some((*current).into())
        }
    );
}
