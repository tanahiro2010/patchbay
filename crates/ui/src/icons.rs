use device_switcher_core::device_kind::DeviceKind;
use device_switcher_types::Direction;
use rune::Icon;

const MICROPHONE: Icon = Icon {
    name: "microphone",
    view: 16.0,
    body: r#"<rect x="5.5" y="1.5" width="5" height="8" rx="2.5" stroke="currentColor"/><path d="M3.5 7v.5a4.5 4.5 0 0 0 9 0V7M8 12v2.5M5.5 14.5h5" stroke="currentColor" stroke-linecap="round"/>"#,
};
const MICROPHONE_MUTED: Icon = Icon {
    name: "microphone-muted",
    view: 16.0,
    body: r#"<path d="M6.5 2a2.5 2.5 0 0 1 4 2v3m-5-1.5V7a2.5 2.5 0 0 0 4 2M3.5 7v.5a4.5 4.5 0 0 0 7.6 3.3M12.5 7v.5c0 .4 0 .7-.1 1M8 12v2.5M5.5 14.5h5M2 2l12 12" stroke="currentColor" stroke-linecap="round"/>"#,
};
const SPEAKER: Icon = Icon {
    name: "speaker",
    view: 16.0,
    body: r#"<path d="M2 6h2.5L8 3v10l-3.5-3H2zM10.5 5.5a3.5 3.5 0 0 1 0 5m2-7a6.4 6.4 0 0 1 0 9" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
const SPEAKER_MUTED: Icon = Icon {
    name: "speaker-muted",
    view: 16.0,
    body: r#"<path d="M2 6h2.5L8 3v10l-3.5-3H2zM10.5 6l4 4m0-4-4 4" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub(crate) const LAPTOP: Icon = Icon {
    name: "laptop",
    view: 16.0,
    body: r#"<path d="M3 11V4a1 1 0 0 1 1-1h8a1 1 0 0 1 1 1v7H3Zm0 0-2 2h14l-2-2" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/>"#,
};
const EARBUDS: Icon = Icon {
    name: "earbuds",
    view: 16.0,
    body: r#"<path d="M5 8.2 4 13m7-4.8 1 4.8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/><path d="M6.6 5 5.2 3.6a2.3 2.3 0 0 0-3.3 3.2l1.4 1.4c.6.6 1.5.6 2.1 0l1.2-1.3c.5-.5.5-1.4 0-1.9Zm2.8 0 1.4-1.4a2.3 2.3 0 0 1 3.3 3.2l-1.4 1.4c-.6.6-1.5.6-2.1 0L9.4 6.9c-.5-.5-.5-1.4 0-1.9Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/>"#,
};
pub(crate) const TRAY_MARK: Icon = Icon {
    name: "tray-mark",
    view: 32.0,
    body: r#"<g fill="currentColor"><rect x="3" y="12" width="3" height="8"/><rect x="8" y="8" width="3" height="16"/><rect x="13" y="4" width="3" height="24"/><rect x="18" y="8" width="3" height="16"/><rect x="23" y="12" width="3" height="8"/></g>"#,
};
const HEADPHONES: Icon = Icon {
    name: "headphones",
    view: 16.0,
    body: r#"<path d="M2 10V8a6 6 0 0 1 12 0v2" stroke="currentColor" stroke-width="1.5"/><rect x="1" y="8" width="4.5" height="6" rx="1.7" fill="currentColor"/><rect x="10.5" y="8" width="4.5" height="6" rx="1.7" fill="currentColor"/>"#,
};
pub(crate) const DISPLAY: Icon = Icon {
    name: "display",
    view: 16.0,
    body: r#"<rect x="1.5" y="2.5" width="13" height="9" rx="1" stroke="currentColor" stroke-width="1.4"/><path d="M8 12v2M5 14h6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
};
const WAVEFORM: Icon = Icon {
    name: "waveform",
    view: 16.0,
    body: r#"<path d="M2 7v2m3-4v6m3-9v12m3-9v6m3-4v2" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>"#,
};
const PHONE: Icon = Icon {
    name: "phone",
    view: 16.0,
    body: r#"<rect x="4" y="1.5" width="8" height="13" rx="1.6" stroke="currentColor" stroke-width="1.5"/><path d="M7 3.5h2" stroke="currentColor" stroke-linecap="round"/>"#,
};
const CAMERA: Icon = Icon {
    name: "camera",
    view: 16.0,
    body: r#"<rect x="1.5" y="4.5" width="13" height="8" rx="2" stroke="currentColor" stroke-width="1.4"/><circle cx="8" cy="8.5" r="2" stroke="currentColor" stroke-width="1.4"/>"#,
};
pub(crate) fn audio_glyph(direction: Direction, muted: bool) -> &'static Icon {
    match (direction, muted) {
        (Direction::Input, false) => &MICROPHONE,
        (Direction::Input, true) => &MICROPHONE_MUTED,
        (Direction::Output, false) => &SPEAKER,
        (Direction::Output, true) => &SPEAKER_MUTED,
    }
}

pub(crate) fn kind_glyph(kind: DeviceKind, direction: Direction) -> &'static Icon {
    match kind {
        DeviceKind::BuiltIn => &LAPTOP,
        DeviceKind::Earbuds => &EARBUDS,
        DeviceKind::Headphones => &HEADPHONES,
        DeviceKind::Virtual => &WAVEFORM,
        DeviceKind::Display => &DISPLAY,
        DeviceKind::Phone => &PHONE,
        DeviceKind::Camera => &CAMERA,
        DeviceKind::Other => audio_glyph(direction, false),
    }
}
