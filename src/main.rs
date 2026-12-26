use patchbay_core::{
    TITLE,
    activity::Popup,
    messages::{Msg, Report},
    picker::{self, Model, Root},
    priorities,
    tray::TrayGlyph,
};
use patchbay_ui::{self as ui, activity_view, send};
mod activity_monitor;
mod audio;
mod audio_worker;
mod display_worker;
mod instance;
mod launch;
mod media_keys;
mod platform;
mod settings;
mod tray_anchor;
mod update;

use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use rune::{
    AnyWindowSpec, App, AppSpec, MacWindowOptions, RunOptions, Tray, TrayEvent, TrayItem, TraySpec,
    WindowOptions, WindowSpec,
};

const VERSION: &str = include_str!("../VERSION");
const ID: &str = "com.ryoppippi.patchbay";
const MOVE_TO_ACTIVE_SPACE: usize = 1 << 1;
const STATIONARY: usize = 1 << 4;
const IGNORES_CYCLE: usize = 1 << 6;
const FULL_SCREEN_AUXILIARY: usize = 1 << 8;
const CAN_JOIN_ALL_APPLICATIONS: usize = 1 << 18;
const PICKER_COLLECTION_BEHAVIOR: usize =
    MOVE_TO_ACTIVE_SPACE | STATIONARY | IGNORES_CYCLE | FULL_SCREEN_AUXILIARY | CAN_JOIN_ALL_APPLICATIONS;

fn version_label() -> String {
    use objc2_foundation::{NSBundle, NSString};

    let version = NSBundle::mainBundle()
        .objectForInfoDictionaryKey(&NSString::from_str("CFBundleShortVersionString"))
        .and_then(|value| value.downcast::<NSString>().ok())
        .map(|value| value.to_string());
    label_for(version.as_deref())
}

fn label_for(version: Option<&str>) -> String {
    let version = version
        .filter(|version| !version.is_empty())
        .unwrap_or(VERSION.trim());
    match version.split_once("-nightly") {
        Some((_, nightly)) => {
            let revision = nightly.rsplit_once('+').map_or(nightly, |(_, revision)| revision);
            format!("Nightly {revision}")
        }
        None => format!("Version {version}"),
    }
}

fn configure(picker: Root) -> Root {
    picker.configured(version_label(), || {
        if rune::tooling::is_headless() {
            0.5
        } else {
            objc2_app_kit::NSEvent::doubleClickInterval()
        }
    })
}

fn main() {
    let launch = launch::mode(std::env::args().skip(1).collect());
    if !matches!(launch, launch::Mode::Tooling(_)) && std::env::var_os("RUNE_LAUNCH_PLAIN").is_none() {
        unsafe {
            std::env::set_var("RUNE_LAUNCH_PLAIN", "1");
        }
    }
    let picker = App::new(AppSpec {
        on_key: Some(|p, event, tx| send(p, tx, Msg::Key(ui::input(event)))),
        poll: Some(|p, now, tx| send(p, tx, Msg::Tick(now))),
        scenes: &[
            ("settings", Root::preview_settings),
            ("displays", Root::preview_displays),
            ("overview", Root::preview_overview),
            ("bluetooth", Root::preview_bluetooth),
            ("graphite", Root::preview_graphite),
            ("states", Root::preview_states),
            ("unknown-ddc-volume", Root::preview_unknown_ddc_volume),
            ("full", Root::preview_full),
            ("cmd-held", Root::preview_shortcuts),
        ],
        ..AppSpec::new(
            TITLE,
            (picker::WIDTH, 400.0),
            || configure(Root::preview()),
            ui::view,
        )
    })
    .windowless()
    .release_gpu_when_closed()
    .tab_visits_controls(true)
    .fit_content_height()
    .on_modifiers(|p, mods, tx| {
        send(p, tx, Msg::Modifiers(ui::modifiers(mods)));
    })
    .on_focus(|picker, focused, tx| {
        if !focused {
            send(picker, tx, Msg::Dismiss);
        }
    })
    .on_reopen(|picker, _, tx| {
        ui::open(picker, tx);
        true
    });
    let picker_options = WindowOptions {
        visible: false,
        borderless: true,
        transparent: true,
        resizable: false,
        min_size: Some((0.0, 0.0)),
        ..WindowOptions::default()
    }
    .macos(
        MacWindowOptions::default()
            .nonactivating_panel(true)
            .corner_radius(23.0)
            .collection_behavior(PICKER_COLLECTION_BEHAVIOR),
    );

    if launch == launch::Mode::E2eWindow {
        let handle = picker.handle();
        let picker = picker.init(move || {
            configure(Root::preview_with(
                None,
                Some(Box::new(move |window| {
                    platform::window_effect(&handle, None, window)
                })),
            ))
        });
        picker.handle().update(ui::open);
        rune::run_windows_with_args(RunOptions { accessory: true }, [], move |_| {
            [WindowSpec::from_app("picker", picker).configured_options(picker_options)]
        });
        return;
    }

    if let launch::Mode::Tooling(args) = launch {
        if !rune::tooling::Args::parse_from(args.clone()).headless() {
            eprintln!("Expected a headless Rune command such as --tree FILE or --snap FILE");
            std::process::exit(2);
        }
        let accent = args.windows(2).find(|pair| pair[0] == "--accent").map(|pair| {
            rune::tok::ACCENT_NAMES
                .iter()
                .position(|name| *name == pair[1])
                .unwrap_or_else(|| {
                    eprintln!("Unknown fixture accent: {}", pair[1]);
                    std::process::exit(2);
                })
        });
        let picker = picker.init(move || configure(Root::preview_with(accent, None)));
        let popup = App::new(AppSpec::new(
            "Device Activity",
            (activity_view::WIDTH, 59.0),
            Popup::default,
            activity_view::view,
        ))
        .windowless()
        .release_gpu_when_closed()
        .fit_content_height()
        .init(Popup::preview);
        rune::run_windows_with_args(RunOptions::default(), args, |_| -> [AnyWindowSpec; 2] {
            [
                WindowSpec::from_app("picker", picker)
                    .configured_options(picker_options)
                    .into(),
                WindowSpec::from_app("activity", popup)
                    .configured_options(activity_monitor::popup_options())
                    .into(),
            ]
        });
        return;
    }

    let picker_handle = picker.handle();
    let reopen = picker_handle.clone();
    match instance::start(move || reopen.update(ui::open)) {
        Ok(instance::Launch::Forwarded) => return,
        Ok(instance::Launch::Primary) => {}
        Err(error) => {
            eprintln!("Could not establish the running Patchbay instance: {error}");
            std::process::exit(1);
        }
    }
    let settings = settings::locate();
    if let Ok(settings) = &settings {
        patchbay_display::load_audio_levels(settings.directory.join(settings::DDC_AUDIO));
    }
    let alerts = Arc::new(activity_monitor::Alerts::default());
    let popup = Arc::new(activity_monitor::ActivityPopup::default());
    let services = Arc::new(platform::Services::default());
    let picker = picker.init({
        let handle = picker_handle.clone();
        let popup = Arc::clone(&popup);
        let alerts = Arc::clone(&alerts);
        let services = services.clone();
        move || {
            let (file, priorities) = match settings {
                Ok(settings) => settings.load_priorities(),
                Err(error) => priorities::PriorityFile::load(Err(error)),
            };
            let notify = handle.clone();
            let updater = update::Updater::start(
                priorities.auto_update,
                Box::new(move |notice| {
                    notify.update(move |picker, tx| {
                        send(picker, tx, Msg::Report(Report::Update(notice)));
                    });
                }),
            );
            let _ = services.updater.set(updater);
            let mut platform = platform::MacPlatform::new(handle, popup, services, alerts, file);
            let model = Model::live(priorities, &mut platform);
            configure(Root::new(model, Box::new(platform)))
        }
    });
    let resources = Rc::new(RefCell::new(None));
    let runtime_resources = resources.clone();
    rune::run_windows_with(RunOptions { accessory: true }, move |_| {
        let tray = match install_tray(picker_handle.clone(), services.clone()) {
            Ok(tray) => Some(Arc::new(tray)),
            Err(error) => {
                eprintln!("Menu bar item unavailable: {error}");
                picker_handle.update(ui::open);
                None
            }
        };
        let anchor = tray.as_ref().map(Arc::downgrade).unwrap_or_default();
        let _ = services.tray.set(anchor);
        picker_handle.update(|picker, tx| {
            send(picker, tx, Msg::TrayReady);
        });
        let monitor = activity_monitor::Monitor::start(alerts, tray.clone(), popup, picker_handle.clone())
            .inspect_err(|error| eprintln!("Audio activity monitor unavailable: {error}"))
            .ok();
        let media_keys = media_keys::MediaKeys::start(picker_handle.clone());
        let keys = media_keys.handle();
        let _ = services.keys.set(keys.clone());
        picker_handle.update(|picker, tx| {
            send(picker, tx, Msg::MediaKeysReady);
        });
        let queued = Arc::new(AtomicBool::new(false));
        let refresh = move || {
            keys.refresh();
            if !queued.swap(true, Ordering::AcqRel) {
                let queued = queued.clone();
                picker_handle.update_if(move |picker, tx| {
                    queued.store(false, Ordering::Release);
                    send(picker, tx, Msg::Report(Report::DevicesChanged))
                });
            }
        };
        let watcher = patchbay_audio::watch(refresh.clone())
            .inspect_err(|error| eprintln!("Audio device updates unavailable: {error}"))
            .ok();
        let lid_watcher = patchbay_display::LidWatcher::new(refresh.clone())
            .inspect_err(|error| eprintln!("Lid updates unavailable: {error}"))
            .ok();
        refresh();
        runtime_resources.replace(Some((monitor, watcher, lid_watcher, media_keys, tray)));

        [WindowSpec::from_app("picker", picker).configured_options(picker_options)]
    });
}

fn install_tray(
    handle: rune::AppHandle<Root>,
    services: Arc<platform::Services>,
) -> Result<Tray, rune::TrayError> {
    let spec = TraySpec::new(ID, TITLE, ui::tray_icon(TrayGlyph::Mark))
        .tooltip(TITLE)
        .menu(vec![
            TrayItem::action("open", "Open Patchbay"),
            TrayItem::Separator,
            TrayItem::action("quit", "Quit Patchbay"),
        ]);
    Tray::new(spec, move |event| match event {
        TrayEvent::Activate { .. } => {
            let click = tray_anchor::click_point();
            handle.update(move |picker, tx| {
                send(picker, tx, Msg::TrayClick(click));
            });
        }
        TrayEvent::Menu(id) if id == "open" => handle.update(ui::open),
        TrayEvent::Menu(id) if id == "quit" => {
            if let Some(updater) = services.updater.get() {
                updater.install_on_quit();
            }
            handle.quit();
        }
        _ => {}
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_the_version_the_bundle_was_stamped_with() {
        assert_eq!(label_for(Some("1.2.0")), "Version 1.2.0");
        assert_eq!(label_for(Some("1.2.0-nightly.417+912be04")), "Nightly 912be04");
        assert_eq!(label_for(None), format!("Version {}", VERSION.trim()));
        assert_eq!(label_for(Some("")), format!("Version {}", VERSION.trim()));
    }

    #[test]
    fn picker_collection_behavior_constant_moves_to_active_space_without_joining_all_spaces() {
        const CAN_JOIN_ALL_SPACES: usize = 1 << 0;
        assert_eq!(PICKER_COLLECTION_BEHAVIOR & CAN_JOIN_ALL_SPACES, 0);
        assert_ne!(PICKER_COLLECTION_BEHAVIOR & MOVE_TO_ACTIVE_SPACE, 0);
    }
}
