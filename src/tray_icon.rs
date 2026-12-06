use rune::{Icon, TrayIcon};

use crate::audio::{Device, Direction};
use crate::device_kind::DeviceKind;
use crate::priorities::MenuBarIcon;
use crate::view::{TRAY_MARK, kind_glyph};

// Rune reports the tray rectangle in physical pixels, without its backing scale.
const CANVAS: u32 = 44;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayGlyph {
    Mark,
    Kind(DeviceKind),
}

pub fn tray_glyph(mode: MenuBarIcon, output: Option<&Device>) -> TrayGlyph {
    match (mode, output) {
        (MenuBarIcon::Output, Some(device)) => TrayGlyph::Kind(DeviceKind::of(device)),
        _ => TrayGlyph::Mark,
    }
}

pub fn tray_label(output: Option<&Device>) -> String {
    output.map_or_else(
        || crate::TITLE.into(),
        |device| format!("{} — {}", crate::TITLE, device.name),
    )
}

impl TrayGlyph {
    fn pixels(self, canvas: u32) -> Vec<u8> {
        let (icon, size) = match self {
            Self::Mark => (&TRAY_MARK, canvas),
            Self::Kind(kind) => (kind_glyph(kind, Direction::Output), (canvas * 16 + 11) / 22),
        };
        template_rgba(icon, size, canvas)
    }

    pub fn render(self) -> TrayIcon {
        TrayIcon::rgba(CANVAS, CANVAS, self.pixels(CANVAS)).template(true)
    }
}

fn template_rgba(icon: &Icon, size: u32, canvas: u32) -> Vec<u8> {
    let coverage = rune::text::icon_coverage(icon, size);
    let inset = ((canvas - size) / 2) as usize;
    let mut rgba = vec![0; (canvas * canvas * 4) as usize];
    for (y, row) in coverage.chunks_exact(size as usize).enumerate() {
        for (x, &alpha) in row.iter().enumerate() {
            rgba[4 * ((inset + y) * canvas as usize + inset + x) + 3] = alpha;
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_the_glyph_and_names_the_current_output() {
        let picker = crate::picker::Picker::preview();
        let output = picker.controlled_device(Direction::Output);
        assert_eq!(tray_glyph(MenuBarIcon::Fixed, output), TrayGlyph::Mark);
        assert_eq!(tray_glyph(MenuBarIcon::Output, None), TrayGlyph::Mark);
        assert_eq!(
            tray_glyph(MenuBarIcon::Output, output),
            TrayGlyph::Kind(DeviceKind::Earbuds)
        );
        assert_eq!(tray_label(output), "Device Switcher — AirPods Pro");
        assert_eq!(tray_label(None), "Device Switcher");
    }

    #[test]
    fn device_icon_is_an_inset_template() {
        let rgba = TrayGlyph::Kind(DeviceKind::Headphones).pixels(44);
        assert_eq!(rgba.len(), 44 * 44 * 4);
        let (pixels, _) = rgba.as_chunks::<4>();
        assert!(pixels.iter().any(|p| p[3] == 255));
        for (i, pixel) in pixels.iter().enumerate() {
            assert_eq!(&pixel[..3], &[0, 0, 0]);
            if !(6..38).contains(&(i % 44)) || !(6..38).contains(&(i / 44)) {
                assert_eq!(pixel[3], 0);
            }
        }
    }

    #[test]
    fn fixed_mark_matches_the_original_bitmap() {
        let pixels = TrayGlyph::Mark.pixels(32);
        for y in 0..32 {
            for x in 0..32 {
                let filled = [8, 16, 24, 16, 8].into_iter().enumerate().any(|(i, h)| {
                    (3 + 5 * i..6 + 5 * i).contains(&x) && ((32 - h) / 2..(32 + h) / 2).contains(&y)
                });
                assert_eq!(pixels[(32 * y + x) * 4 + 3], if filled { 255 } else { 0 });
            }
        }
    }

    #[test]
    fn every_device_kind_has_a_visible_glyph() {
        use DeviceKind::*;
        for kind in [
            BuiltIn, Earbuds, Headphones, Virtual, Display, Phone, Camera, Other,
        ] {
            assert!(
                TrayGlyph::Kind(kind)
                    .pixels(44)
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[3] != 0),
                "{kind:?}"
            );
        }
    }
}
