use super::{ModeInfo, ModeList, Resolution, mode_list};

pub(super) const FIXTURE_ULTRAWIDE: [ModeInfo; 15] = [
    mode(21, (1280, 533), (2560, 1066), 120_000, 0x3, true),
    mode(22, (1280, 533), (2560, 1066), 120_000, 0x3, true),
    mode(39, (1536, 640), (3072, 1280), 120_000, 0x3, true),
    mode(64, (1920, 800), (3840, 1600), 120_000, 0x3, true),
    mode(65, (1920, 800), (1920, 800), 120_000, 0x3, true),
    mode(72, (1920, 1080), (3840, 2160), 120_000, 0x3, true),
    mode(74, (1920, 1080), (1920, 1080), 60_000, 0x3, true),
    mode(119, (3072, 1280), (6144, 2560), 120_000, 0x200_0003, true),
    mode(120, (3072, 1280), (6144, 2560), 120_000, 0x200_0007, true),
    mode(123, (3072, 1280), (6144, 2560), 60_000, 0x200_0003, true),
    mode(137, (3360, 1400), (6720, 2800), 120_000, 0x3, true),
    mode(140, (3360, 1400), (6720, 2800), 60_000, 0x3, true),
    mode(143, (3840, 1600), (7680, 3200), 120_000, 0x3, true),
    mode(174, (6144, 2560), (6144, 2560), 120_000, 0x200_0003, true),
    mode(230, (640, 360), (1280, 720), 60_000, 0x1, false),
];

const FIXTURE_DESK: [ModeInfo; 2] = [
    mode(109, (2560, 1440), (2560, 1440), 60_000, 0x3, true),
    mode(110, (2560, 1440), (2560, 1440), 60_000, 0x3, true),
];

pub fn ultrawide() -> ModeList {
    fixture_list(&FIXTURE_ULTRAWIDE, 120)
}

pub fn desk() -> ModeList {
    fixture_list(&FIXTURE_DESK, 109)
}

fn fixture_list(modes: &[ModeInfo], current_id: i32) -> ModeList {
    mode_list(modes, modes.iter().find(|mode| mode.id == current_id))
}

pub(super) const fn mode(
    id: i32,
    (width, height): (u32, u32),
    (pixel_width, pixel_height): (u32, u32),
    refresh_mhz: u32,
    flags: u32,
    desktop: bool,
) -> ModeInfo {
    ModeInfo {
        id,
        resolution: Resolution {
            width,
            height,
            pixel_width,
            pixel_height,
        },
        refresh_mhz,
        flags,
        desktop,
    }
}
