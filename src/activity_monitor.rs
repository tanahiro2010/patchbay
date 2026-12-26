use std::{
    sync::{Arc, Condvar, Mutex, OnceLock},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use rune::{
    App, AppHandle, AppSpec, ConfiguredWindowOptions, MacWindowOptions, Tray, WindowOptions, WindowSpec,
};

use patchbay_audio::{self as audio, airpods::StereoHfp};
use patchbay_core::activity::{Activity, MIC_ALERT, OUTPUT_ALERT, Popup, STEREO_HFP, activity_change};
use patchbay_core::{messages::Report, picker::Root, priorities::PanelOpacity};
use patchbay_types::{Direction, airpods::Status};
use patchbay_ui::{
    ReportSink,
    activity_view::{self, WIDTH},
};

const SAMPLE: Duration = Duration::from_millis(500);
const POPUP_DURATION: Duration = Duration::from_secs(4);

pub fn popup_options() -> ConfiguredWindowOptions {
    WindowOptions {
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
    )
}

#[derive(Default)]
struct AlertState {
    bits: u8,
    stopped: bool,
}

#[derive(Default)]
pub struct Alerts {
    state: Mutex<AlertState>,
    changed: Condvar,
}

impl Alerts {
    pub fn set(&self, bits: u8) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.bits != bits {
            state.bits = bits;
            self.changed.notify_all();
        }
    }

    fn stop(&self) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.stopped = true;
        self.changed.notify_all();
    }

    fn wait_next(&self, park_indefinitely: bool) -> Option<u8> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.stopped {
            return None;
        }
        if park_indefinitely && state.bits == 0 {
            while !state.stopped && state.bits == 0 {
                state = self.changed.wait(state).unwrap_or_else(|e| e.into_inner());
            }
            return (!state.stopped).then_some(state.bits);
        }
        let (next, _) = self
            .changed
            .wait_timeout(state, SAMPLE)
            .unwrap_or_else(|e| e.into_inner());
        (!next.stopped).then_some(next.bits)
    }
}

#[derive(Default)]
pub struct ActivityPopup {
    opacity: Mutex<PanelOpacity>,
    handle: OnceLock<AppHandle<Popup>>,
}

impl ActivityPopup {
    pub fn set_panel_opacity(&self, opacity: PanelOpacity) {
        *self.opacity.lock().unwrap_or_else(|e| e.into_inner()) = opacity;
        if let Some(handle) = self.handle.get() {
            handle.update(move |popup, _| popup.panel_opacity = opacity);
        }
    }

    fn show(self: &Arc<Self>, picker: &AppHandle<Root>, tray: Option<Arc<Tray>>, activity: Activity) {
        if let Some(handle) = self.handle.get().cloned() {
            present_popup(handle, tray, activity);
            return;
        }
        let slot = Arc::clone(self);
        picker.update(move |_, _| {
            let handle = slot
                .handle
                .get_or_init(|| {
                    let opacity = *slot.opacity.lock().unwrap_or_else(|e| e.into_inner());
                    let popup = App::new(AppSpec::new(
                        "Device Activity",
                        (activity_view::WIDTH, 59.0),
                        Popup::default,
                        activity_view::view,
                    ))
                    .windowless()
                    .release_gpu_when_closed()
                    .fit_content_height()
                    .init(move || Popup {
                        panel_opacity: opacity,
                        ..Popup::default()
                    });
                    let handle = popup.handle();
                    let _ = rune::open_window(
                        WindowSpec::from_app("activity", popup).configured_options(popup_options()),
                    );
                    handle
                })
                .clone();
            present_popup(handle, tray, activity);
        });
    }

    fn hide(&self) {
        if let Some(handle) = self.handle.get() {
            handle.hide();
        }
    }
}

fn present_popup(handle: AppHandle<Popup>, tray: Option<Arc<Tray>>, activity: Activity) {
    let target = handle.clone();
    handle.update(move |state, tx| {
        state.activity = activity;
        state.sequence += 1;
        tx.animated();
        let _ = crate::tray_anchor::place(&target, tray.as_deref(), WIDTH, None);
        target.show();
    });
}

pub struct Monitor {
    alerts: Arc<Alerts>,
    worker: Option<JoinHandle<()>>,
}

impl Monitor {
    pub fn start(
        alerts: Arc<Alerts>,
        tray: Option<Arc<Tray>>,
        popup: Arc<ActivityPopup>,
        picker: AppHandle<Root>,
    ) -> std::io::Result<Self> {
        let worker_alerts = Arc::clone(&alerts);
        let worker = thread::Builder::new()
            .name("device-activity".into())
            .spawn(move || {
                let mut previous = Vec::new();
                let mut expires = None;
                let mut audio_error = None;
                let mut stereo = StereoHfp::new();
                let mut stereo_active = false;
                let mut previous_stereo_status = None;

                while let Some(enabled) =
                    worker_alerts.wait_next(expires.is_none() && !stereo_active && previous.is_empty())
                {
                    let stereo_enabled = enabled & STEREO_HFP != 0;
                    let output = stereo_enabled
                        .then(|| audio::default_device_id(Direction::Output).ok())
                        .flatten();
                    let stereo_update = stereo.update(stereo_enabled);
                    stereo_active = !matches!(stereo_update, Ok(Status::Disabled));
                    let stereo_status = match stereo_update {
                        Ok(Status::Disabled) => None,
                        Ok(status) => Some(status.label().to_owned()),
                        Err(error) => Some(error),
                    };
                    let stereo_status = output
                        .zip(stereo_status)
                        .filter(|(id, _)| audio::default_device_id(Direction::Output) == Ok(*id));
                    if stereo_status != previous_stereo_status {
                        previous_stereo_status = stereo_status.clone();
                        picker.report(Report::AirPods(stereo_status));
                    }
                    let pending = if enabled & (MIC_ALERT | OUTPUT_ALERT) == 0 {
                        previous.clear();
                        None
                    } else {
                        report(
                            audio::active_routes(enabled & MIC_ALERT != 0, enabled & OUTPUT_ALERT != 0),
                            &mut audio_error,
                        )
                        .and_then(|routes| {
                            let pending = activity_change(&previous, &routes);
                            previous = routes;
                            pending
                        })
                    };
                    if let Some(activity) = pending {
                        popup.show(&picker, tray.clone(), activity);
                        expires = Some(Instant::now() + POPUP_DURATION);
                    }
                    if expires.is_some_and(|time| Instant::now() >= time) {
                        popup.hide();
                        expires = None;
                    }
                }
            })?;
        Ok(Self {
            alerts,
            worker: Some(worker),
        })
    }
}

fn report<T>(result: Result<T, String>, previous: &mut Option<String>) -> Option<T> {
    match result {
        Ok(value) => {
            *previous = None;
            Some(value)
        }
        Err(error) => {
            if previous.as_ref() != Some(&error) {
                eprintln!("Audio activity unavailable: {error}");
                *previous = Some(error);
            }
            None
        }
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.alerts.stop();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn alerts_unblock_waiting_worker_on_change_and_stop() {
        let alerts = Arc::new(Alerts::default());
        let worker_alerts = Arc::clone(&alerts);
        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            let first = worker_alerts.wait_next(true);
            tx.send(first).unwrap();
            let second = worker_alerts.wait_next(false);
            tx.send(second).unwrap();
            worker_alerts.wait_next(true)
        });
        alerts.set(MIC_ALERT);
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), Some(MIC_ALERT));
        alerts.set(0);
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), Some(0));
        alerts.stop();
        assert_eq!(handle.join().unwrap(), None);
    }
}
