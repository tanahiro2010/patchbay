use std::{
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use rune::{
    Align, AppHandle, Cx, DisplayTarget, El, OverlayPlacement, ScreenEdge, SystemMaterial,
    Transition, Tray, col, el, row,
};

use crate::audio::airpods::{Status, StereoHfp};
use crate::audio::{self, ActiveRoute, Direction};
use crate::camera;
use crate::picker::Picker;
use crate::view::{Palette, label, waveform};

pub const WIDTH: f32 = 310.0;
pub const MIC_ALERT: u8 = 1;
pub const OUTPUT_ALERT: u8 = 2;
pub const CAMERA_ALERT: u8 = 4;
pub const STEREO_HFP: u8 = 8;
const SAMPLE: Duration = Duration::from_millis(500);
const POPUP_DURATION: Duration = Duration::from_secs(4);

#[derive(Default)]
pub struct Popup {
    input: String,
    output: String,
    camera: String,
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
    let palette = Palette::new(cx);
    let mut content = col()
        .key(format!("activity-card-{}", popup.sequence))
        .w_full()
        .gap(10.0)
        .padding(12.0)
        .fill(palette.background)
        .radius(16.0)
        .system_material(SystemMaterial::Glass)
        .border(1.0, palette.border)
        .transition(Transition::offset(0.0, -12.0).combined(Transition::opacity()));
    for (title, devices) in [
        ("MICROPHONE IN USE", &popup.input),
        ("AUDIO OUTPUT IN USE", &popup.output),
        ("CAMERA IN USE", &popup.camera),
    ] {
        if devices.is_empty() {
            continue;
        }
        content = content.child(
            row()
                .gap(10.0)
                .center_y()
                .child(waveform(palette.accent))
                .child(
                    col()
                        .gap(3.0)
                        .grow(1.0)
                        .shrink()
                        .child(label(title, 10.0, 700.0, palette.accent))
                        .child(label(devices.clone(), 14.0, 650.0, palette.text)),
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
                let mut cameras = Vec::new();
                let mut audio_error = None;
                let mut camera_error = None;
                let mut sequence = 0;
                let mut stereo = StereoHfp::new();
                let mut previous_stereo_status = None;

                while receiver.recv_timeout(SAMPLE) == Err(mpsc::RecvTimeoutError::Timeout) {
                    let enabled = alerts.load(Ordering::Relaxed);
                    let stereo_status = match stereo.update(enabled & STEREO_HFP != 0) {
                        Ok(Status::Disabled) => None,
                        Ok(status) => Some(status.label().to_owned()),
                        Err(error) => Some(error),
                    };
                    if stereo_status != previous_stereo_status {
                        previous_stereo_status = stereo_status.clone();
                        picker.update(move |picker, _| picker.airpods_status = stereo_status);
                    }
                    let mut pending = None;
                    if enabled & (MIC_ALERT | OUTPUT_ALERT) == 0 {
                        previous.clear();
                    } else {
                        if let Some(routes) = report(
                            audio::active_routes(
                                enabled & MIC_ALERT != 0,
                                enabled & OUTPUT_ALERT != 0,
                            ),
                            &mut audio_error,
                            "Audio activity",
                        ) {
                            pending = activity_change(&previous, &routes);
                            previous = routes;
                        }
                    }
                    if enabled & CAMERA_ALERT == 0 {
                        cameras.clear();
                    } else if let Some(active) = report(
                        camera::active_cameras(),
                        &mut camera_error,
                        "Camera activity",
                    ) {
                        if active.iter().any(|camera| !cameras.contains(&camera.id)) {
                            pending.get_or_insert_with(Popup::default).camera = active
                                .iter()
                                .map(|camera| camera.name.as_str())
                                .collect::<Vec<_>>()
                                .join(" · ");
                        }
                        cameras = active.into_iter().map(|camera| camera.id).collect();
                    }
                    if let Some(mut payload) = pending {
                        sequence += 1;
                        payload.sequence = sequence;
                        let handle = popup.clone();
                        let tray = tray.clone();
                        popup.update(move |state, tx| {
                            *state = payload;
                            tx.animated();
                            position(&handle, tray.as_deref());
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

fn report<T>(result: Result<T, String>, previous: &mut Option<String>, source: &str) -> Option<T> {
    match result {
        Ok(value) => {
            *previous = None;
            Some(value)
        }
        Err(error) => {
            if previous.as_ref() != Some(&error) {
                eprintln!("{source} unavailable: {error}");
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

fn position(popup: &AppHandle<Popup>, tray: Option<&Tray>) {
    if let Some([x, y, width, height]) = tray.and_then(Tray::rect) {
        let centre = x + width / 2;
        if let Some(display) = rune::displays().into_iter().find(|display| {
            let (left, top) = display.position;
            (left..left + display.size.0 as i32).contains(&centre)
                && (top..top + display.size.1 as i32).contains(&(y + height / 2))
        }) {
            let ((left, top), (available, _)) = display.work_area();
            let width = (f64::from(WIDTH) * display.scale).round() as i32;
            let right = (left + available as i32 - width).max(left);
            let x = (centre - width / 2).clamp(left, right);
            popup.set_position((x, top.max(y + height)));
            return;
        }
    }
    popup.place(
        DisplayTarget::Primary,
        OverlayPlacement::Edge {
            edge: ScreenEdge::Top,
            margin: 34.0,
            align: Align::End,
            inset: 14.0,
        },
    );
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
