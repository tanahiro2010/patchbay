use patchbay_types::modes::{Resolution, refresh_label};
use rune::{
    Align, Color, Curve, Cx, Easing, El, HasPopup, HelpKey, Icon, Key, LoopSpec, Phase, Pick,
    PopupAnchor, PopupItem, PopupMenu, ScrollSpec, SystemMaterial, TextStyle, Transition, Tx, col,
    el, icon, row, spacer, text,
};

use crate::icons::{DISPLAY, LAPTOP, audio_glyph, kind_glyph};
use crate::{input, send};
use patchbay_core::bluetooth::Action;
use patchbay_core::device_kind::DeviceKind;
use patchbay_core::displays;
use patchbay_core::effects::{LoginItemStatus, VolumeGesture};
use patchbay_core::media_keys::KeyAccess;
use patchbay_core::messages::{DisplayMsg, Msg, Setting};
use patchbay_core::picker::{AUDIO_HEADER, DEVICE_LIST, Root, RowState, device_key};
use patchbay_core::priorities::{MenuBarIcon, PanelOpacity};
use patchbay_types::{Device, Direction, address_from_audio_uid};

const ROW_HEIGHT: f32 = 28.0;
const COMPACT_ROW_HEIGHT: f32 = 24.0;
const DEVICE_TEXT_SIZE: f32 = 11.0;
const HEADING_HEIGHT: f32 = 22.0;
const DISCLOSURE_HEIGHT: f32 = 28.0;
const SLIDER_HEIGHT: f32 = 28.0;
const VISIBILITY_CONTROL_WIDTH: f32 = 24.0;
const RANK_W: f32 = 14.0;
const DISC: f32 = 22.0;
const NAME_X: f32 = 58.0;
const READOUT_W: f32 = 44.0;
const KNOB: f32 = 16.0;

const CHEVRON: Icon = Icon {
    name: "chevron",
    view: 16.0,
    body: r#"<path d="m6 3 5 5-5 5" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
const CHEVRONS_UP_DOWN: Icon = Icon {
    name: "chevrons-up-down",
    view: 16.0,
    body: r#"<path d="m4 6 4-4 4 4m-8 4 4 4 4-4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
const SUN: Icon = Icon {
    name: "sun",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="3.2" fill="currentColor"/><path d="M8 1v2m0 10v2M1 8h2m10 0h2M3 3l1.4 1.4m7.2 7.2L13 13m0-10-1.4 1.4m-7.2 7.2L3 13" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#,
};
const SPINNER: Icon = Icon {
    name: "spinner",
    view: 16.0,
    body: r#"<path d="M8 2a6 6 0 1 1-6 6" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>"#,
};
const ELLIPSIS: Icon = Icon {
    name: "ellipsis",
    view: 16.0,
    body: r#"<circle cx="3" cy="8" r="1.3" fill="currentColor"/><circle cx="8" cy="8" r="1.3" fill="currentColor"/><circle cx="13" cy="8" r="1.3" fill="currentColor"/>"#,
};
const EXCLAMATION: Icon = Icon {
    name: "exclamation",
    view: 16.0,
    body: r#"<path d="M8 3v6" stroke="currentColor" stroke-width="2" stroke-linecap="round"/><circle cx="8" cy="12.5" r="1" fill="currentColor"/>"#,
};

const VOLUME_KEYS: &str = "⌘− ⌘=";
const BRIGHTNESS_KEYS: &str = "⌘[ ⌘]";
const REORDER_KEYS: &str = "⌘J ⌘K";
const STEREO_HELP: &str = "Use 48 kHz stereo output while the AirPods microphone is in use";

pub struct Palette {
    pub label: Color,
    pub secondary: Color,
    tertiary: Color,
    separator: Color,
    well: Color,
    ring: Color,
    hover: Color,
    selected: Color,
    press: Color,
    in_use: Color,
    on_in_use: Color,
    control_on: Color,
    warning: Color,
    frost: Color,
    edge: Color,
    dark: bool,
    increased_contrast: bool,
    reduced_transparency: bool,
    reduced_motion: bool,
}

impl Palette {
    pub fn new<S: 'static>(cx: &Cx<S>, accent: Option<usize>, opacity: PanelOpacity) -> Self {
        let dark = cx.system_dark();
        let increased_contrast = cx.system_increased_contrast();
        let accent = accent.map_or_else(|| cx.accent(), |index| rune::tok::accent(index, dark));
        let hex = |dark_hex, light_hex| {
            rune::color::hex(if dark { dark_hex } else { light_hex }).unwrap()
        };
        let label = hex("#F5F5F7", "#1D1D1F");
        let secondary = hex("#C4C4CA", "#4B4B52");
        let ink = if dark { Color::WHITE } else { Color::BLACK };
        let [_, a, b, _] = accent.to_oklab();
        let in_use = if a.hypot(b) >= 0.04 { accent } else { label };
        let on_in_use = if 1.05 / (in_use.luminance() + 0.05) >= 3.0 {
            Color::WHITE
        } else {
            rune::color::hex("#1D1D1F").unwrap()
        };
        let frost = if cx.system_reduced_transparency() {
            hex("#1E1E22", "#F6F6F8")
        } else if rune::tooling::is_headless() {
            hex("#2A2A2E", "#ECECEF")
        } else {
            let alpha = opacity.percent(dark) as f32 / 100.0;
            hex("#1E1E22", "#F6F6F8")
                .alpha((alpha + if increased_contrast { 0.15 } else { 0.0 }).min(1.0))
        };
        Self {
            label,
            secondary: if increased_contrast { label } else { secondary },
            tertiary: if increased_contrast {
                secondary
            } else {
                hex("#9C9CA3", "#6E6E75")
            },
            separator: ink.alpha(match (increased_contrast, dark) {
                (true, true) => 0.25,
                (true, false) => 0.20,
                (false, true) => 0.10,
                (false, false) => 0.09,
            }),
            well: ink.alpha(if dark { 0.12 } else { 0.07 }),
            ring: if increased_contrast {
                label
            } else {
                ink.alpha(if dark { 0.24 } else { 0.20 })
            },
            hover: ink.alpha(if dark { 0.07 } else { 0.045 }),
            selected: ink.alpha(match (increased_contrast, dark) {
                (true, true) => 0.22,
                (true, false) => 0.14,
                (false, true) => 0.14,
                (false, false) => 0.08,
            }),
            press: ink.alpha(if dark { 0.20 } else { 0.12 }),
            in_use,
            on_in_use,
            control_on: accent,
            warning: hex("#FFA50A", "#B42D00"),
            frost,
            edge: ink.alpha(if dark { 0.10 } else { 0.08 }),
            dark,
            increased_contrast,
            reduced_transparency: cx.system_reduced_transparency(),
            reduced_motion: cx.system_reduced_motion(),
        }
    }

    fn thumb(&self, diameter: f32) -> El {
        let thumb = el()
            .size(diameter, diameter)
            .radius(diameter / 2.0)
            .fill(Color::WHITE)
            .shadow(
                0.5,
                2.0,
                Color::BLACK.alpha(if self.dark { 0.30 } else { 0.20 }),
            );
        if self.dark {
            thumb
        } else {
            thumb.border(0.5, Color::BLACK.alpha(0.10))
        }
    }
}

pub fn glass(card: El, radius: f32, palette: &Palette) -> El {
    card.radius(radius)
        .continuous_corners()
        .system_material(SystemMaterial::Glass)
        .child(
            el().key("frost")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .radius(radius)
                .continuous_corners()
                .clip_rounded(radius)
                .fill(palette.frost)
                .border(1.0, palette.edge)
                .a11y_hidden(),
        )
}

pub fn label(value: impl Into<String>, size: f32, weight: f32, colour: Color) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight))
        .color(colour)
        .truncate()
}

fn glyph(symbol: &'static Icon, size: f32, colour: Color) -> El {
    icon(symbol, size).color(colour).a11y_hidden()
}

fn help_keys(key: &str) -> [HelpKey; 2] {
    [HelpKey::cmd(), HelpKey::text(key)]
}

fn shortcut_hint(keys: &str, size: f32, palette: &Palette) -> El {
    let hint = label(keys, size, 500.0, palette.secondary).key("shortcut-hint");
    if palette.reduced_motion {
        hint
    } else {
        hint.transition(Transition::opacity()).transition_motion(
            Curve::tween(0.12, Easing::EASE_OUT),
            Curve::tween(0.0, Easing::LINEAR),
        )
    }
}

fn disclosure(
    key: &str,
    title: &str,
    expanded: bool,
    trailing: Option<El>,
    palette: &Palette,
    toggle: fn(&mut Root, &mut Tx),
) -> El {
    let chevron = glyph(&CHEVRON, 10.0, palette.secondary).rotate(if expanded {
        std::f32::consts::FRAC_PI_2
    } else {
        0.0
    });
    let chevron = if palette.reduced_motion {
        chevron
    } else {
        chevron.rotate_motion(rune::tok::motion::SETTLE)
    };
    row()
        .key(key)
        .role("button")
        .label(title)
        .expanded(expanded)
        .focusable(true)
        .on_press_tx(toggle)
        .w_full()
        .h(DISCLOSURE_HEIGHT)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(8.0)
        .hover_fill(palette.hover)
        .press_fill(palette.press)
        .child(label(title, 13.0, 600.0, palette.label))
        .child(spacer())
        .children(trailing)
        .child(el().size(12.0, 12.0).center().child(chevron))
}

type SettingsSwitch = (
    &'static str,
    &'static str,
    bool,
    Option<&'static str>,
    Option<&'static str>,
    Setting,
);

fn switch(
    key: impl Into<String>,
    title: impl Into<String>,
    title_size: f32,
    on: bool,
    trailing: Option<El>,
    palette: &Palette,
    action: Setting,
) -> El {
    let title = title.into();
    let track = row()
        .key("switch-track")
        .size(32.0, 18.0)
        .px(2.0)
        .center_y()
        .radius(9.0)
        .fill(if on { palette.control_on } else { palette.well });
    let track = if on { track.justify_end() } else { track };
    row()
        .key(key)
        .role("switch")
        .label(&title)
        .checked(on)
        .focusable(true)
        .on_press_tx(move |p: &mut Root, tx| {
            send(p, tx, Msg::Setting(action));
        })
        .w_full()
        .h(26.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(7.0)
        .hover_fill(palette.hover)
        .press_fill(palette.press)
        .child(
            label(title, title_size, 400.0, palette.label)
                .grow(1.0)
                .shrink(),
        )
        .children(trailing)
        .child(track.child(palette.thumb(14.0)))
}

fn settings(picker: &Root, palette: &Palette) -> El {
    let header = disclosure(
        "settings",
        "Settings",
        picker.settings_open,
        picker
            .show_shortcuts
            .then(|| shortcut_hint("⌘,", 11.0, palette)),
        palette,
        |picker: &mut Root, tx| {
            send(picker, tx, Msg::ToggleSettings);
        },
    )
    .help("Settings")
    .help_keys(help_keys(","))
    .shortcut_hint("⌘,");
    let section = col().key("settings-section").w_full().child(header);
    if !picker.settings_open {
        return section;
    }
    let login_item = picker.login_item_status();
    let setting = |(key, title, on, keys, help, action): SettingsSwitch| {
        let hint = keys
            .filter(|_| picker.show_shortcuts)
            .map(|keys| shortcut_hint(keys, 12.0, palette));
        let mut control = switch(key, title, 13.0, on, hint, palette, action);
        if let Some(help) = help {
            control = control.help(help);
        }
        if let Some(keys) = keys {
            control
                .help(title)
                .help_keys(help_keys(keys.trim_start_matches('⌘')))
                .shortcut_hint(keys)
        } else {
            control
        }
    };
    let divider = || {
        el().h(1.0)
            .mx(8.0)
            .my(4.0)
            .fill(palette.separator)
            .a11y_hidden()
    };
    let appearance = col()
        .key("settings-appearance")
        .w_full()
        .child(heading("Appearance", palette))
        .child(segmented(
            "settings-menu-bar-icon",
            "Menu bar icon",
            [
                (
                    MenuBarIcon::Output,
                    "output",
                    "Output device",
                    "Output device",
                ),
                (MenuBarIcon::Fixed, "fixed", "Default", "Default"),
            ],
            picker.priorities.menu_bar_icon,
            Setting::MenuBarIcon,
            palette,
        ))
        .child(panel_opacity_row(picker, palette))
        .child(setting((
            "compact-rows",
            "Compact rows",
            picker.priorities.compact_rows,
            None,
            None,
            Setting::CompactRows,
        )));
    let behaviour = col()
        .key("settings-behaviour")
        .w_full()
        .child(heading("Behaviour", palette))
        .child(open_at_login(
            login_item,
            picker.login_item_error.as_deref(),
            palette,
        ))
        .child(setting((
            "automatic",
            "Auto-switch by priority",
            picker.priorities.automatic,
            Some("⌘T"),
            None,
            Setting::Automatic,
        )))
        .child(setting((
            "skip-closed-lid-mic",
            "Skip built-in mic when lid is closed",
            picker.priorities.skip_closed_lid_mic,
            None,
            None,
            Setting::SkipClosedLidMic,
        )))
        .child(setting((
            "bluetooth-disconnection",
            "Bluetooth disconnection",
            picker.priorities.bluetooth_disconnection,
            None,
            None,
            Setting::BluetoothDisconnection,
        )))
        .child(setting((
            "hardware-keys",
            "Hardware keys control the display",
            picker.priorities.hardware_keys,
            None,
            Some(
                "Volume, mute and brightness keys adjust a DDC monitor that macOS can't control. Requires Accessibility access.",
            ),
            Setting::HardwareKeys,
        )))
        .children(hardware_keys_permission(picker, palette));
    let alerts = col()
        .key("settings-alerts")
        .w_full()
        .child(heading("Activity alerts", palette))
        .child(setting((
            "mic-popups",
            "Microphone activity",
            picker.priorities.notify_input,
            Some("⌘I"),
            None,
            Setting::InputAlert,
        )))
        .child(setting((
            "speaker-popups",
            "Audio output activity",
            picker.priorities.notify_output,
            Some("⌘O"),
            None,
            Setting::OutputAlert,
        )));
    let mut body = col()
        .key("settings-options")
        .w_full()
        .child(appearance)
        .child(divider())
        .child(behaviour)
        .child(divider())
        .child(alerts)
        .child(divider());
    if !picker.devices().is_empty() {
        body = body.child(visibility_settings(picker, palette));
    }
    section.child(body.child(shortcuts_reference(picker, palette)).child(
        row().h(24.0).px(8.0).center_y().justify_end().child(label(
            picker.version.clone(),
            11.0,
            400.0,
            palette.tertiary,
        )),
    ))
}

fn settings_button(key: &str, title: &str, accessible_name: &str, palette: &Palette) -> El {
    row()
        .key(key)
        .role("button")
        .label(accessible_name)
        .focusable(true)
        .h(22.0)
        .px(6.0)
        .center_y()
        .radius(5.0)
        .hover_fill(palette.hover)
        .press_fill(palette.press)
        .child(label(title, 11.0, 600.0, palette.label))
}

fn open_at_login(status: LoginItemStatus, error: Option<&str>, palette: &Palette) -> El {
    let enabled = status == LoginItemStatus::Enabled;
    let toggle = switch(
        "open-at-login",
        "Open at login",
        13.0,
        enabled,
        None,
        palette,
        Setting::OpenAtLogin(!enabled),
    );
    let mut row_group = col()
        .w_full()
        .child(toggle.disabled(status == LoginItemStatus::Unavailable));
    if status == LoginItemStatus::RequiresApproval {
        row_group = row_group.child(
            row()
                .w_full()
                .px(8.0)
                .h(26.0)
                .center_y()
                .child(label(
                    "Allow Patchbay in Login Items",
                    11.0,
                    600.0,
                    palette.warning,
                ))
                .child(spacer())
                .child(
                    settings_button(
                        "open-login-items",
                        "Open Login Items",
                        "Open Login Items settings",
                        palette,
                    )
                    .on_press_tx(|picker: &mut Root, tx| {
                        send(picker, tx, Msg::OpenLoginItemsSettings);
                    }),
                ),
        );
    }
    if let Some(message) =
        error.or((status == LoginItemStatus::Unavailable).then_some("Login item unavailable"))
    {
        row_group =
            row_group.child(
                el().px(8.0)
                    .child(label(message, 11.0, 600.0, palette.warning)),
            );
    }
    row_group
}

fn panel_opacity_row(picker: &Root, palette: &Palette) -> El {
    const TITLE: &str = "Panel opacity";
    let dark = palette.dark;
    let percent = picker.panel_opacity().percent(dark);
    let min = PanelOpacity::MIN.percent(dark);
    let max = PanelOpacity::MAX.percent(dark);
    let readout = format!("{percent}%");
    let fraction = (percent - min) as f32 / (max - min) as f32;
    let set = move |picker: &mut Root, tx: &mut Tx, percent| {
        send(
            picker,
            tx,
            Msg::Setting(Setting::PanelOpacity(PanelOpacity::from_percent(
                percent, dark,
            ))),
        );
    };
    let track = slider_track(Some(fraction), false, palette)
        .key("panel-opacity")
        .label(TITLE)
        .range_value(percent.into(), min.into(), max.into())
        .range_step(1.0)
        .a11y_value(readout.clone());
    let track = if palette.reduced_transparency {
        track
            .disabled(true)
            .opacity(0.5)
            .help("Reduce Transparency keeps the panel opaque")
    } else {
        track
            .on_set_value(move |picker: &mut Root, value, tx| set(picker, tx, value.round() as i32))
            .on_step(move |picker: &mut Root, steps, tx| {
                set(
                    picker,
                    tx,
                    picker.panel_opacity().percent(dark).saturating_add(steps),
                );
            })
            .on_step_limit(move |picker: &mut Root, upper, tx| {
                set(picker, tx, if upper { max } else { min });
            })
            .on_drag(move |picker: &mut Root, drag, tx| {
                let fraction = ((drag.x - KNOB / 2.0) / (drag.w - KNOB).max(1.0)).clamp(0.0, 1.0);
                let percent = min + (fraction * (max - min) as f32).round() as i32;
                if drag.cancelled() {
                    send(picker, tx, Msg::PreviewPanelOpacity(None));
                } else if drag.phase == Phase::Up {
                    set(picker, tx, percent);
                } else {
                    send(
                        picker,
                        tx,
                        Msg::PreviewPanelOpacity(Some(PanelOpacity::from_percent(percent, dark))),
                    );
                }
                tx.instant();
            })
    };
    row()
        .w_full()
        .h(SLIDER_HEIGHT)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .child(label(TITLE, 13.0, 400.0, palette.label))
        .child(track)
        .child(row().w(READOUT_W).justify_end().child(label(
            readout,
            11.0,
            500.0,
            palette.secondary,
        )))
}

fn hardware_keys_permission(picker: &Root, palette: &Palette) -> Option<El> {
    if !picker.priorities.hardware_keys {
        return None;
    }
    let (status, button) = match &picker.key_access {
        KeyAccess::Needed => (
            label("Needs Accessibility access", 11.0, 600.0, palette.warning)
                .help("If Patchbay is already listed in Accessibility, remove it and add it again. Rebuilt copies lose access."),
            Some(
                settings_button("hardware-keys-allow", "Allow in System Settings", "Allow Patchbay in Accessibility settings", palette)
                    .on_press_tx(|picker: &mut Root, tx| { send(picker, tx, Msg::AllowHardwareKeys); }),
            ),
        ),
        KeyAccess::Failed(error) => (label(error, 11.0, 600.0, palette.warning), None),
        KeyAccess::Off | KeyAccess::Active => return None,
    };
    Some(
        col()
            .key("hardware-keys-permission")
            .w_full()
            .pl(8.0)
            .child(
                row()
                    .h(26.0)
                    .pr(8.0)
                    .center_y()
                    .child(status.invalid(true))
                    .child(spacer())
                    .children(button),
            ),
    )
}

fn segmented<T: Copy + Eq + 'static>(
    key: &str,
    title: &str,
    options: [(T, &str, &str, &str); 2],
    current: T,
    set: fn(T) -> Setting,
    palette: &Palette,
) -> El {
    row()
        .w_full()
        .h(28.0)
        .px(8.0)
        .center_y()
        .child(label(title, 13.0, 400.0, palette.label))
        .child(spacer())
        .child(
            row()
                .key(key)
                .role("radiogroup")
                .label(title)
                .h(24.0)
                .padding(2.0)
                .radius(7.0)
                .fill(palette.well)
                .children(options.map(|(value, suffix, caption, accessible_label)| {
                    let selected = current == value;
                    let segment = el()
                        .key(format!("{key}-{suffix}"))
                        .role("radio")
                        .label(accessible_label)
                        .checked(selected)
                        .focusable(true)
                        .on_press_tx(move |p: &mut Root, tx| {
                            send(p, tx, Msg::Setting(set(value)));
                        })
                        .min_w(28.0)
                        .px(6.0)
                        .h(20.0)
                        .center()
                        .radius(5.0)
                        .child(label(
                            caption,
                            12.0,
                            500.0,
                            if selected {
                                palette.label
                            } else {
                                palette.secondary
                            },
                        ));
                    if selected {
                        segment
                            .fill(Color::WHITE.alpha(if palette.dark { 0.22 } else { 1.0 }))
                            .shadow(0.5, 1.5, Color::BLACK.alpha(0.2))
                    } else {
                        segment
                    }
                })),
        )
}

fn visibility_settings(picker: &Root, palette: &Palette) -> El {
    let section = col().key("visibility-settings").w_full().child(disclosure(
        "visible-devices",
        "Visible devices",
        picker.visibility_open,
        None,
        palette,
        |picker: &mut Root, tx| {
            send(picker, tx, Msg::ToggleVisibility);
        },
    ));
    if !picker.visibility_open {
        return section;
    }
    let mut groups: Vec<(&str, Vec<&Device>)> = Vec::new();
    for device in picker.devices() {
        if let Some((_, devices)) = groups.iter_mut().find(|(name, _)| *name == device.name) {
            devices.push(device);
        } else {
            groups.push((&device.name, vec![device]));
        }
    }

    section.child(col().key("visibility-options").w_full().pl(8.0).children(
        groups.into_iter().map(|(name, devices)| {
            row()
                .key(format!("visibility-device-{name}"))
                .w_full()
                .px(8.0)
                .gap(6.0)
                .center_y()
                .child({
                    let group = name.to_owned();
                    label(name, DEVICE_TEXT_SIZE, 400.0, palette.label)
                        .grow(1.0)
                        .shrink()
                        .key(format!("visibility-label-{name}"))
                        .role("button")
                        .label(format!("Show or hide all {name} routes"))
                        .on_press_tx(move |picker: &mut Root, tx| {
                            send(picker, tx, Msg::ToggleVisibilityGroup(group.clone()));
                        })
                })
                .children([Direction::Input, Direction::Output].map(|direction| {
                    col().w(VISIBILITY_CONTROL_WIDTH).children(
                        devices
                            .iter()
                            .filter(|device| device.direction == direction)
                            .map(|device| visibility_switch(device, picker, palette)),
                    )
                }))
        }),
    ))
}

fn visibility_switch(device: &Device, picker: &Root, palette: &Palette) -> El {
    let key = device_key(device);
    let direction = device.direction;
    let title = format!("{} {}", device.name, direction.label().to_ascii_lowercase());
    let visible = !picker.is_hidden(device);
    let colour = if visible {
        palette.control_on
    } else {
        palette.tertiary
    };

    el().key(format!("visible-{key}"))
        .role("switch")
        .label(&title)
        .help(format!("Show {title} in the list"))
        .checked(visible)
        .focusable(true)
        .on_press_tx(move |picker: &mut Root, tx| {
            send(picker, tx, Msg::ToggleVisibilityFor(key.clone()));
        })
        .size(VISIBILITY_CONTROL_WIDTH, 26.0)
        .center()
        .radius(6.0)
        .hover_fill(palette.hover)
        .press_fill(palette.press)
        .child(glyph(audio_glyph(direction, !visible), 13.0, colour))
}

fn shortcuts_reference(picker: &Root, palette: &Palette) -> El {
    let section = col().w_full().child(disclosure(
        "shortcuts",
        "Keyboard Shortcuts",
        picker.shortcuts_open,
        None,
        palette,
        |p, tx| {
            send(p, tx, Msg::Setting(Setting::Shortcuts));
        },
    ));
    if !picker.shortcuts_open {
        return section;
    }
    section.children(
        [
            ("Select", "↑ ↓"),
            ("Switch list", "← →"),
            ("Switch / Connect", "↩"),
            ("Reorder", REORDER_KEYS),
            ("Mute output", "⌘M"),
            ("Output volume", VOLUME_KEYS),
            ("Brightness", BRIGHTNESS_KEYS),
            ("Auto-switch", "⌘T"),
            ("Microphone activity", "⌘I"),
            ("Audio output activity", "⌘O"),
            ("Settings", "⌘,"),
            ("Close", "esc"),
        ]
        .map(|(action, keys)| {
            row()
                .h(22.0)
                .pl(16.0)
                .pr(8.0)
                .center_y()
                .child(label(action, 12.0, 400.0, palette.label))
                .child(spacer())
                .child(label(keys, 12.0, 400.0, palette.secondary))
        }),
    )
}

fn device_glyph(device: &Device) -> &'static Icon {
    kind_glyph(DeviceKind::of(device), device.direction)
}

fn disc(size: f32) -> El {
    el().size(size, size).center().radius(size / 2.0)
}

fn device_disc(device: &Device, state: &RowState, compact: bool, palette: &Palette) -> El {
    let (size, glyph_size) = if compact { (18.0, 10.0) } else { (DISC, 12.0) };
    let disc = disc(size).key("device-disc");
    let (disc, colour) = match state {
        _ if device.active => (disc.fill(palette.in_use), palette.on_in_use),
        RowState::Failed(..) => (
            disc.border(1.0, palette.warning.alpha(0.60)),
            palette.warning,
        ),
        RowState::Disconnected => (disc.border(1.0, palette.ring), palette.tertiary),
        RowState::Connecting => (disc.border(1.0, palette.ring), palette.secondary),
        RowState::LidClosed => (disc.fill(palette.well), palette.tertiary),
        _ => (disc.fill(palette.well), palette.secondary),
    };
    let image = if matches!(state, RowState::Connecting | RowState::Disconnecting) {
        if palette.reduced_motion {
            glyph(&ELLIPSIS, glyph_size, colour)
        } else {
            glyph(&SPINNER, glyph_size, colour).looping(LoopSpec::rotation(1.0))
        }
    } else {
        let symbol = if !device.active && matches!(state, RowState::Failed(..)) {
            &EXCLAMATION
        } else {
            device_glyph(device)
        };
        glyph(symbol, glyph_size, colour)
    };
    disc.child(image)
}

struct DeviceRow(String);

fn device_row(
    device: &Device,
    position: (usize, usize),
    selected: bool,
    picker: &Root,
    palette: &Palette,
) -> El {
    let key = device_key(device);
    let (rank, count) = position;
    let state = picker.row_state(device);
    let hidden = device.active && picker.is_hidden(device);
    let busy = matches!(state, RowState::Connecting | RowState::Disconnecting);
    let (value, status) = match state {
        RowState::Failed(action, error) => {
            let text = match action {
                Action::Connect(_) => "Couldn't connect",
                Action::Disconnect => "Couldn't disconnect",
            };
            (
                format!("{text}: {error}"),
                Some((text, palette.warning, error)),
            )
        }
        RowState::Connecting => (
            "Connecting".to_owned(),
            Some(("Connecting…", palette.label, "")),
        ),
        RowState::Disconnecting => (
            "Disconnecting".to_owned(),
            Some(("Disconnecting…", palette.label, "")),
        ),
        RowState::LidClosed => (
            "Lid closed".to_owned(),
            Some(("Lid closed", palette.tertiary, "MacBook lid is closed")),
        ),
        RowState::Disconnected => ("Not connected".to_owned(), None),
        _ if hidden => ("In use, hidden".to_owned(), None),
        RowState::InUse => ("In use".to_owned(), None),
        RowState::Idle if !device.can_be_default => {
            ("Cannot be the default device".to_owned(), None)
        }
        RowState::Idle => ("Available".to_owned(), None),
    };
    let compact = picker.priorities.compact_rows;
    let height = if compact {
        COMPACT_ROW_HEIGHT
    } else {
        ROW_HEIGHT
    };
    let name_colour = match state {
        RowState::LidClosed if !selected && !device.active => palette.tertiary,
        _ if !device.available || matches!(state, RowState::LidClosed) && !device.active => {
            palette.secondary
        }
        _ => palette.label,
    };
    let invalid = matches!(state, RowState::Failed(..));
    let connection_help = if device.available {
        "Press Return to switch"
    } else {
        "Double-click or press Return to connect"
    };
    let help = status
        .map(|(_, _, help)| help)
        .filter(|help| !help.is_empty())
        .unwrap_or(connection_help);
    let description = if invalid {
        value.clone()
    } else {
        format!("{value}. {help}")
    };
    let mut line = row()
        .key(&key)
        .data(DeviceRow(key.clone()))
        .role("radio")
        .label(format!("{} {}", device.name, device.direction.label()))
        .checked(device.active)
        .description(description)
        .a11y_value(value)
        .help(help)
        .help_keys([HelpKey::text("↩")])
        .position_in_set(rank, count)
        .busy(busy)
        .invalid(invalid)
        .shortcut_hint("↩")
        .focusable(true)
        .no_focus_ring()
        .preserve_focus_on_press(true)
        .on_press_tx({
            let key = key.clone();
            move |picker: &mut Root, tx| {
                send(picker, tx, Msg::SelectAfterClick(key.clone()));
            }
        })
        .on_double_press_tx({
            let key = key.clone();
            move |picker: &mut Root, tx| {
                send(picker, tx, Msg::DoubleClick(key.clone()));
            }
        })
        .on_focus_change({
            let key = key.clone();
            move |picker: &mut Root, focused, tx| {
                if focused && tx.focus_visible() {
                    send(picker, tx, Msg::SelectDevice(key.clone()));
                }
            }
        })
        .on_secondary_press({
            let key = key.clone();
            move |picker: &mut Root, press, tx| {
                send(picker, tx, Msg::CancelPendingSelection);
                let Some(menu) = device_menu(picker, &key) else {
                    return;
                };
                let key = key.clone();
                tx.popup_menu(
                    menu,
                    press,
                    move |picker: &mut Root, picked, tx| match picked {
                        Some("connect") => {
                            send(picker, tx, Msg::Connect(key.clone(), true));
                        }
                        Some("disconnect") => {
                            send(picker, tx, Msg::Connect(key.clone(), false));
                        }
                        Some("move-up") => {
                            send(picker, tx, Msg::MovePriority(key.clone(), -1));
                        }
                        Some("move-down") => {
                            send(picker, tx, Msg::MovePriority(key.clone(), 1));
                        }
                        Some("hide") => {
                            send(picker, tx, Msg::ToggleVisibilityFor(key.clone()));
                        }
                        _ => (),
                    },
                );
            }
        })
        .on_drag({
            let source = key.clone();
            move |picker: &mut Root, drag, tx| {
                if drag.phase == Phase::Down {
                    if drag.clicks > 1 {
                        send(picker, tx, Msg::CancelClick(source.clone()));
                    }
                    return;
                }
                if drag.cancelled() {
                    send(picker, tx, Msg::CancelDrop);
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
                    move |picker: &mut Root, picked, tx| {
                        let target = picked.as_ref().and_then(|hit| hit.data::<DeviceRow>());
                        send(
                            picker,
                            tx,
                            Msg::DragPriority {
                                source: source.clone(),
                                target: target.map(|row| row.0.clone()),
                                finished,
                            },
                        );
                    },
                );
            }
        })
        .transition(Transition::opacity())
        .transition_motion(
            Curve::tween(0.18, Easing::EASE_OUT),
            Curve::tween(0.14, Easing::EASE_IN),
        )
        .w_full()
        .h(height)
        .px(8.0)
        .center_y()
        .radius(8.0)
        .continuous_corners()
        .fill(if selected {
            palette.selected
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if selected {
            palette.selected
        } else {
            palette.hover
        })
        .press_fill(palette.press)
        .child(
            label(
                rank.to_string(),
                11.0,
                500.0,
                if selected {
                    palette.secondary
                } else {
                    palette.tertiary
                },
            )
            .w(RANK_W)
            .align(Align::End)
            .a11y_hidden(),
        )
        .child(
            el().ml(6.0)
                .mr(8.0)
                .w(DISC)
                .center()
                .child(device_disc(device, &state, compact, palette)),
        )
        .child(
            label(
                device.name.clone(),
                DEVICE_TEXT_SIZE,
                if device.active { 600.0 } else { 400.0 },
                name_colour,
            )
            .grow(1.0)
            .shrink()
            .help(&device.name)
            .a11y_hidden(),
        );
    if selected && palette.increased_contrast {
        line = line.border(1.0, palette.label.alpha(0.35));
    }
    if let Some((text, colour, help)) = status {
        let status = label(text, 11.0, if invalid { 600.0 } else { 500.0 }, colour)
            .max_w(120.0)
            .ml(8.0);
        line = line.child(if help.is_empty() {
            status
        } else {
            status.help(help)
        });
    }
    if hidden {
        line = line.child(
            label("Hidden", 11.0, 500.0, palette.tertiary)
                .ml(8.0)
                .help("Hidden in Settings; shown while in use")
                .a11y_hidden(),
        );
    }
    if selected && status.is_none() && !hidden {
        let mut trailing = row()
            .key("row-shortcut-slot")
            .center_y()
            .justify_end()
            .size(56.0, 18.0)
            .a11y_hidden();
        if picker.show_shortcuts {
            trailing = trailing.child(shortcut_hint(REORDER_KEYS, 11.0, palette));
        }
        line = line.child(trailing);
    }
    if let Some((target, after)) = &picker.drop_target
        && target == &key
    {
        line = line.child(
            el().h(2.0)
                .radius(1.0)
                .fill(palette.label.alpha(0.7))
                .pin(
                    Some(NAME_X),
                    Some(if *after { height - 2.0 } else { 0.0 }),
                    Some(8.0),
                    None,
                )
                .a11y_hidden(),
        );
    }
    line
}

fn device_menu(picker: &Root, key: &str) -> Option<PopupMenu> {
    let devices = picker.visible_devices();
    let rank = devices
        .iter()
        .position(|device| device_key(device) == key)?;
    let device = devices[rank];
    let mut menu = PopupMenu::new();
    if device.bluetooth
        && address_from_audio_uid(&device.uid).is_some()
        && !matches!(
            picker.row_state(device),
            RowState::Connecting | RowState::Disconnecting
        )
    {
        if !device.available {
            menu = menu.item(PopupItem::new("connect", "Connect").symbol("link"));
        } else if picker.priorities.bluetooth_disconnection {
            menu = menu.item(PopupItem::new("disconnect", "Disconnect").symbol("link.badge.minus"));
        }
    }
    let can_move = |other: usize| {
        devices
            .get(other)
            .is_some_and(|other| other.direction == device.direction)
    };
    let mut menu = menu
        .item(
            PopupItem::new("move-up", "Move Up")
                .symbol("arrow.up")
                .enabled(rank.checked_sub(1).is_some_and(can_move))
                .key_equivalent("cmd+k".parse().unwrap()),
        )
        .item(
            PopupItem::new("move-down", "Move Down")
                .symbol("arrow.down")
                .enabled(can_move(rank + 1))
                .key_equivalent("cmd+j".parse().unwrap()),
        );
    if !picker.is_hidden(device) {
        menu = menu.item(PopupItem::new("hide", "Hide from List").symbol("eye.slash"));
    }
    Some(menu)
}

fn stereo_hfp_row(picker: &Root, device: &Device, palette: &Palette) -> El {
    let status = if picker.priorities.stereo_hfp {
        let current = picker
            .airpods_status
            .as_ref()
            .filter(|(id, _)| *id == device.id);
        match current.map(|(_, status)| status.as_str()) {
            None => Some("Checking AirPods…"),
            Some("48 kHz Stereo HFP") => None,
            Some(status) => Some(status),
        }
    } else {
        None
    };
    col()
        .key("airpods-controls")
        .w_full()
        .pl(NAME_X - 8.0)
        .child(
            switch(
                "airpods-stereo",
                "Stereo HFP",
                DEVICE_TEXT_SIZE,
                picker.priorities.stereo_hfp,
                status.map(|status| {
                    label(status, 11.0, 500.0, palette.secondary)
                        .help(status)
                        .max_w(150.0)
                }),
                palette,
                Setting::StereoHfp,
            )
            .help(STEREO_HELP),
        )
}

fn heading(title: &str, palette: &Palette) -> El {
    row()
        .role("heading")
        .label(title)
        .h(HEADING_HEIGHT)
        .px(8.0)
        .center_y()
        .child(label(title, 11.5, 600.0, palette.secondary))
}

fn device_section(
    picker: &Root,
    devices: &[&Device],
    direction: Direction,
    palette: &Palette,
) -> El {
    let title = direction.label();
    let mut list = col()
        .key(format!("list-{title}"))
        .role("radiogroup")
        .label(format!("{title} devices"))
        .w_full();
    let devices = devices
        .iter()
        .enumerate()
        .filter(|(_, device)| device.direction == direction)
        .collect::<Vec<_>>();
    for (rank, (index, device)) in devices.iter().copied().enumerate() {
        list = list.child(device_row(
            device,
            (rank + 1, devices.len()),
            index == picker.selected,
            picker,
            palette,
        ));
        if picker.in_use_stereo_hfp_output() == Some(device) {
            list = list.child(stereo_hfp_row(picker, device, palette));
        }
    }
    if devices.is_empty() {
        list = list.child(row().h(ROW_HEIGHT).pl(NAME_X).center_y().child(label(
            "No devices",
            11.0,
            500.0,
            palette.tertiary,
        )));
    }
    col()
        .w_full()
        .child(heading(title, palette))
        .child(list)
        .child(audio_controls(picker, direction, palette))
}

fn slider_track(level: Option<f32>, muted: bool, palette: &Palette) -> El {
    const TRACK: f32 = 6.0;
    let track_y = (SLIDER_HEIGHT - TRACK) / 2.0;
    let track = el()
        .role("slider")
        .focusable(true)
        .grow(1.0)
        .h(SLIDER_HEIGHT)
        .child(
            el().h(TRACK)
                .pin(Some(0.0), Some(track_y), Some(0.0), None)
                .radius(TRACK / 2.0)
                .fill(palette.well)
                .a11y_hidden(),
        );
    let Some(level) = level else {
        return track.a11y_value("Volume unknown");
    };
    track
        .range_value(f64::from(level), 0.0, 1.0)
        .range_step(0.05)
        .a11y_value(format!("{:.0}%", level * 100.0))
        .child(
            el().pin(Some(KNOB / 2.0), Some(0.0), Some(KNOB / 2.0), Some(0.0))
                .a11y_hidden()
                .child(
                    el().w_frac(level)
                        .h_full()
                        .absolute(0.0, 0.0)
                        .child(
                            el().h(TRACK)
                                .pin(Some(-KNOB / 2.0), Some(track_y), Some(0.0), None)
                                .radius(TRACK / 2.0)
                                .fill(if muted {
                                    palette.tertiary
                                } else {
                                    palette.label
                                }),
                        )
                        .child(palette.thumb(KNOB).pin(
                            None,
                            Some((SLIDER_HEIGHT - KNOB) / 2.0),
                            Some(-KNOB / 2.0),
                            None,
                        )),
                ),
        )
}

fn slider_row(leading: El, slider: Option<El>, readout: El) -> El {
    let line = row()
        .w_full()
        .h(SLIDER_HEIGHT)
        .pr(8.0)
        .center_y()
        .child(row().w(NAME_X).pl(25.0).center_y().child(leading));
    if let Some(slider) = slider {
        line.child(slider).child(
            row()
                .w(READOUT_W + 8.0)
                .pl(8.0)
                .center_y()
                .justify_end()
                .child(readout),
        )
    } else {
        line.child(readout)
    }
}

fn audio_controls(picker: &Root, direction: Direction, palette: &Palette) -> El {
    let output = direction == Direction::Output;
    let title = direction.label();
    let controls = picker.controls(direction);
    let mute_state = controls.muted.value();
    let muted = mute_state == Some(true);
    let show_mute_hint = output && controls.muted.is_available() && picker.show_shortcuts;
    let mut leading = el()
        .size(28.0, 28.0)
        .radius(6.0)
        .center()
        .child(if show_mute_hint {
            shortcut_hint("⌘M", 10.0, palette)
        } else {
            glyph(
                audio_glyph(direction, muted),
                14.0,
                if controls.muted.is_available() {
                    palette.label
                } else {
                    palette.tertiary
                },
            )
        });
    if controls.muted.is_available() {
        let action = if muted { "Unmute" } else { "Mute" };
        leading = leading
            .key(format!("mute-{title}"))
            .role("button")
            .label(format!("Mute {title}"))
            .help(format!("{action} {title}"))
            .focusable(true)
            .hover_fill(palette.hover)
            .press_fill(palette.press)
            .on_press_tx(move |p: &mut Root, tx| {
                send(p, tx, Msg::Mute(direction));
            });
        if let Some(muted) = mute_state {
            leading = leading.checked(muted);
        }
        if output {
            leading = leading.help_keys(help_keys("M")).shortcut_hint("⌘M");
        }
    }
    let line = if controls.volume.is_available() {
        let level = controls.volume.value();
        let control_label = if output {
            "Output volume"
        } else {
            "Input gain"
        };
        let mut track = slider_track(level, muted, palette)
            .key(format!("volume-slider-{title}"))
            .label(control_label)
            .on_set_value(move |picker: &mut Root, value, tx| {
                send(
                    picker,
                    tx,
                    Msg::Volume(direction, value as f32, VolumeGesture::Set),
                );
            })
            .on_step(move |picker: &mut Root, steps, tx| {
                send(
                    picker,
                    tx,
                    Msg::AdjustVolume(direction, steps as f32 * 0.05),
                );
            })
            .on_key(move |picker: &mut Root, event, tx| {
                if event.mods.cmd || event.mods.ctrl || event.mods.alt {
                    return false;
                }
                match event.key {
                    Key::Left | Key::Down => {
                        send(picker, tx, Msg::AdjustVolume(direction, -0.05));
                    }
                    Key::Right | Key::Up => {
                        send(picker, tx, Msg::AdjustVolume(direction, 0.05));
                    }
                    Key::Home => {
                        send(picker, tx, Msg::Volume(direction, 0.0, VolumeGesture::Set));
                    }
                    Key::End => {
                        send(picker, tx, Msg::Volume(direction, 1.0, VolumeGesture::Set));
                    }
                    _ => return false,
                }
                true
            })
            .on_drag(move |picker: &mut Root, drag, tx| {
                if drag.phase == Phase::Down {
                    drag.data = picker
                        .controls(direction)
                        .volume
                        .value()
                        .unwrap_or(f32::NAN);
                }
                let value = if drag.cancelled() {
                    drag.data
                } else {
                    (drag.x - KNOB / 2.0) / (drag.w - KNOB).max(1.0)
                };
                if drag.phase == Phase::Up {
                    {
                        send(
                            picker,
                            tx,
                            Msg::Volume(direction, value, VolumeGesture::Finish),
                        );
                    };
                } else {
                    {
                        send(
                            picker,
                            tx,
                            Msg::Volume(direction, value, VolumeGesture::Drag),
                        );
                    };
                }
                tx.instant();
            });
        if output {
            track = track
                .help(control_label)
                .help_keys(help_keys("− / ="))
                .shortcut_hint(VOLUME_KEYS);
        }
        let readout = if output && picker.show_shortcuts {
            shortcut_hint(VOLUME_KEYS, 11.0, palette)
        } else {
            match level {
                None => label("—", 11.0, 500.0, palette.secondary),
                Some(_) if muted => label("Muted", 11.0, 600.0, palette.secondary),
                Some(level) => label(
                    format!("{:.0}%", level * 100.0),
                    11.0,
                    500.0,
                    palette.secondary,
                ),
            }
        };
        slider_row(leading, Some(track), readout)
    } else {
        slider_row(
            leading,
            None,
            label("No volume control", 11.0, 500.0, palette.tertiary),
        )
    };
    line.key(format!("controls-{title}"))
}

fn display_controls(picker: &Root, palette: &Palette) -> El {
    let mut section = col().w_full().child(disclosure(
        displays::HEADER,
        "Displays",
        picker.priorities.displays_open,
        None,
        palette,
        |picker: &mut Root, tx| {
            send(picker, tx, Msg::ToggleDisplays);
        },
    ));
    if !picker.priorities.displays_open {
        return section;
    }
    let panel = &picker.displays;
    let brightness_only = panel.levels.iter().filter(|level| {
        !panel
            .screens
            .iter()
            .any(|entry| entry.screen.owns(&level.display))
    });
    let blocks = panel.screens.len() + brightness_only.clone().count();
    if blocks == 0 {
        let status = if picker.displays.ready {
            "No displays"
        } else {
            "Finding displays…"
        };
        section =
            section.child(
                el().pl(NAME_X)
                    .child(label(status, 11.0, 500.0, palette.secondary)),
            );
    }
    for entry in &panel.screens {
        let screen = &entry.screen;
        let mut block = col().key(format!("display-{}", screen.uuid)).w_full();
        if blocks > 1 {
            block = block.child(heading(&screen.name, palette));
        }
        let level = panel.level_for(screen);
        if let Some(level) = level {
            block = block.child(brightness_row(picker, level, palette));
        }
        section = section.child(block.child(resolution_row(entry, level, panel.applying, palette)));
    }
    for level in brightness_only {
        let mut block = col()
            .key(format!("display-{}", level.display.uuid))
            .w_full();
        if blocks > 1 {
            block = block.child(heading(&level.display.name, palette));
        }
        section = section.child(block.child(brightness_row(picker, level, palette)));
    }
    if let Some(issue) = &panel.issue {
        section = section.child(
            el().pl(NAME_X)
                .child(label(issue, 11.0, 600.0, palette.warning)),
        );
    }
    section
}

fn brightness_row(picker: &Root, entry: &displays::DisplayLevel, palette: &Palette) -> El {
    let uuid = &entry.display.uuid;
    let level = entry.level;
    let track = slider_track(Some(level), false, palette)
        .key(format!("brightness-{uuid}"))
        .label(format!("{} brightness", entry.display.name))
        .help(format!("{} brightness", entry.display.name))
        .help_keys(help_keys("[ / ]"))
        .shortcut_hint(BRIGHTNESS_KEYS)
        .on_focus_change({
            let uuid = uuid.clone();
            move |picker: &mut Root, focused, tx| {
                if focused {
                    send(picker, tx, Msg::Display(DisplayMsg::Select(uuid.clone())));
                }
            }
        })
        .on_set_value({
            let uuid = uuid.clone();
            move |picker: &mut Root, value, tx| {
                send(
                    picker,
                    tx,
                    Msg::Display(DisplayMsg::Set(uuid.clone(), value as f32)),
                );
            }
        })
        .on_step({
            let uuid = uuid.clone();
            move |picker: &mut Root, steps, tx| {
                if let Some(level) = picker.displays.level(&uuid) {
                    send(
                        picker,
                        tx,
                        Msg::Display(DisplayMsg::Set(uuid.clone(), level + steps as f32 * 0.05)),
                    );
                }
            }
        })
        .on_key({
            let uuid = uuid.clone();
            move |picker: &mut Root, event, tx| {
                if event.mods.cmd || event.mods.ctrl || event.mods.alt {
                    return false;
                }
                let current = picker.displays.level(&uuid).unwrap_or(level);
                let next = match event.key {
                    Key::Left | Key::Down => current - 0.05,
                    Key::Right | Key::Up => current + 0.05,
                    Key::Home => 0.0,
                    Key::End => 1.0,
                    _ => return false,
                };
                send(
                    picker,
                    tx,
                    Msg::Display(DisplayMsg::Set(uuid.clone(), next)),
                );
                true
            }
        })
        .on_drag({
            let uuid = uuid.clone();
            move |picker: &mut Root, drag, tx| {
                if drag.phase == Phase::Down {
                    drag.data = picker.displays.level(&uuid).unwrap_or(level);
                }
                let next = (drag.x - KNOB / 2.0) / (drag.w - KNOB).max(1.0);
                if drag.phase == Phase::Up {
                    send(
                        picker,
                        tx,
                        Msg::Display(DisplayMsg::Finish {
                            uuid: uuid.clone(),
                            level: next,
                            original: drag.data,
                            cancelled: drag.cancelled(),
                        }),
                    );
                } else {
                    send(
                        picker,
                        tx,
                        Msg::Display(DisplayMsg::Preview(uuid.clone(), next)),
                    );
                }
                tx.instant();
            }
        });
    let readout = if picker.show_shortcuts {
        shortcut_hint(BRIGHTNESS_KEYS, 11.0, palette)
    } else {
        label(
            format!("{:.0}%", level * 100.0),
            11.0,
            500.0,
            palette.secondary,
        )
    };
    let leading = el()
        .size(28.0, 28.0)
        .center()
        .child(glyph(&SUN, 13.0, palette.secondary));
    slider_row(leading, Some(track), readout)
}

fn resolution_row(
    entry: &displays::ScreenEntry,
    level: Option<&displays::DisplayLevel>,
    applying: bool,
    palette: &Palette,
) -> El {
    let leading = el().size(28.0, 28.0).center().a11y_hidden().child(glyph(
        if entry.screen.builtin {
            &LAPTOP
        } else {
            &DISPLAY
        },
        13.0,
        palette.secondary,
    ));
    if entry.modes.choices.is_empty() && entry.pending.is_none() {
        return slider_row(
            leading,
            None,
            label("Resolution unavailable", 11.0, 500.0, palette.secondary),
        );
    }

    let title = entry.pending.map_or_else(
        || {
            entry.modes.current_choice().map_or_else(
                || {
                    entry.modes.current.map_or_else(
                        || "Choose resolution".to_owned(),
                        |target| target.resolution.label(),
                    )
                },
                |choice| choice.title(),
            )
        },
        |pending| {
            entry
                .modes
                .choices
                .iter()
                .find(|choice| choice.target.resolution == pending)
                .map_or_else(|| pending.label(), |choice| choice.title())
        },
    );
    let refresh = entry
        .modes
        .current
        .map_or_else(String::new, |current| refresh_label(current.refresh_mhz));
    let value = entry.modes.current.map_or_else(
        || "Current resolution unavailable".to_owned(),
        |current| format!("{}, {refresh}", current.resolution.label()),
    );
    let name = &entry.screen.name;
    let uuid = entry.screen.uuid.clone();
    let key = format!("{}{uuid}", displays::RESOLUTION_PREFIX);
    let mut trigger = row()
        .key(key.clone())
        .role("button")
        .has_popup(HasPopup::Menu)
        .focusable(true)
        .label(format!("{name} resolution"))
        .help(format!("Choose how large text and windows look on {name}"))
        .a11y_value(value)
        .grow(1.0)
        .min_w(0.0)
        .h(22.0)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(5.0)
        .fill(palette.well)
        .hover_fill(palette.hover)
        .press_fill(palette.press)
        .disabled(applying)
        .child(
            label(title, 12.0, 500.0, palette.label)
                .grow(1.0)
                .min_w(0.0),
        )
        .child(glyph(&CHEVRONS_UP_DOWN, 11.0, palette.secondary))
        .on_press_tx(move |picker: &mut Root, tx| {
            if picker.displays.applying {
                return;
            }
            let Some(entry) = picker.displays.screen(&uuid) else {
                return;
            };
            let current_id = entry
                .modes
                .current
                .map_or_else(String::new, |target| target.resolution.id());
            let menu = PopupMenu::picker(
                entry
                    .modes
                    .choices
                    .iter()
                    .map(|choice| (choice.target.resolution.id(), choice.title())),
                &current_id,
            );
            let uuid = uuid.clone();
            let key = key.clone();
            tx.popup_menu(
                menu,
                PopupAnchor::Key(key.clone()),
                move |picker: &mut Root, picked, tx| {
                    if let Some(resolution) = picked.and_then(Resolution::parse) {
                        send(
                            picker,
                            tx,
                            Msg::Display(DisplayMsg::Choose(uuid.clone(), resolution)),
                        );
                    }
                    tx.focus(&key, false);
                },
            );
        });
    if let Some(level) = level {
        let uuid = level.display.uuid.clone();
        trigger = trigger.on_focus_change(move |picker: &mut Root, focused, tx| {
            if focused {
                send(picker, tx, Msg::Display(DisplayMsg::Select(uuid.clone())));
            }
        });
    }
    let readout = if entry.pending.is_some() {
        "…".to_owned()
    } else {
        refresh
    };
    slider_row(
        leading,
        Some(trigger),
        label(readout, 11.0, 500.0, palette.secondary),
    )
}

fn audio_section(picker: &Root, palette: &Palette) -> El {
    let mut section = col().w_full().gap(2.0).child(disclosure(
        AUDIO_HEADER,
        "Audio",
        picker.priorities.audio_open,
        None,
        palette,
        |picker: &mut Root, tx| {
            send(picker, tx, Msg::ToggleAudio);
        },
    ));
    if let Some(error) = picker.priority_error() {
        section = section.child(
            el().px(8.0)
                .child(label(error, 11.0, 600.0, palette.warning)),
        );
    }
    if picker.priorities.audio_open {
        let devices = picker.visible_devices();
        let mut lists = col()
            .key(DEVICE_LIST)
            .label("Audio devices")
            .focusable(true)
            .autofocus()
            .no_focus_ring()
            .on_key(|picker: &mut Root, event, tx| send(picker, tx, Msg::ListKey(input(event))))
            .on_focus_change(|picker: &mut Root, focused, tx| {
                if !focused {
                    send(picker, tx, Msg::CancelPendingSelection);
                }
            })
            .w_full()
            .gap(10.0)
            .child(device_section(picker, &devices, Direction::Input, palette))
            .child(device_section(picker, &devices, Direction::Output, palette));
        if let Some(key) = picker.selected_key() {
            lists = lists.active_descendant(key);
        }
        section = section.child(lists);
    }
    if let Some(message) = &picker.problem {
        section = section.child(
            el().px(8.0)
                .child(label(message, 11.0, 600.0, palette.warning)),
        );
    }
    section
}

pub fn view(picker: &Root, cx: &mut Cx<Root>) -> El {
    let model = picker.model();
    let palette = Palette::new(cx, model.preview_accent, model.panel_opacity());
    let separator = || el().h(1.0).mx(8.0).fill(palette.separator).a11y_hidden();
    let panel = glass(
        col()
            .key("audio-panel")
            .w_full()
            .padding(8.0)
            .gap(6.0)
            .on_key_up(|picker: &mut Root, event, tx| send(picker, tx, Msg::KeyUp(input(event)))),
        23.0,
        &palette,
    )
    .child(audio_section(picker, &palette))
    .child(separator())
    .child(display_controls(picker, &palette))
    .child(separator())
    .child(settings(picker, &palette));
    if let Some(height) = model.max_height {
        col()
            .key("picker-scroll")
            .w_full()
            .max_h(height)
            .scroll(ScrollSpec::default())
            .child(panel)
    } else {
        panel
    }
}

pub fn activity_disc(direction: Direction, palette: &Palette) -> El {
    disc(DISC).fill(palette.in_use).child(glyph(
        audio_glyph(direction, false),
        12.0,
        palette.on_in_use,
    ))
}

#[cfg(test)]
mod display_tests {
    use super::*;
    use patchbay_core::{frame::Frame, messages::Report};
    #[test]
    fn screen_without_brightness_listed() {
        let mut picker = Root::preview();
        picker.preview_displays();
        picker.dispatch(
            Msg::Report(Report::DisplaysUpdated {
                session: 0,
                levels: vec![],
                screens: picker
                    .displays
                    .screens
                    .iter()
                    .map(|entry| (entry.screen.clone(), entry.modes.clone()))
                    .collect(),
            }),
            Frame::default(),
        );
        let mut runtime = rune::Runtime::new(
            picker,
            crate::view::view,
            (360.0, 800.0),
            rune::Env::new(true, 1.0),
        );
        runtime.frame(0.0);
        assert!(runtime.find("resolution-studio").is_some());
        assert!(runtime.find("brightness-studio").is_none());
    }

    #[test]
    fn brightness_only_level_still_rendered() {
        let mut picker = Root::preview();
        picker.preview_displays();
        picker.dispatch(
            Msg::Report(Report::DisplaysUpdated {
                session: 0,
                levels: picker
                    .displays
                    .levels
                    .iter()
                    .map(|level| (level.display.clone(), level.level))
                    .collect(),
                screens: vec![],
            }),
            Frame::default(),
        );
        let mut runtime = rune::Runtime::new(
            picker,
            crate::view::view,
            (360.0, 800.0),
            rune::Env::new(true, 1.0),
        );
        runtime.frame(0.0);
        assert!(runtime.find("brightness-studio").is_some());
        assert!(runtime.find("resolution-studio").is_none());
    }
}
