use objc2_service_management::{SMAppService, SMAppServiceStatus};
use patchbay_audio as audio;
use patchbay_core::activity::Popup;
use patchbay_core::displays::{DisplayEffect, Write};
use patchbay_core::effects::{AudioEffect, AudioReply, LoginItemStatus, MediaKeys, Platform, Probe};
use patchbay_core::media_keys::{KeyAccess, TAP_ERROR};
use patchbay_core::update::{UpdateEffect, Updates};
use patchbay_core::{
    effects::{Receipt, SystemEffect, Window},
    picker::{Root, WIDTH},
};
use patchbay_core::{priorities::PriorityFile, tray::TrayGlyph};
use patchbay_types::{BluetoothDevice, Device, Direction};
use rune::{AppHandle, Tray};
use std::sync::{
    Arc, Weak,
    atomic::{AtomicU8, Ordering},
};
use std::sync::{OnceLock, mpsc::Sender};

mod audio_worker;
use audio_worker::AudioControls;

pub struct MacPlatform {
    audio: AudioControls,
    handle: AppHandle<Root>,
    popup: AppHandle<Popup>,
    services: Arc<Services>,
    sender: Option<Sender<Write>>,
    shown: Option<(TrayGlyph, String)>,
    alerts: Arc<AtomicU8>,
    file: PriorityFile,
}

#[derive(Default)]
pub struct Services {
    pub tray: OnceLock<Weak<Tray>>,
    pub keys: OnceLock<crate::media_keys::Handle>,
    pub updater: OnceLock<crate::update::Updater>,
}

impl MacPlatform {
    pub fn new(
        handle: AppHandle<Root>,
        popup: AppHandle<Popup>,
        services: Arc<Services>,
        alerts: Arc<AtomicU8>,
        file: PriorityFile,
    ) -> Self {
        Self {
            audio: AudioControls::default(),
            handle,
            popup,
            services,
            alerts,
            file,
            shown: None,
            sender: None,
        }
    }
}
impl Platform for MacPlatform {
    fn preferences(&self) -> &PriorityFile {
        &self.file
    }
    fn has_media_keys(&self) -> bool {
        self.services.keys.get().is_some()
    }
    fn audio_effect(&mut self, e: AudioEffect) -> AudioReply {
        self.apply_audio_effect(e)
    }
    fn display_effect(&mut self, e: DisplayEffect) -> Result<(), Write> {
        match e {
            DisplayEffect::Start(session) => {
                self.sender = Some(crate::display_worker::start(self.handle.clone(), session))
            }
            DisplayEffect::Stop => self.sender = None,
            DisplayEffect::Write(write) => match &self.sender {
                Some(sender) => sender.send(write).map_err(|error| error.0)?,
                None => return Err(write),
            },
        }
        Ok(())
    }

    fn perform(&mut self, effect: SystemEffect<'_>) -> Result<Receipt, String> {
        let mut receipt = Receipt::default();
        match effect {
            SystemEffect::SetOpenAtLogin(on) => {
                let service = unsafe { SMAppService::mainAppService() };
                if on {
                    unsafe { service.registerAndReturnError() }
                        .map_err(|error| format!("Could not enable Open at login: {error}"))?;
                } else {
                    unsafe { service.unregisterAndReturnError() }
                        .map_err(|error| format!("Could not disable Open at login: {error}"))?;
                }
            }
            SystemEffect::OpenLoginItemsSettings => unsafe { SMAppService::openSystemSettingsLoginItems() },
            SystemEffect::SelectDefault(device) => {
                audio::select(device)?;
                receipt.close_after_selection = true;
            }
            SystemEffect::Bluetooth { address, request, .. } => {
                crate::audio_worker::bluetooth(self.handle.clone(), address, request)
            }
            SystemEffect::MediaKeys(command) => match command {
                MediaKeys::SetWanted { on, prompt } => {
                    let sent = self
                        .services
                        .keys
                        .get()
                        .is_some_and(|keys| keys.set_wanted(on, prompt));
                    receipt.access = Some(if on && !sent {
                        KeyAccess::Failed(TAP_ERROR.into())
                    } else {
                        KeyAccess::Off
                    });
                }
                MediaKeys::Allow(_) => {
                    if !self
                        .services
                        .keys
                        .get()
                        .is_some_and(crate::media_keys::Handle::allow)
                    {
                        receipt.access =
                            Some(KeyAccess::Failed("Could not open Accessibility settings".into()));
                    }
                }
                MediaKeys::Recheck => {
                    if let Some(keys) = self.services.keys.get() {
                        keys.recheck_trust();
                    }
                }
            },
            SystemEffect::Window(window) => {
                receipt.height = window_effect(
                    &self.handle,
                    self.services.tray.get().and_then(Weak::upgrade).as_deref(),
                    window,
                );
            }
            SystemEffect::SetTray(glyph, tooltip) => {
                if let Some(tray) = self.services.tray.get().and_then(Weak::upgrade) {
                    let shown = self.shown.as_ref();
                    if shown.is_none_or(|(previous, _)| *previous != glyph) {
                        tray.set_icon(patchbay_ui::tray_icon(glyph))
                            .map_err(|e| format!("Could not update the menu bar icon: {e}"))?;
                    }
                    if shown.is_none_or(|(_, previous)| *previous != tooltip) {
                        tray.set_tooltip(&tooltip);
                    }
                    self.shown = Some((glyph, tooltip));
                }
            }
            SystemEffect::SetAlerts(bits) => self.alerts.store(bits, Ordering::Relaxed),
            SystemEffect::SetPanelOpacity(opacity) => {
                self.popup.update(move |popup, _| popup.panel_opacity = opacity);
            }
            SystemEffect::SavePriorities(priorities) => self.file.save(priorities)?,
            SystemEffect::Update(effect) => {
                if let Some(updater) = self.services.updater.get() {
                    match effect {
                        UpdateEffect::SetEnabled(on) => updater.set_enabled(on),
                        UpdateEffect::Check => updater.check_now(),
                        UpdateEffect::OpenDownload => updater.open_download(),
                        UpdateEffect::Install => {
                            if updater.install_staged()? {
                                self.handle.relaunch();
                            }
                        }
                    }
                }
            }
        }
        Ok(receipt)
    }
}

impl Probe for MacPlatform {
    fn login_item_status(&self) -> LoginItemStatus {
        match unsafe { SMAppService::mainAppService().status() } {
            SMAppServiceStatus::Enabled => LoginItemStatus::Enabled,
            SMAppServiceStatus::RequiresApproval => LoginItemStatus::RequiresApproval,
            _ => LoginItemStatus::NotRegistered,
        }
    }
    fn native_controls(&self, device: &Device) -> patchbay_types::Controls {
        audio::native_controls(device)
    }
    fn devices(&self) -> Option<Result<Vec<Device>, String>> {
        Some(audio::devices())
    }
    fn paired_devices(&self) -> Option<Vec<BluetoothDevice>> {
        audio::paired_devices().ok()
    }
    fn lid_is_closed(&self) -> Option<bool> {
        Some(patchbay_display::lid_is_closed())
    }
    fn default_device_id(&self, direction: Direction) -> Option<u32> {
        audio::default_device_id(direction).ok()
    }
    fn updates(&self) -> Option<Updates> {
        self.services
            .updater
            .get()
            .and_then(crate::update::Updater::updates)
    }
}

pub fn window_effect(handle: &AppHandle<Root>, tray: Option<&Tray>, window: Window) -> Option<f32> {
    match window {
        Window::Open(click) => {
            let height = crate::tray_anchor::place(handle, tray, WIDTH, click);
            handle.open();
            height
        }
        Window::Reposition => crate::tray_anchor::place(handle, tray, WIDTH, None),
        Window::Hide => {
            handle.hide();
            None
        }
    }
}
