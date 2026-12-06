use std::ffi::c_void;
use std::ptr;

use rune::{Align, AppHandle, Display, DisplayTarget, OverlayPlacement, ScreenEdge, Tray};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ClickPoint {
    x: f64,
    y: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreate(source: *const c_void) -> *const c_void;
    pub(crate) fn CGEventGetLocation(event: *const c_void) -> ClickPoint;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(value: *const c_void);
}

pub fn click_point() -> Option<ClickPoint> {
    let event = unsafe { CGEventCreate(ptr::null()) };
    if event.is_null() {
        return None;
    }
    let point = unsafe { CGEventGetLocation(event) };
    unsafe { CFRelease(event) };
    Some(point)
}

pub fn place<T: 'static>(
    window: &AppHandle<T>,
    tray: Option<&Tray>,
    window_width: f32,
    click: Option<ClickPoint>,
) -> Option<f32> {
    let displays = rune::displays();
    if let Some([x, y, width, height]) = tray.and_then(Tray::rect) {
        let centre = x + width / 2;
        if let Some(display) = displays.iter().find(|display| {
            let (left, top) = display.position;
            (left..left + display.size.0 as i32).contains(&centre)
                && (top..top + display.size.1 as i32).contains(&(y + height / 2))
                && click.is_none_or(|point| {
                    let px = (point.x * display.scale).round() as i32;
                    let py = (point.y * display.scale).round() as i32;
                    (x - 2..x + width + 2).contains(&px) && (y - 2..y + height + 2).contains(&py)
                })
        }) {
            let position = below(display, centre, y + height, window_width);
            window.set_position(position);
            return Some(available_height(display, position.1));
        }
    }
    if let Some(click) = click
        && let Some(display) = displays.iter().find(|display| {
            let [x, y, width, height] = display.native_bounds();
            (x..x + width).contains(&click.x) && (y..y + height).contains(&click.y)
        })
    {
        let centre = (click.x * display.scale).round() as i32;
        let y = display.work_area().0.1;
        let position = below(display, centre, y, window_width);
        window.set_position(position);
        return Some(available_height(display, position.1));
    }
    window.place(
        DisplayTarget::Primary,
        OverlayPlacement::Edge {
            edge: ScreenEdge::Top,
            margin: 34.0,
            align: Align::End,
            inset: 14.0,
        },
    );
    displays
        .iter()
        .find(|display| display.primary)
        .map(|display| {
            let top = display.work_area().0.1 + (34.0 * display.scale).round() as i32;
            available_height(display, top)
        })
}

fn available_height(display: &Display, top: i32) -> f32 {
    let ((_, work_top), (_, work_height)) = display.work_area();
    (f64::from(work_top + work_height as i32 - top) / display.scale - 8.0).max(100.0) as f32
}

fn below(display: &Display, centre: i32, bottom: i32, window_width: f32) -> (i32, i32) {
    let ((left, top), (available, _)) = display.work_area();
    let width = (f64::from(window_width) * display.scale).round() as i32;
    let right = (left + available as i32 - width).max(left);
    (
        (centre - width / 2).clamp(left, right),
        top.max(bottom) + (6.0 * display.scale).round() as i32,
    )
}
