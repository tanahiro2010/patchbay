mod activity;
mod picker;
mod view;

use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, atomic::AtomicU8},
};

use audio_switcher::{audio, camera, priorities};
use picker::Picker;
use rune::{
    AnyWindowSpec, App, AppSpec, MacWindowOptions, RunOptions, Tray, TrayEvent, TrayIcon, TrayItem,
    TraySpec, WindowOptions, WindowSpec,
};

const TITLE: &str = "Device Switcher";
const ID: &str = "io.github.x-ryoppippi.audio-switcher";
const SHORTCUT: &str = "ctrl+alt+shift+space";

fn main() {
    let picker = App::new(AppSpec {
        on_key: Some(Picker::key),
        scenes: &[("settings", |picker| picker.settings_open = true)],
        ..AppSpec::new(TITLE, (660.0, 400.0), Picker::preview, view::view)
    })
    .windowless()
    .fit_content_height()
    .on_focus(|picker, focused, _| {
        if !focused {
            picker.dismiss();
        }
    })
    .on_reopen(|picker, _, tx| {
        picker.open(tx);
        true
    })
    .global_shortcut(SHORTCUT, Picker::toggle);
    let picker_options = WindowOptions::launcher_panel().macos(|mac| mac.corner_radius(23.0));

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

    if rune::tooling::is_headless() {
        let popup = popup.init(activity::Popup::preview);
        rune::run_windows(|_| -> [AnyWindowSpec; 2] {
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

    let alerts = Arc::new(AtomicU8::new(0));
    let picker_handle = picker.handle();
    let picker = picker.init({
        let handle = picker_handle.clone();
        let alerts = alerts.clone();
        move || Picker::new(handle, alerts)
    });
    let resources = Rc::new(RefCell::new(None));
    let runtime_resources = resources.clone();
    rune::run_windows_with(
        RunOptions {
            accessory: true,
            ..RunOptions::default()
        },
        move |_| -> [AnyWindowSpec; 2] {
            let tray = match install_tray(picker_handle.clone()) {
                Ok(tray) => Some(Arc::new(tray)),
                Err(error) => {
                    eprintln!("Menu bar item unavailable: {error}");
                    picker_handle.update(Picker::open);
                    None
                }
            };
            let monitor = activity::Monitor::start(alerts, tray.clone(), popup_handle)
                .inspect_err(|error| eprintln!("Audio activity monitor unavailable: {error}"))
                .ok();
            let watcher =
                audio::watch(move || picker_handle.update(|picker, _| picker.refresh(true)))
                    .inspect_err(|error| eprintln!("Audio device updates unavailable: {error}"))
                    .ok();
            runtime_resources.replace(Some((monitor, watcher, tray)));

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
        .tooltip("Device Switcher (⌃⌥⇧Space)")
        .menu(vec![
            TrayItem::action("open", "Open Device Switcher"),
            TrayItem::Separator,
            TrayItem::action("quit", "Quit Device Switcher"),
        ]);
    Tray::new(spec, move |event| match event {
        TrayEvent::Activate { .. } => handle.update(Picker::open),
        TrayEvent::Menu(id) if id == "open" => handle.update(Picker::open),
        TrayEvent::Menu(id) if id == "quit" => handle.quit(),
        _ => {}
    })
}
