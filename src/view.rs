use rune::{
    Color, Cursor, Curve, Cx, Easing, El, Icon, Key, Phase, Pick, PopupItem, PopupMenu, ScrollSpec,
    SystemMaterial, TextStyle, Transition, col, el, icon, row, spacer, text,
};

use crate::audio::{Device, Direction};
use crate::bluetooth::Status;
use crate::displays;
use crate::picker::{AUDIO_HEADER, DEVICE_LIST, Picker, device_key};

const ROW_HEIGHT: f32 = 32.0;
const COMPACT_ROW_HEIGHT: f32 = 26.0;
const HEADING_HEIGHT: f32 = 21.0;
const SECTION_GAP: f32 = 6.0;
const CONTROLS_HEIGHT: f32 = 50.0;
const SLIDER_WIDTH: f32 = 207.0;
const SLIDER_HEIGHT: f32 = 26.0;
const KNOB: f32 = 14.0;
const SLIDER_TRAVEL: f32 = SLIDER_WIDTH - KNOB;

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

pub struct Palette {
    pub background: Color,
    pub field: Color,
    pub border: Color,
    pub text: Color,
    pub secondary: Color,
    pub accent: Color,
    pub selection: Color,
    pub warning: Color,
}

impl Palette {
    pub fn new<S: 'static>(cx: &Cx<S>) -> Self {
        let dark = cx.system_dark();
        let accent = cx.accent();
        let hex = |dark_hex, light_hex| {
            rune::color::hex(if dark { dark_hex } else { light_hex }).unwrap()
        };
        Self {
            background: hex("#272931", "#F5F7FD").alpha(0.97),
            field: Color::WHITE.alpha(if dark { 0.10 } else { 0.72 }),
            border: hex("#FFFFFF", "#223450").alpha(if dark { 0.19 } else { 0.18 }),
            text: hex("#F7F8FC", "#191B22"),
            secondary: hex("#C0C4D0", "#50586A"),
            accent,
            selection: accent.alpha(if dark { 0.24 } else { 0.14 }),
            warning: hex("#FFC493", "#8C3C14"),
        }
    }
}

pub fn label(value: impl Into<String>, size: f32, weight: f32, color: Color) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight))
        .color(color)
        .truncate()
}

pub fn waveform(color: Color) -> El {
    row().gap(2.0).center_y().children(
        [7.0, 13.0, 19.0, 13.0, 7.0].map(|height| el().size(2.0, height).radius(1.0).fill(color)),
    )
}

fn keycap(value: &str, palette: &Palette) -> El {
    el().px(6.0)
        .h(21.0)
        .center()
        .radius(5.0)
        .border(1.0, palette.border)
        .fill(palette.field)
        .child(label(value, 11.0, 600.0, palette.secondary))
}

fn hint(keys: &str, action: &str, palette: &Palette) -> El {
    row()
        .gap(5.0)
        .center_y()
        .child(keycap(keys, palette))
        .child(label(action, 11.0, 500.0, palette.secondary))
}

fn switch(
    key: impl Into<String>,
    title: impl Into<String>,
    on: bool,
    palette: &Palette,
    action: impl Fn(&mut Picker) + 'static,
) -> El {
    let title = title.into();
    let thumb =
        el().size(12.0, 12.0)
            .radius(6.0)
            .fill(if on { Color::WHITE } else { palette.secondary });
    let track = row()
        .size(32.0, 18.0)
        .px(3.0)
        .center_y()
        .radius(9.0)
        .fill(if on { palette.accent } else { palette.field })
        .border(1.0, if on { palette.accent } else { palette.border });
    row()
        .key(key)
        .role("switch")
        .label(&title)
        .checked(on)
        .focusable(true)
        .on_press(action)
        .h(30.0)
        .px(3.0)
        .gap(6.0)
        .center_y()
        .radius(7.0)
        .child(label(title, 12.0, 500.0, palette.text).grow(1.0).shrink())
        .child(if on {
            track.child(spacer()).child(thumb)
        } else {
            track.child(thumb)
        })
}

fn settings(picker: &Picker, palette: &Palette) -> El {
    let chevron = if picker.settings_open { "⌄" } else { "›" };
    let mut settings = col().key("settings-section").w_full().gap(4.0).child(
        row()
            .key("settings")
            .role("button")
            .label("Settings")
            .expanded(picker.settings_open)
            .focusable(true)
            .w_full()
            .on_press_tx(Picker::toggle_settings)
            .h(29.0)
            .center_y()
            .px(3.0)
            .gap(8.0)
            .child(
                el().w(9.0)
                    .center()
                    .child(label(chevron, 14.0, 600.0, palette.accent)),
            )
            .child(label("Settings", 12.0, 600.0, palette.text))
            .child(spacer())
            .child(keycap("⌘,", palette)),
    );
    if picker.settings_open {
        settings = settings.child(
            col()
                .key("settings-options")
                .w_full()
                .px(5.0)
                .transition(Transition::offset(0.0, -6.0).combined(Transition::opacity()))
                .child(text_size_settings(picker, palette))
                .child(switch(
                    "automatic",
                    "Auto-switch by priority",
                    picker.priorities.automatic,
                    palette,
                    Picker::toggle_automatic,
                ))
                .child(switch(
                    "compact-rows",
                    "Compact rows",
                    picker.priorities.compact_rows,
                    palette,
                    Picker::toggle_compact_rows,
                ))
                .child(switch(
                    "mic-popups",
                    "Microphone activity",
                    picker.priorities.notify_input,
                    palette,
                    Picker::toggle_input_alert,
                ))
                .child(switch(
                    "speaker-popups",
                    "Audio output activity",
                    picker.priorities.notify_output,
                    palette,
                    Picker::toggle_output_alert,
                ))
                .child(switch(
                    "bluetooth-disconnection",
                    "Bluetooth disconnection",
                    picker.priorities.bluetooth_disconnection,
                    palette,
                    Picker::toggle_bluetooth_disconnection,
                ))
                .child(switch(
                    "dim-closed-lid-mic",
                    "Dim built-in mic when lid is closed",
                    picker.priorities.dim_closed_lid_mic,
                    palette,
                    Picker::toggle_dim_closed_lid_mic,
                )),
        );
    }
    if picker.settings_open && !picker.devices().is_empty() {
        settings = settings.child(visibility_settings(picker, palette));
    }
    if picker.settings_open {
        settings = settings.child(el().px(3.0).child(label(
            crate::version_label(),
            11.0,
            500.0,
            palette.secondary,
        )));
    }
    settings
}

fn text_size_settings(picker: &Picker, palette: &Palette) -> El {
    row()
        .w_full()
        .h(30.0)
        .px(3.0)
        .center_y()
        .gap(4.0)
        .child(label("Device text size", 12.0, 500.0, palette.text))
        .child(spacer())
        .children([(false, "11"), (true, "14")].map(|(large, size)| {
            let selected = picker.priorities.larger_text == large;
            el().key(format!("device-text-{size}"))
                .role("radio")
                .label(format!("{size} point device text"))
                .checked(selected)
                .focusable(true)
                .on_press(move |picker: &mut Picker| picker.set_larger_text(large))
                .size(30.0, 22.0)
                .center()
                .radius(5.0)
                .fill(if selected {
                    palette.selection
                } else {
                    palette.field
                })
                .border(
                    1.0,
                    if selected {
                        palette.accent
                    } else {
                        palette.border
                    },
                )
                .child(label(size, 11.0, 600.0, palette.text))
        }))
}

fn airpods_controls(picker: &Picker, device: &Device, palette: &Palette) -> El {
    let status = if !device.active {
        "Use these AirPods as the output to apply Stereo HFP"
    } else if !picker.priorities.stereo_hfp {
        "Off"
    } else {
        picker
            .airpods_status
            .as_ref()
            .filter(|(id, _)| *id == device.id)
            .map_or("Checking AirPods…", |(_, status)| status.as_str())
    };
    col()
        .key("airpods-controls")
        .w_full()
        .px(5.0)
        .py(5.0)
        .gap(3.0)
        .radius(9.0)
        .fill(palette.field)
        .border(1.0, palette.border)
        .child(
            el().px(3.0)
                .child(label(device.name.clone(), 11.0, 600.0, palette.secondary)),
        )
        .child(switch(
            "airpods-stereo",
            "Stereo HFP",
            picker.priorities.stereo_hfp,
            palette,
            Picker::toggle_stereo_hfp,
        ))
        .child(
            el().px(3.0)
                .child(label(status, 11.0, 500.0, palette.secondary)),
        )
}

fn visibility_settings(picker: &Picker, palette: &Palette) -> El {
    let chevron = if picker.visibility_open { "⌄" } else { "›" };
    let mut section = col().w_full().gap(4.0).child(
        row()
            .key("visible-devices")
            .role("button")
            .label("Visible devices")
            .expanded(picker.visibility_open)
            .focusable(true)
            .on_press_tx(Picker::toggle_visibility_options)
            .w_full()
            .h(29.0)
            .px(3.0)
            .gap(8.0)
            .center_y()
            .child(
                el().w(9.0)
                    .center()
                    .child(label(chevron, 14.0, 600.0, palette.accent)),
            )
            .child(label("Visible devices", 12.0, 600.0, palette.text)),
    );
    if picker.visibility_open {
        let devices = picker.devices();
        let switches = devices.iter().map(|device| {
            let key = device_key(device);
            switch(
                format!("visible-{key}"),
                format!("{} ({})", device.name, device.direction.label()),
                !picker.priorities.is_hidden(device),
                palette,
                move |picker: &mut Picker| picker.toggle_device_visibility(&key),
            )
        });
        section = section.child(
            col()
                .key("visibility-options")
                .w_full()
                .px(5.0)
                .children(switches),
        );
    }
    section
}

fn device_row_height(picker: &Picker) -> f32 {
    if picker.priorities.compact_rows {
        COMPACT_ROW_HEIGHT
    } else {
        ROW_HEIGHT
    }
}

struct DeviceRow(String);

fn device_row(
    device: &Device,
    index: usize,
    rank: usize,
    picker: &Picker,
    palette: &Palette,
) -> El {
    let key = device_key(device);
    let available = device.available;
    let bluetooth = picker.bluetooth_status(device);
    let pending = matches!(bluetooth, Status::Pending);
    let selected = index == picker.selected;
    let drop_target = picker.drop_target.as_deref() == Some(&key);
    let (spacing, rank_size) = if picker.priorities.compact_rows {
        (6.0, 16.0)
    } else {
        (8.0, 19.0)
    };
    let status = if matches!(bluetooth, Status::Failed(_)) {
        if available {
            ", disconnection failed"
        } else {
            ", connection failed"
        }
    } else if pending {
        if available {
            ", disconnecting"
        } else {
            ", connecting"
        }
    } else if !available {
        ", disconnected"
    } else if picker.lid_blocks(device) {
        if device.active {
            ", lid closed, current"
        } else {
            ", lid closed"
        }
    } else if device.active {
        ", current"
    } else if !device.can_be_default {
        ", cannot be the default device"
    } else {
        ""
    };
    let mut line = row()
        .key(&key)
        .data(DeviceRow(key.clone()))
        .role("button")
        .label(format!(
            "{} {}{status}",
            device.name,
            device.direction.label()
        ))
        .focusable(true)
        .on_press({
            let key = key.clone();
            move |picker: &mut Picker| {
                if available {
                    picker.select_device(&key);
                }
            }
        })
        .on_focus_change({
            let key = key.clone();
            move |picker: &mut Picker, focused, tx| {
                if focused && (available || tx.by_keys()) {
                    picker.select_device(&key);
                }
            }
        })
        .cursor(Cursor::Grab)
        .on_drag({
            let source = key.clone();
            move |picker: &mut Picker, drag, tx| {
                if drag.phase == Phase::Down {
                    return;
                }
                if drag.cancelled() {
                    picker.drop_target = None;
                    return;
                }
                let source = source.clone();
                let [x, y] = drag.window_point();
                let finished = drag.phase == Phase::Up;
                tx.element_at_in_with(
                    DEVICE_LIST,
                    x,
                    y,
                    Pick::new().interactive(true),
                    move |picker: &mut Picker, picked, tx| {
                        let target = picked.as_ref().and_then(|hit| hit.data::<DeviceRow>());
                        picker.drag_priority(
                            &source,
                            target.map(|row| row.0.as_str()),
                            finished,
                            tx,
                        );
                    },
                );
            }
        })
        .w_full()
        .transition(Transition::opacity())
        .transition_motion(
            Curve::tween(0.18, Easing::EASE_OUT),
            Curve::tween(0.14, Easing::EASE_IN),
        )
        .h(device_row_height(picker))
        .px(spacing)
        .gap(spacing)
        .center_y()
        .radius(8.0)
        .fill(if selected {
            palette.selection
        } else {
            Color::TRANSPARENT
        })
        .border(
            1.0,
            if drop_target {
                palette.accent
            } else if selected {
                palette.accent.alpha(0.36)
            } else {
                Color::TRANSPARENT
            },
        )
        .child(
            el().size(rank_size, rank_size)
                .radius(7.0)
                .center()
                .fill(palette.field)
                .child(label(rank.to_string(), 11.0, 600.0, palette.secondary)),
        )
        .child(
            label(
                device.name.clone(),
                if picker.priorities.larger_text {
                    14.0
                } else {
                    11.0
                },
                600.0,
                if device.available {
                    palette.text
                } else {
                    palette.secondary.alpha(0.65)
                },
            )
            .grow(1.0)
            .shrink(),
        );
    if !device.available {
        let target = key.clone();
        let (button_text, help, colour) = match bluetooth {
            Status::Pending => (
                "Connecting…",
                "Waiting for macOS to expose the audio route",
                palette.secondary,
            ),
            Status::Failed(error) => ("Connect", error, palette.warning),
            Status::Idle => (
                "Connect",
                "Double-click or press Return to reconnect",
                palette.secondary,
            ),
        };
        let action_name = format!("{button_text} {}", device.name);
        if matches!(bluetooth, Status::Failed(_)) {
            line = line.child(label("Failed", 11.0, 600.0, palette.warning));
        }
        return line
            .help(help)
            .on_double_press(move |picker: &mut Picker| {
                picker.set_bluetooth_connection(&target, true)
            })
            .child(
                el().key(format!("connect-{key}"))
                    .role("button")
                    .label(action_name)
                    .focusable(true)
                    .disabled(pending)
                    .on_press(move |picker: &mut Picker| {
                        picker.set_bluetooth_connection(&key, true)
                    })
                    .h(23.0)
                    .px(7.0)
                    .center()
                    .radius(6.0)
                    .fill(palette.field)
                    .child(label(button_text, 11.0, 600.0, colour)),
            );
    }
    if pending {
        return line.child(label("Disconnecting…", 11.0, 500.0, palette.secondary));
    }
    if picker.lid_blocks(device) {
        line = line.opacity(0.5).help("MacBook lid is closed");
    } else if !device.can_be_default && !device.active {
        line = line.help("macOS does not allow this route to be the default");
    }
    if device.bluetooth
        && picker.priorities.bluetooth_disconnection
        && crate::audio::address_from_audio_uid(&device.uid).is_some()
    {
        line = line.on_secondary_press(move |_: &mut Picker, press, tx| {
            let target = key.clone();
            let menu = PopupMenu::new().item(PopupItem::new("disconnect", "Disconnect"));
            tx.popup_menu(menu, press, move |picker: &mut Picker, picked, _| {
                if picked == Some("disconnect") {
                    picker.set_bluetooth_connection(&target, false);
                }
            });
        });
    }
    if let Status::Failed(error) = bluetooth {
        line = line
            .help(error)
            .child(label("Disconnect failed", 11.0, 600.0, palette.warning));
    }
    if device.active {
        line = line.child(label("Current", 11.0, 650.0, palette.accent));
    }
    if selected && picker.can_select(device) && !picker.priorities.automatic {
        line = line.child(keycap("↵", palette));
    }
    line
}

fn controls(picker: &Picker, direction: Direction, palette: &Palette) -> El {
    let title = direction.label();
    let control_label = match direction {
        Direction::Input => "Input gain",
        Direction::Output => "Output volume",
    };
    let name = picker
        .controlled_device(direction)
        .map_or("No active device", |device| device.name.as_str());
    let available = picker.controls(direction);
    let mut row = row().w_full().h(28.0).gap(7.0).center_y();
    if let Some(level) = available.volume {
        row = row
            .child(volume_slider(
                direction,
                level,
                available.muted == Some(true),
                palette,
            ))
            .child(el().w(37.0).center().child(label(
                format!("{:.0}%", level * 100.0),
                12.0,
                650.0,
                palette.text,
            )));
    } else {
        row = row.child(label("No volume control", 11.0, 500.0, palette.secondary));
    }
    row = row.child(spacer());
    if let Some(muted) = available.muted {
        row = row.child(mute_button(direction, muted, palette));
    }
    col()
        .key(format!("controls-{title}"))
        .w_full()
        .h(CONTROLS_HEIGHT)
        .pt(5.0)
        .gap(2.0)
        .child(
            rune::row()
                .w_full()
                .gap(9.0)
                .center_y()
                .child(label(control_label, 12.0, 650.0, palette.text))
                .child(
                    label(name, 11.0, 500.0, palette.secondary)
                        .grow(1.0)
                        .shrink(),
                ),
        )
        .child(row)
}

fn volume_slider(direction: Direction, level: f32, muted: bool, palette: &Palette) -> El {
    slider_track(level, muted, palette)
        .key(format!("volume-slider-{}", direction.label()))
        .label(match direction {
            Direction::Input => "Input gain",
            Direction::Output => "Output volume",
        })
        .on_set_value(move |picker: &mut Picker, value, _| {
            picker.set_volume(direction, value as f32)
        })
        .on_step(move |picker: &mut Picker, steps, _| {
            picker.adjust_volume(direction, steps as f32 * 0.05)
        })
        .on_key(move |picker: &mut Picker, event, _| {
            if event.mods.cmd || event.mods.ctrl || event.mods.alt {
                return false;
            }
            match event.key {
                Key::Left | Key::Down => picker.adjust_volume(direction, -0.05),
                Key::Right | Key::Up => picker.adjust_volume(direction, 0.05),
                Key::Home => picker.set_volume(direction, 0.0),
                Key::End => picker.set_volume(direction, 1.0),
                _ => return false,
            }
            true
        })
        .on_drag(move |picker: &mut Picker, drag, tx| {
            if drag.phase == Phase::Down {
                drag.data = picker.controls(direction).volume.unwrap_or(level);
            }
            let value = if drag.cancelled() {
                drag.data
            } else {
                (drag.x - KNOB / 2.0) / SLIDER_TRAVEL
            };
            if drag.phase == Phase::Up {
                picker.finish_drag_volume(direction, value);
            } else {
                picker.drag_volume(direction, value);
            }
            tx.instant();
        })
}

fn slider_track(level: f32, muted: bool, palette: &Palette) -> El {
    const TRACK: f32 = 4.0;
    let position = level * SLIDER_TRAVEL;
    let track_y = (SLIDER_HEIGHT - TRACK) / 2.0;
    el().role("slider")
        .focusable(true)
        .range_value(f64::from(level), 0.0, 1.0)
        .range_step(0.05)
        .a11y_value(format!("{:.0}%", level * 100.0))
        .size(SLIDER_WIDTH, SLIDER_HEIGHT)
        .child(
            el().size(SLIDER_WIDTH, TRACK)
                .absolute(0.0, track_y)
                .radius(TRACK / 2.0)
                .fill(palette.field)
                .a11y_hidden(),
        )
        .child(
            el().size(position + KNOB / 2.0, TRACK)
                .absolute(0.0, track_y)
                .radius(TRACK / 2.0)
                .fill(if muted {
                    palette.secondary
                } else {
                    palette.accent
                })
                .a11y_hidden(),
        )
        .child(
            el().size(KNOB, KNOB)
                .absolute(position, (SLIDER_HEIGHT - KNOB) / 2.0)
                .radius(KNOB / 2.0)
                .fill(palette.text)
                .a11y_hidden(),
        )
}

fn mute_button(direction: Direction, muted: bool, palette: &Palette) -> El {
    let glyph = match (direction, muted) {
        (Direction::Input, false) => &MICROPHONE,
        (Direction::Input, true) => &MICROPHONE_MUTED,
        (Direction::Output, false) => &SPEAKER,
        (Direction::Output, true) => &SPEAKER_MUTED,
    };
    let action = if muted { "Unmute" } else { "Mute" };
    let title = direction.label();
    let description = format!("{action} {title}");
    el().key(format!("mute-{title}"))
        .role("button")
        .label(&description)
        .help(description)
        .focusable(true)
        .on_press(move |picker: &mut Picker| picker.toggle_mute(direction))
        .size(28.0, 26.0)
        .center()
        .radius(7.0)
        .fill(palette.field)
        .border(1.0, palette.border)
        .child(icon(glyph, 16.0).color(palette.text).a11y_hidden())
}

fn device_section(
    picker: &Picker,
    devices: &[&Device],
    direction: Direction,
    palette: &Palette,
) -> El {
    let title = match direction {
        Direction::Output => "OUTPUT",
        Direction::Input => "INPUT",
    };
    let mut list = col().key(format!("list-{title}")).w_full();
    let mut count = 0;
    for (rank, (index, device)) in devices
        .iter()
        .enumerate()
        .filter(|(_, device)| device.direction == direction)
        .enumerate()
    {
        count += 1;
        list = list.child(device_row(device, index, rank + 1, picker, palette));
    }
    if count == 0 {
        list = list.child(
            el().h(device_row_height(picker))
                .px(11.0)
                .center_y()
                .child(label("No devices", 13.0, 500.0, palette.secondary)),
        );
    }
    let section = col()
        .w_full()
        .child(row().h(HEADING_HEIGHT).px(9.0).center_y().child(label(
            title,
            10.0,
            700.0,
            palette.secondary,
        )))
        .child(list);
    if devices.is_empty() {
        section
    } else {
        section.child(controls(picker, direction, palette))
    }
}

fn disclosure(
    key: &str,
    title: &str,
    expanded: bool,
    palette: &Palette,
    toggle: fn(&mut Picker, &mut rune::Tx),
) -> El {
    row()
        .key(key)
        .role("button")
        .label(title)
        .expanded(expanded)
        .focusable(true)
        .on_press_tx(toggle)
        .w_full()
        .h(29.0)
        .px(3.0)
        .gap(8.0)
        .center_y()
        .child(el().w(9.0).center().child(label(
            if expanded { "⌄" } else { "›" },
            14.0,
            600.0,
            palette.accent,
        )))
        .child(label(title, 12.0, 600.0, palette.text))
}

fn display_controls(picker: &Picker, palette: &Palette) -> El {
    let mut section = col().w_full().gap(5.0).child(disclosure(
        displays::HEADER,
        "Displays",
        picker.displays.expanded,
        palette,
        Picker::toggle_displays,
    ));
    if !picker.displays.expanded {
        return section;
    }
    if picker.displays.levels.is_empty() {
        let status = if picker.displays.ready {
            "No adjustable displays"
        } else {
            "Finding displays…"
        };
        return section.child(label(status, 11.0, 500.0, palette.secondary));
    }

    for entry in &picker.displays.levels {
        let uuid = &entry.display.uuid;
        let level = entry.level;
        let slider = slider_track(level, false, palette)
            .key(format!("brightness-{uuid}"))
            .label(format!("{} brightness", entry.display.name))
            .help("Use arrow keys to adjust brightness")
            .on_focus_change({
                let uuid = uuid.clone();
                move |picker: &mut Picker, focused, _| {
                    if focused {
                        picker.displays.select(&uuid);
                    }
                }
            })
            .on_set_value({
                let uuid = uuid.clone();
                move |picker: &mut Picker, value, _| picker.displays.set(&uuid, value as f32)
            })
            .on_step({
                let uuid = uuid.clone();
                move |picker: &mut Picker, steps, _| {
                    if let Some(level) = picker.displays.level(&uuid) {
                        picker.displays.set(&uuid, level + steps as f32 * 0.05);
                    }
                }
            })
            .on_key({
                let uuid = uuid.clone();
                move |picker: &mut Picker, event, _| {
                    if event.mods.cmd || event.mods.ctrl || event.mods.alt {
                        return false;
                    }
                    let current = picker.displays.level(&uuid).unwrap_or(level);
                    let next = match event.key {
                        Key::Left | Key::Down => current - 0.05,
                        Key::Right | Key::Up => current + 0.05,
                        _ => return false,
                    };
                    picker.displays.set(&uuid, next);
                    true
                }
            })
            .on_drag({
                let uuid = uuid.clone();
                move |picker: &mut Picker, drag, tx| {
                    if drag.phase == Phase::Down {
                        drag.data = picker.displays.level(&uuid).unwrap_or(level);
                    }
                    let next = (drag.x - KNOB / 2.0) / SLIDER_TRAVEL;
                    if drag.phase == Phase::Up {
                        picker
                            .displays
                            .finish_drag(&uuid, next, drag.data, drag.cancelled());
                    } else {
                        picker.displays.preview(&uuid, next);
                    }
                    tx.instant();
                }
            });
        section = section.child(
            col()
                .key(format!("display-{uuid}"))
                .w_full()
                .gap(1.0)
                .child(label(entry.display.name.clone(), 12.0, 600.0, palette.text))
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(7.0)
                        .child(slider)
                        .child(label(
                            format!("{:.0}%", level * 100.0),
                            12.0,
                            600.0,
                            palette.text,
                        )),
                ),
        );
    }
    if let Some(issue) = &picker.displays.issue {
        section = section.child(label(issue.clone(), 11.0, 600.0, palette.warning));
    }
    section.child(hint("⌘[ / ⌘]", "Brightness", palette))
}

fn audio_section(picker: &Picker, palette: &Palette) -> El {
    let mut section = col().w_full().gap(6.0).child(disclosure(
        AUDIO_HEADER,
        "Audio",
        picker.audio_open,
        palette,
        Picker::toggle_audio,
    ));
    if !picker.audio_open {
        return section;
    }
    let devices = picker.visible_devices();
    section = section.child(
        col()
            .key(DEVICE_LIST)
            .label("Audio devices")
            .focusable(true)
            .autofocus()
            .no_focus_ring()
            .on_key(Picker::key)
            .w_full()
            .gap(SECTION_GAP)
            .child(device_section(picker, &devices, Direction::Input, palette))
            .child(el().w_full().h(1.0).fill(palette.border))
            .child(device_section(picker, &devices, Direction::Output, palette)),
    );
    if let Some(message) = &picker.problem {
        section = section.child(label(message.clone(), 11.0, 600.0, palette.warning));
    }
    if let Some(device) = picker.selected_airpods() {
        section = section.child(airpods_controls(picker, device, palette));
    }
    section
}

pub fn view(picker: &Picker, cx: &mut Cx<Picker>) -> El {
    let content = panel(picker, cx);
    if let Some(height) = picker.max_height {
        col()
            .key("picker-scroll")
            .w_full()
            .max_h(height)
            .scroll(ScrollSpec::default())
            .child(content)
    } else {
        content
    }
}

fn panel(picker: &Picker, cx: &mut Cx<Picker>) -> El {
    let palette = Palette::new(cx);
    let panel = col()
        .key("audio-panel")
        .w_full()
        .padding(10.0)
        .gap(7.0)
        .radius(23.0)
        .fill(palette.background)
        .system_material(SystemMaterial::Glass)
        .border(1.0, palette.border)
        .child(
            row()
                .h(32.0)
                .px(2.0)
                .gap(10.0)
                .center_y()
                .child(waveform(palette.accent))
                .child(label(crate::TITLE, 18.0, 650.0, palette.text)),
        )
        .child(audio_section(picker, &palette))
        .child(el().w_full().h(1.0).fill(palette.border))
        .child(display_controls(picker, &palette));
    let panel = panel
        .child(el().w_full().h(1.0).fill(palette.border))
        .child(settings(picker, &palette));
    if !picker.audio_open {
        return panel;
    }
    let mut navigation = row()
        .gap(10.0)
        .center_y()
        .child(hint("↑↓ ←→", "Select", &palette));
    if let Some(device) = picker.visible_devices().get(picker.selected) {
        if !device.available {
            navigation = navigation.child(hint("↵", "Reconnect", &palette));
        } else if picker.can_select(device) && !picker.priorities.automatic {
            navigation = navigation.child(hint("↵", "Switch", &palette));
        }
    }
    panel.child(
        col()
            .gap(5.0)
            .child(navigation.child(hint("⌘J/K", "Reorder", &palette)))
            .child(
                row()
                    .gap(10.0)
                    .center_y()
                    .child(hint("⌘M", "Mute", &palette))
                    .child(hint("⌘−/=", "Volume", &palette))
                    .child(spacer())
                    .child(keycap("Esc", &palette)),
            ),
    )
}
