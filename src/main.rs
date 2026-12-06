mod activity;
mod bluetooth;
mod device_kind;
mod displays;
mod instance;
mod launch;
mod media_keys;
mod picker;
mod priorities;
mod tray_anchor;
mod view;

use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
};

use device_switcher_audio as audio;
use picker::Picker;
use rune::{
    AnyWindowSpec, App, AppSpec, MacWindowOptions, RunOptions, Tray, TrayEvent, TrayIcon, TrayItem,
    TraySpec, WindowOptions, WindowSpec,
};

const TITLE: &str = "Device Switcher";
const VERSION: &str = include_str!("../VERSION");
const ID: &str = "com.ryoppippi.audio-switcher";

fn version_label() -> String {
    use objc2_foundation::{NSBundle, NSString};

    let revision = NSBundle::mainBundle()
        .objectForInfoDictionaryKey(&NSString::from_str("DeviceSwitcherNightlyRevision"))
        .and_then(|value| value.downcast::<NSString>().ok())
        .map(|value| value.to_string())
        .filter(|value| !value.is_empty());
    match revision {
        Some(rev) => format!("Nightly {rev}"),
        None => format!("Version {}", VERSION.trim()),
    }
}
fn main() {
    let launch = launch::mode(std::env::args().skip(1).collect());
    let picker = App::new(AppSpec {
        on_key: Some(Picker::key),
        poll: Some(Picker::poll),
        scenes: &[
            ("settings", |picker| {
                picker.preview_bluetooth();
                picker.priorities.audio_open = false;
                picker.settings_open = true;
                picker.visibility_open = true;
                picker.shortcuts_open = true;
            }),
            ("displays", |picker| {
                picker.priorities.audio_open = false;
                picker.priorities.displays_open = true;
            }),
            ("bluetooth", Picker::preview_bluetooth),
            ("graphite", Picker::preview_graphite),
            ("states", Picker::preview_states),
            ("unknown-ddc-volume", Picker::preview_unknown_ddc_volume),
            ("full", Picker::preview_full),
            ("cmd-held", |picker| {
                picker.preview_graphite();
                picker.show_shortcuts = true;
            }),
        ],
        ..AppSpec::new(TITLE, (picker::WIDTH, 400.0), Picker::preview, view::view)
    })
    .windowless()
    .tab_visits_controls(true)
    .fit_content_height()
    .on_modifiers(Picker::modifiers)
    .on_focus(|picker, focused, _| {
        if !focused {
            picker.dismiss();
        }
    })
    .on_reopen(|picker, _, tx| {
        picker.open(tx);
        true
    });
    let picker_options = WindowOptions::launcher_panel().macos(|mac| mac.corner_radius(23.0));

    if launch == launch::Mode::E2eWindow {
        let handle = picker.handle();
        let picker = picker.init(move || Picker::fixture(handle));
        picker.handle().update(Picker::open);
        rune::run_windows_with_args(RunOptions { accessory: true }, [], move |_| {
            [WindowSpec::from_app("picker", picker).configured_options(picker_options)]
        });
        return;
    }

    let popup = App::new(AppSpec::new(
        "Device Activity",
        (activity::WIDTH, 59.0),
        activity::Popup::default,
        activity::view,
    ))
    .windowless()
    .fit_content_height();
    let popup_handle = popup.handle();
    let popup_options = WindowOptions {
        borderless: true,
        transparent: true,
        resizable: false,
        visible: false,
        click_through: true,
        min_size: Some((0.0, 0.0)),
        ..WindowOptions::default()
    }
    .macos(
        MacWindowOptions::default()
            .nonactivating_panel(true)
            .corner_radius(16.0)
            .level(25),
    );

    if let launch::Mode::Tooling(args) = launch {
        if !rune::tooling::Args::parse_from(args.clone()).headless() {
            eprintln!("Expected a headless Rune command such as --tree FILE or --snap FILE");
            std::process::exit(2);
        }
        let accent = args
            .windows(2)
            .find(|pair| pair[0] == "--accent")
            .map(|pair| {
                rune::tok::ACCENT_NAMES
                    .iter()
                    .position(|name| *name == pair[1])
                    .unwrap_or_else(|| {
                        eprintln!("Unknown fixture accent: {}", pair[1]);
                        std::process::exit(2);
                    })
            });
        let picker = picker.init(move || Picker::preview_with_accent(accent));
        let popup = popup.init(activity::Popup::preview);
        rune::run_windows_with_args(RunOptions::default(), args, |_| -> [AnyWindowSpec; 2] {
            [
                WindowSpec::from_app("picker", picker)
                    .configured_options(picker_options)
                    .into(),
                WindowSpec::from_app("activity", popup)
                    .configured_options(popup_options)
                    .into(),
            ]
        });
        return;
    }

    let picker_handle = picker.handle();
    let reopen = picker_handle.clone();
    match instance::start(move || reopen.update(Picker::open)) {
        Ok(instance::Launch::Forwarded) => return,
        Ok(instance::Launch::Primary) => {}
        Err(error) => {
            eprintln!("Could not establish the running Device Switcher instance: {error}");
            std::process::exit(1);
        }
    }
    if let Ok(path) = priorities::priorities_path() {
        device_switcher_display::load_audio_levels(path.with_file_name("ddc-audio.json"));
    }
    let alerts = Arc::new(AtomicU8::new(0));
    let picker = picker.init({
        let handle = picker_handle.clone();
        let alerts = alerts.clone();
        move || Picker::new(handle, alerts)
    });
    let resources = Rc::new(RefCell::new(None));
    let runtime_resources = resources.clone();
    rune::run_windows_with(
        RunOptions { accessory: true },
        move |_| -> [AnyWindowSpec; 2] {
            let tray = match install_tray(picker_handle.clone()) {
                Ok(tray) => Some(Arc::new(tray)),
                Err(error) => {
                    eprintln!("Menu bar item unavailable: {error}");
                    picker_handle.update(Picker::open);
                    None
                }
            };
            let anchor = tray.as_ref().map(Arc::downgrade).unwrap_or_default();
            picker_handle.update(move |picker, _| picker.connect_tray(anchor));
            let monitor =
                activity::Monitor::start(alerts, tray.clone(), popup_handle, picker_handle.clone())
                    .inspect_err(|error| eprintln!("Audio activity monitor unavailable: {error}"))
                    .ok();
            let media_keys = media_keys::MediaKeys::start(picker_handle.clone());
            let keys = media_keys.handle();
            picker_handle.update({
                let keys = keys.clone();
                move |picker, _| picker.connect_media_keys(keys)
            });
            let queued = Arc::new(AtomicBool::new(false));
            let refresh = move || {
                keys.refresh();
                if !queued.swap(true, Ordering::AcqRel) {
                    let queued = queued.clone();
                    picker_handle.update_if(move |picker, tx| {
                        queued.store(false, Ordering::Release);
                        picker.audio_changed(tx)
                    });
                }
            };
            let watcher = audio::watch(refresh.clone())
                .inspect_err(|error| eprintln!("Audio device updates unavailable: {error}"))
                .ok();
            let lid_watcher = device_switcher_display::LidWatcher::new(refresh.clone())
                .inspect_err(|error| eprintln!("Lid updates unavailable: {error}"))
                .ok();
            refresh();
            runtime_resources.replace(Some((monitor, watcher, lid_watcher, media_keys, tray)));

            [
                WindowSpec::from_app("picker", picker)
                    .configured_options(picker_options)
                    .into(),
                WindowSpec::from_app("activity", popup)
                    .configured_options(popup_options)
                    .into(),
            ]
        },
    );
}

fn install_tray(handle: rune::AppHandle<Picker>) -> Result<Tray, rune::TrayError> {
    let mut pixels = vec![0; 32 * 32 * 4];
    for (bar, height) in [8, 16, 24, 16, 8].into_iter().enumerate() {
        for y in (32 - height) / 2..(32 + height) / 2 {
            for x in 3 + bar * 5..6 + bar * 5 {
                pixels[(y * 32 + x) * 4 + 3] = 255;
            }
        }
    }

    let spec = TraySpec::new(ID, TITLE, TrayIcon::rgba(32, 32, pixels).template(true))
        .tooltip(TITLE)
        .menu(vec![
            TrayItem::action("open", "Open Device Switcher"),
            TrayItem::Separator,
            TrayItem::action("quit", "Quit Device Switcher"),
        ]);
    Tray::new(spec, move |event| match event {
        TrayEvent::Activate { .. } => {
            let click = tray_anchor::click_point();
            handle.update(move |picker, tx| picker.open_at(tx, click));
        }
        TrayEvent::Menu(id) if id == "open" => handle.update(Picker::open),
        TrayEvent::Menu(id) if id == "quit" => handle.quit(),
        _ => {}
    })
}
