pub mod activity_view;
mod icons;
mod tray_icon;
mod view;

pub use tray_icon::render as tray_icon;
pub use view::view;

use device_switcher_core::frame::{Frame, Key, KeyInput, Mods, Motion, UiEffect};
use device_switcher_core::messages::{Msg, Report};
use device_switcher_core::picker::Root;
use rune::{Curve, Easing, Tx};

pub fn modifiers(mods: rune::Mods) -> Mods {
    Mods {
        cmd: mods.cmd,
        ctrl: mods.ctrl,
        alt: mods.alt,
        shift: mods.shift,
        logo: mods.logo,
    }
}

pub fn input(event: &rune::KeyEvent) -> KeyInput {
    let key = match event.key {
        rune::Key::Enter => Key::Enter,
        rune::Key::Left => Key::Left,
        rune::Key::Right => Key::Right,
        rune::Key::Up => Key::Up,
        rune::Key::Down => Key::Down,
        rune::Key::Escape => Key::Escape,
        rune::Key::Command(c) => Key::Command(c),
        rune::Key::Function(n) => Key::Function(n),
        _ => Key::Other,
    };
    KeyInput {
        key,
        mods: modifiers(event.mods),
    }
}

pub fn send(picker: &mut Root, tx: &mut Tx, msg: Msg) -> bool {
    let frame = Frame {
        now: tx.clock(),
        double_click_interval: picker.double_click_interval(),
        repeat: tx.key_repeat(),
        by_keys: tx.by_keys(),
        focused: tx.focused(),
        pointer: tx.press_point().is_some(),
    };
    let (handled, effects) = picker.dispatch(msg, frame);
    for effect in effects {
        match effect {
            UiEffect::Animate(motion) => {
                tx.animated();
                match motion {
                    Motion::Standard => {}
                    Motion::DeviceList => tx.motion_curve(Curve::tween(0.18, Easing::EASE_IN_OUT)),
                    Motion::Priority => tx.motion_curve(Curve::tween(0.22, Easing::EASE_IN_OUT)),
                }
            }
            UiEffect::Instant => tx.instant(),
            UiEffect::Focus(key, visible) => tx.focus(key, visible),
            UiEffect::ScrollIntoView(key) => tx.scroll_into_view(key),
            UiEffect::WakeAt(time) => tx.wake_at(time),
            UiEffect::Quit => tx.quit(),
        }
    }
    handled
}

pub fn open(picker: &mut Root, tx: &mut Tx) {
    send(picker, tx, Msg::Open(None));
}

pub trait ReportSink {
    fn report(&self, report: Report);
}
impl ReportSink for rune::AppHandle<Root> {
    fn report(&self, report: Report) {
        self.update_if(move |root, tx| send(root, tx, Msg::Report(report)));
    }
}
