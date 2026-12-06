use device_switcher_core::activity::Popup;
use device_switcher_types::Direction;
use rune::{Cx, El, Transition, col, el};

use crate::view::{Palette, activity_disc, glass, label};

pub const WIDTH: f32 = 310.0;

pub fn view(popup: &Popup, cx: &mut Cx<Popup>) -> El {
    let palette = Palette::new(cx, None, popup.panel_opacity);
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
        ("Microphone in use", &popup.activity.input, Direction::Input),
        (
            "Audio output in use",
            &popup.activity.output,
            Direction::Output,
        ),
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

#[cfg(test)]
mod tests {
    use super::*;
    use device_switcher_core::priorities::PanelOpacity;

    #[test]
    fn activity_frost_follows_the_setting_and_accessibility_preferences() {
        for (opacity, contrast, reduce_transparency, expected) in [
            (45, false, false, 0.45),
            (45, true, false, 0.60),
            (95, true, false, 1.0),
            (45, false, true, 1.0),
        ] {
            let popup = Popup {
                panel_opacity: PanelOpacity::from_percent(opacity, true),
                ..Popup::preview()
            };
            let mut runtime =
                rune::Runtime::new(popup, view, (WIDTH, 59.0), rune::Env::new(true, 1.0));
            runtime.set_system_increased_contrast(contrast);
            runtime.set_system_reduced_transparency(reduce_transparency);
            runtime.frame(0.0);
            let frost = runtime
                .elements()
                .into_iter()
                .find(|el| el.key.as_deref() == Some("frost"))
                .unwrap();
            assert!((frost.fill.a - expected).abs() < f32::EPSILON);
        }
    }
}
