use std::{
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use rune::{AppHandle, Tray};

use device_switcher_audio::{self as audio, airpods::StereoHfp};
use device_switcher_core::activity::activity_change;
use device_switcher_core::activity::{MIC_ALERT, OUTPUT_ALERT, Popup, STEREO_HFP};
use device_switcher_core::{messages::Report, picker::Root};
use device_switcher_types::{Direction, airpods::Status};
use device_switcher_ui::{ReportSink, activity_view::WIDTH};

const SAMPLE: Duration = Duration::from_millis(500);
const POPUP_DURATION: Duration = Duration::from_secs(4);

pub struct Monitor {
    stop: Option<mpsc::Sender<()>>,
    worker: Option<JoinHandle<()>>,
}

impl Monitor {
    pub fn start(
        alerts: Arc<AtomicU8>,
        tray: Option<Arc<Tray>>,
        popup: AppHandle<Popup>,
        picker: AppHandle<Root>,
    ) -> std::io::Result<Self> {
        let (stop, receiver) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("device-activity".into())
            .spawn(move || {
                let mut previous = Vec::new();
                let mut expires = None;
                let mut audio_error = None;
                let mut sequence = 0;
                let mut stereo = StereoHfp::new();
                let mut previous_stereo_status = None;

                while receiver.recv_timeout(SAMPLE) == Err(mpsc::RecvTimeoutError::Timeout) {
                    let enabled = alerts.load(Ordering::Relaxed);
                    let stereo_enabled = enabled & STEREO_HFP != 0;
                    let output = stereo_enabled
                        .then(|| audio::default_device_id(Direction::Output).ok())
                        .flatten();
                    let stereo_status = match stereo.update(stereo_enabled) {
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
                            audio::active_routes(
                                enabled & MIC_ALERT != 0,
                                enabled & OUTPUT_ALERT != 0,
                            ),
                            &mut audio_error,
                        )
                        .and_then(|routes| {
                            let pending = activity_change(&previous, &routes);
                            previous = routes;
                            pending
                        })
                    };
                    if let Some(mut payload) = pending {
                        sequence += 1;
                        payload.sequence = sequence;
                        let handle = popup.clone();
                        let tray = tray.clone();
                        popup.update(move |state, tx| {
                            *state = payload;
                            tx.animated();
                            let _ =
                                crate::tray_anchor::place(&handle, tray.as_deref(), WIDTH, None);
                            handle.show();
                        });
                        expires = Some(Instant::now() + POPUP_DURATION);
                    }
                    if expires.is_some_and(|time| Instant::now() >= time) {
                        popup.hide();
                        expires = None;
                    }
                }
            })?;
        Ok(Self {
            stop: Some(stop),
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
        self.stop.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
