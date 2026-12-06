use device_switcher_types::{ActiveRoute, Direction};

pub const MIC_ALERT: u8 = 1;
pub const OUTPUT_ALERT: u8 = 2;
pub const STEREO_HFP: u8 = 8;

#[derive(Default)]
pub struct Popup {
    pub activity: Activity,
    pub panel_opacity: crate::priorities::PanelOpacity,
    pub sequence: u64,
}

#[derive(Default)]
pub struct Activity {
    pub input: String,
    pub output: String,
}

impl Popup {
    pub fn preview() -> Self {
        Self {
            activity: Activity {
                input: "USB Audio Interface".to_owned(),
                ..Activity::default()
            },
            ..Self::default()
        }
    }
}

impl Activity {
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
        }
    }
}

pub fn activity_change(previous: &[ActiveRoute], current: &[ActiveRoute]) -> Option<Activity> {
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
    let mut popup = Activity::new(current);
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
