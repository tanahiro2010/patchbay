use std::{
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use rune::{AppHandle, Cx, El, Transition, Tray, col, el};

use crate::audio::airpods::{Status, StereoHfp};
use crate::audio::{self, ActiveRoute, Direction};
use crate::picker::Picker;
use crate::view::{Palette, activity_disc, glass, label};

pub const WIDTH: f32 = 310.0;
pub const MIC_ALERT: u8 = 1;
pub const OUTPUT_ALERT: u8 = 2;
pub const STEREO_HFP: u8 = 8;
const SAMPLE: Duration = Duration::from_millis(500);
const POPUP_DURATION: Duration = Duration::from_secs(4);

#[derive(Default)]
pub struct Popup {
    input: String,
    output: String,
    sequence: u64,
}

impl Popup {
    pub fn preview() -> Self {
        Self {
            input: "USB Audio Interface".to_owned(),
            ..Self::default()
        }
    }

    fn new(routes: &[ActiveRoute]) -> Self {
        let names = |direction| {
            let mut names = routes
                .iter()
                .filter(|route| route.direction == direction)
                .map(|route| route.name.as_str());
            let mut label = names.by_ref().take(3).collect::<Vec<_>>().join(" · ");
            let remaining = names.count();
            if remaining > 0 {
                label.push_str(&format!(" +{remaining}"));
            }
            label
        };
        Self {
            input: names(Direction::Input),
            output: names(Direction::Output),
            ..Self::default()
        }
    }
}

pub fn view(popup: &Popup, cx: &mut Cx<Popup>) -> El {
    let palette = Palette::new(cx, None);
    let card = col()
        .key(format!("activity-card-{}", popup.sequence))
        .w_full()
        .gap(10.0)
        .padding(12.0);
    let card = if cx.system_reduced_motion() {
        card
    } else {
        card.transition(Transition::offset(0.0, -12.0).combined(Transition::opacity()))
    };
    let mut content = glass(card, 16.0, &palette);
    for (title, devices, direction) in [
        ("Microphone in use", &popup.input, Direction::Input),
        ("Audio output in use", &popup.output, Direction::Output),
    ] {
        if devices.is_empty() {
            continue;
        }
        content = content.child(
            col()
                .gap(3.0)
                .child(label(title, 11.0, 600.0, palette.secondary))
                .child(
                    rune::row()
                        .gap(8.0)
                        .center_y()
                        .child(activity_disc(direction, &palette))
                        .child(
                            label(devices.clone(), 14.0, 600.0, palette.label)
                                .grow(1.0)
                                .shrink(),
                        ),
                ),
        );
    }
    el().key("activity-popup").w_full().child(content)
}

pub struct Monitor {
    stop: Option<mpsc::Sender<()>>,
    worker: Option<JoinHandle<()>>,
}

impl Monitor {
    pub fn start(
        alerts: Arc<AtomicU8>,
        tray: Option<Arc<Tray>>,
        popup: AppHandle<Popup>,
        picker: AppHandle<Picker>,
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
                        picker.update(move |picker, _| picker.airpods_status = stereo_status);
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

fn activity_change(previous: &[ActiveRoute], current: &[ActiveRoute]) -> Option<Popup> {
    let directions = [Direction::Input, Direction::Output].map(|direction| {
        current.iter().any(|route| {
            route.direction == direction
                && !previous
                    .iter()
                    .any(|old| old.id == route.id && old.direction == direction)
        })
    });
    if !directions.into_iter().any(|changed| changed) {
        return None;
    }
    let mut popup = Popup::new(current);
    if !directions[0] {
        popup.input.clear();
    }
    if !directions[1] {
        popup.output.clear();
    }
    Some(popup)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(id: u32, name: &str, direction: Direction) -> ActiveRoute {
        ActiveRoute {
            id,
            name: name.to_owned(),
            direction,
        }
    }

    #[test]
    fn shows_actual_input_on_first_use_and_route_change() {
        let original = route(1, "MacBook Pro Microphone", Direction::Input);
        let usb = route(2, "USB Microphone", Direction::Input);
        let output = route(3, "Studio Display", Direction::Output);
        let current = [original.clone(), output.clone()];
        let first = activity_change(&[], &current).unwrap();
        assert_eq!(first.input, "MacBook Pro Microphone");
        assert_eq!(first.output, "Studio Display");
        assert!(activity_change(&current, &current).is_none());
        let next = activity_change(&current, &[usb, output]).unwrap();
        assert_eq!(next.input, "USB Microphone");
        assert!(next.output.is_empty());
        assert!(activity_change(&current, &[]).is_none());
    }
}
