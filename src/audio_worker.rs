use rune::AppHandle;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Sender},
};
use std::thread;
use std::time::Duration;

use crate::audio::{external_controls, set_muted, set_volume};
use device_switcher_audio as audio;
use device_switcher_core::{
    bluetooth::{Action, Request},
    effects::{AudioReport, ExternalWrite},
    messages::Report,
    picker::Root,
};
use device_switcher_types::{Device, Direction};
use device_switcher_ui::ReportSink;

pub fn bluetooth(handle: AppHandle<Root>, address: String, request: Request) {
    let connect = matches!(request.action, Action::Connect(_));
    thread::spawn(move || {
        let result = if connect {
            audio::reconnect(&address)
        } else {
            audio::disconnect(&address)
        };
        let failed = result.is_err();
        handle.report(Report::BluetoothDone {
            address: address.clone(),
            request,
            error: result.err(),
        });
        if !failed {
            thread::sleep(Duration::from_secs(5));
            handle.report(Report::BluetoothDone {
                address,
                request,
                error: Some(request.timeout()),
            });
        }
    });
}
pub fn poll_external_controls(
    handle: AppHandle<Root>,
    device: Device,
    identity: (u32, String),
    cancelled: Arc<AtomicBool>,
    volume_revision: Arc<std::sync::atomic::AtomicU64>,
    mute_revision: Arc<std::sync::atomic::AtomicU64>,
) {
    thread::spawn(move || {
        loop {
            if cancelled.load(Ordering::Relaxed) {
                break;
            }
            let volume_revision_snapshot = volume_revision.load(Ordering::Relaxed);
            let mute_revision_snapshot = mute_revision.load(Ordering::Relaxed);
            let native = audio::native_controls(&device);
            let external = external_controls(&device);
            let unavailable = external.is_none();
            let controls = external.unwrap_or_default();
            handle.report(Report::Audio(AudioReport::ExternalControls {
                identity: identity.clone(),
                native,
                controls,
                cancelled: cancelled.clone(),
                volume_revision: volume_revision_snapshot,
                mute_revision: mute_revision_snapshot,
            }));
            if unavailable {
                break;
            }
            thread::sleep(Duration::from_secs(1));
        }

        handle.report(Report::Audio(AudioReport::PollStopped {
            identity,
            cancelled,
        }));
    });
}

pub fn start_external_writer(
    handle: AppHandle<Root>,
    device: Device,
    identity: (u32, String),
) -> Sender<ExternalWrite> {
    let (sender, receiver) = mpsc::channel::<ExternalWrite>();
    thread::spawn(move || {
        for request in receiver {
            let still_active = audio::devices().is_ok_and(|devices| {
                devices.iter().any(|current| {
                    current.id == identity.0
                        && current.uid == identity.1
                        && current.direction == Direction::Output
                        && current.active
                })
            });
            let result = if still_active {
                match request {
                    ExternalWrite::Volume { value, .. } => set_volume(&device, value),
                    ExternalWrite::Mute { muted, .. } => set_muted(&device, muted),
                }
            } else {
                Err("The active output changed before its control update".to_owned())
            };
            handle.report(Report::Audio(AudioReport::ControlWritten {
                identity: identity.clone(),
                request,
                result,
            }));
        }
    });
    sender
}
