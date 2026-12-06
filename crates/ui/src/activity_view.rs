use device_switcher_core::activity::Popup;
use device_switcher_types::Direction;
use rune::{Cx, El, Transition, col, el};

use crate::view::{Palette, activity_disc, glass, label};

pub const WIDTH: f32 = 310.0;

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
