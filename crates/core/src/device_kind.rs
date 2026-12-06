use device_switcher_types::Device;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeviceKind {
    BuiltIn,
    Earbuds,
    Headphones,
    Virtual,
    Display,
    Phone,
    Camera,
    Other,
}

impl DeviceKind {
    pub fn of(device: &Device) -> Self {
        let name = device.name.to_ascii_lowercase();
        let mentions = |terms: &[&str]| terms.iter().any(|term| name.contains(term));
        if device.built_in {
            Self::BuiltIn
        } else if name.contains("airpods max") {
            Self::Headphones
        } else if mentions(&["airpods", "buds"]) {
            Self::Earbuds
        } else if device.bluetooth || name.contains("beats") {
            Self::Headphones
        } else if mentions(&["blackhole", "virtual", "aggregate"]) {
            Self::Virtual
        } else if mentions(&["display", "hdmi", "dell", "monitor"]) {
            Self::Display
        } else if mentions(&["iphone", "iphn", "continuity"]) {
            Self::Phone
        } else if mentions(&["webcam", "camera", "c922"]) {
            Self::Camera
        } else {
            Self::Other
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use device_switcher_types::Direction;

    #[test]
    fn classifies_device_metadata() {
        use DeviceKind::*;
        for (name, bluetooth, supports_stereo_hfp, built_in, expected) in [
            ("AirPods Pro", true, true, false, Earbuds),
            ("Ryo's AirPods", false, false, false, Earbuds),
            ("AirPods Max", true, true, false, Headphones),
            ("Beats Studio Pro", true, true, false, Headphones),
            ("Galaxy Buds2", true, false, false, Earbuds),
            ("WH-1000XM5", true, true, false, Headphones),
            ("MacBook Pro Speakers", false, false, true, BuiltIn),
            ("Studio Display", false, false, false, Display),
            ("DELL U2723QE", false, false, false, Display),
            ("LG HDR 4K (HDMI)", false, false, false, Display),
            ("BlackHole 2ch", false, false, false, Virtual),
            ("Continuity microphone", false, false, false, Phone),
            ("C922", false, false, false, Camera),
            ("USB Audio Interface", false, false, false, Other),
        ] {
            let device = Device {
                id: 1,
                uid: name.into(),
                name: name.into(),
                direction: Direction::Output,
                active: true,
                available: true,
                can_be_default: true,
                bluetooth,
                built_in,
                supports_stereo_hfp,
            };
            assert_eq!(DeviceKind::of(&device), expected, "{name}");
        }
    }
}
