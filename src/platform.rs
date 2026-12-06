use crate::audio::{self, BluetoothDevice, Device, Direction};
use crate::effects::Probe;
use crate::{
    effects::{Effect, Receipt, Window},
    picker::{Picker, WIDTH},
};
use device_switcher_core::{priorities::PriorityFile, tray::TrayGlyph};
use rune::{AppHandle, Tray};
use std::sync::{
    Arc, Weak,
    atomic::{AtomicU8, Ordering},
};

mod audio_worker;
use audio_worker::AudioControls;

pub struct Desktop {
    #[cfg(test)]
    pub performed: Vec<&'static str>,
    audio: AudioControls,
    pub live: bool,
    defaults: [Option<u32>; 2],
    pub handle: Option<AppHandle<Picker>>,
    tray: Weak<Tray>,
    shown: Option<(TrayGlyph, String)>,
    pub alerts: Arc<AtomicU8>,
    pub file: PriorityFile,
}

impl Desktop {
    pub fn new(file: PriorityFile) -> Self {
        Self {
            #[cfg(test)]
            performed: Vec::new(),
            audio: AudioControls::default(),
            live: false,
            defaults: [None; 2],
            handle: None,
            tray: Weak::new(),
            shown: None,
            alerts: Arc::default(),
            file,
        }
    }

    pub fn connect_tray(&mut self, tray: Weak<Tray>) {
        self.tray = tray;
        self.shown = None;
    }

    pub fn perform(&mut self, effect: Effect<'_>) -> Result<Receipt, String> {
        #[cfg(test)]
        self.performed.push(match &effect {
            Effect::Window(Window::Open(_)) => "open",
            Effect::Window(Window::Reposition) => "place",
            Effect::Window(Window::Hide) => "hide",
            Effect::SetAlerts(_) => "alerts",
            Effect::SetTray(..) => "tray",
            Effect::SavePriorities(_) => "save",
            Effect::SelectDefault(_) => "select",
            Effect::Bluetooth { .. } => "bluetooth",
        });
        let mut receipt = Receipt::default();
        match effect {
            Effect::SelectDefault(device) => {
                if self.live {
                    audio::select(device)?;
                } else {
                    self.defaults[usize::from(device.direction == Direction::Output)] =
                        Some(device.id);
                }
            }
            Effect::Bluetooth {
                address,
                request,
                now,
            } => {
                if self.live {
                    if let Some(handle) = self.handle.clone() {
                        crate::audio_worker::bluetooth(handle, address, request);
                    }
                } else {
                    let delay = if self.handle.is_some() { 1.5 } else { 0.45 };
                    receipt.connection_due = Some((address, request, now + delay));
                }
            }
            Effect::Window(window) => {
                if let Some(handle) = &self.handle {
                    match window {
                        Window::Open(_) | Window::Reposition => {
                            let click = match window {
                                Window::Open(click) => click,
                                _ => None,
                            };
                            receipt.height = crate::tray_anchor::place(
                                handle,
                                self.tray.upgrade().as_deref(),
                                WIDTH,
                                click,
                            );
                            if matches!(window, Window::Open(_)) {
                                handle.open();
                            }
                        }
                        Window::Hide => handle.hide(),
                    }
                }
            }
            Effect::SetTray(glyph, tooltip) => {
                if let Some(tray) = self.tray.upgrade() {
                    let shown = self.shown.as_ref();
                    if shown.is_none_or(|(previous, _)| *previous != glyph) {
                        tray.set_icon(crate::tray_icon::render(glyph))
                            .map_err(|e| format!("Could not update the menu bar icon: {e}"))?;
                    }
                    if shown.is_none_or(|(_, previous)| *previous != tooltip) {
                        tray.set_tooltip(&tooltip);
                    }
                    self.shown = Some((glyph, tooltip));
                }
            }
            Effect::SetAlerts(bits) => self.alerts.store(bits, Ordering::Relaxed),
            Effect::SavePriorities(priorities) => self.file.save(priorities)?,
        }
        Ok(receipt)
    }
}

impl Probe for Desktop {
    fn native_controls(&self, device: &Device) -> device_switcher_types::Controls {
        audio::native_controls(device)
    }
    fn devices(&self) -> Result<Vec<Device>, String> {
        audio::devices()
    }
    fn paired_devices(&self) -> Result<Vec<BluetoothDevice>, String> {
        audio::paired_devices()
    }
    fn lid_is_closed(&self) -> bool {
        device_switcher_display::lid_is_closed()
    }
    fn default_device_id(&self, direction: Direction) -> Option<u32> {
        if self.live {
            audio::default_device_id(direction).ok()
        } else {
            self.defaults[usize::from(direction == Direction::Output)]
        }
    }
}
