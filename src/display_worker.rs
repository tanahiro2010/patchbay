use device_switcher_display as display;
use rune::AppHandle;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use device_switcher_core::{displays::Write, messages::Report, picker::Root};
use device_switcher_ui::ReportSink;

pub fn start(handle: AppHandle<Root>, session: u64) -> Sender<Write> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut refresh = true;
        loop {
            if refresh {
                let devices = display::displays();
                let screens = display::screens(&devices)
                    .into_iter()
                    .map(|screen| {
                        let modes = display::screen_modes(screen.id).unwrap_or_default();
                        (screen, modes)
                    })
                    .collect();
                let levels = devices
                    .into_iter()
                    .filter_map(|device| display::brightness(&device).map(|level| (device, level)))
                    .collect();
                handle.report(Report::DisplaysUpdated {
                    session,
                    levels,
                    screens,
                });
                refresh = false;
            }

            match receiver.recv_timeout(Duration::from_secs(1)) {
                Ok(Write::Brightness(device, level)) => {
                    let result = display::set_brightness(&device, level);
                    handle.report(Report::BrightnessWritten {
                        session,
                        uuid: device.uuid,
                        result,
                    });
                }
                Ok(Write::Mode {
                    id,
                    uuid,
                    name,
                    resolution,
                }) => {
                    let result = display::set_screen_mode(id, &uuid, resolution);
                    handle.report(Report::ModeWritten {
                        session,
                        uuid,
                        name,
                        result,
                    });
                    refresh = true;
                }
                Err(RecvTimeoutError::Timeout) => refresh = true,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    });
    sender
}
