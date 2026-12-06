use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

pub mod modes;
mod remembered_audio;

use remembered_audio::RememberedAudio;

const BUILTIN_PREFIX: &str = "builtin:";
static DDC_COMMAND: Mutex<()> = Mutex::new(());
static MAXIMA: LazyLock<Mutex<Maxima>> = LazyLock::new(|| Mutex::new(Maxima::default()));
static AUDIO_LEVELS: LazyLock<Mutex<RememberedAudio>> = LazyLock::new(Mutex::default);
static WRITE_GENERATION: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Control<T> {
    #[default]
    Unavailable,
    Unknown,
    Known(T),
}

impl<T> Control<T> {
    pub fn available(value: Option<T>) -> Self {
        value.map_or(Self::Unknown, Self::Known)
    }

    pub fn is_available(&self) -> bool {
        !matches!(self, Self::Unavailable)
    }

    pub fn value(self) -> Option<T> {
        match self {
            Self::Known(value) => Some(value),
            Self::Unknown | Self::Unavailable => None,
        }
    }
}

pub fn load_audio_levels(path: PathBuf) {
    if let Ok(mut levels) = AUDIO_LEVELS.lock() {
        *levels = RememberedAudio::load(path);
    }
}

#[derive(Default)]
struct Maxima(HashMap<(String, &'static str), i32>);

impl Maxima {
    fn with_level<T>(
        &mut self,
        display: &Display,
        control: &'static str,
        operation: impl FnOnce(&mut Option<i32>) -> Result<T, String>,
    ) -> Result<T, String> {
        let key = (display.uuid.to_ascii_uppercase(), control);
        let mut maximum = self.0.get(&key).copied();
        let result = operation(&mut maximum);
        if let Some(maximum) = maximum.filter(|_| result.is_ok()) {
            self.0.insert(key, maximum);
        } else {
            self.0.remove(&key);
        }
        result
    }
}

pub fn write_generation() -> u64 {
    WRITE_GENERATION.load(Ordering::Acquire)
}

fn record_write<T>(result: Result<T, String>) -> Result<T, String> {
    if result.is_ok() {
        WRITE_GENERATION.fetch_add(1, Ordering::Release);
    }
    result
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Display {
    pub uuid: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    pub id: u32,
    pub uuid: String,
    pub name: String,
    pub builtin: bool,
}

impl Screen {
    pub fn owns(&self, display: &Display) -> bool {
        self.uuid.eq_ignore_ascii_case(&display.uuid)
            || display.uuid == format!("{BUILTIN_PREFIX}{}", self.id)
    }
}

pub fn screens(_displays: &[Display]) -> Vec<Screen> {
    #[cfg(target_os = "macos")]
    return builtin::screens(_displays);
    #[cfg(not(target_os = "macos"))]
    return Vec::new();
}

#[cfg(any(target_os = "macos", test))]
fn disambiguate_screen_names(screens: &mut [Screen]) {
    screens.sort_unstable_by(|a, b| (&a.uuid, a.id).cmp(&(&b.uuid, b.id)));

    let mut used = screens
        .iter()
        .map(|screen| screen.name.clone())
        .collect::<HashSet<_>>();
    let mut seen = HashSet::new();
    for screen in screens {
        if seen.insert(screen.name.clone()) {
            continue;
        }
        for suffix in 2.. {
            let name = format!("{} {suffix}", screen.name);
            if used.insert(name.clone()) {
                screen.name = name;
                break;
            }
        }
    }
}

pub fn screen_modes(_id: u32) -> Result<modes::ModeList, String> {
    #[cfg(target_os = "macos")]
    return builtin::screen_modes(_id);
    #[cfg(not(target_os = "macos"))]
    return Err("Resolution switching needs macOS".to_owned());
}

pub fn set_screen_mode(
    _id: u32,
    _uuid: &str,
    _resolution: modes::Resolution,
) -> Result<modes::ModeTarget, String> {
    #[cfg(target_os = "macos")]
    return builtin::set_screen_mode(_id, _uuid, _resolution);
    #[cfg(not(target_os = "macos"))]
    return Err("Resolution switching needs macOS".to_owned());
}

#[cfg(any(target_os = "macos", test))]
fn cg_error(code: i32) -> String {
    match code {
        1001 => "macOS rejected that resolution".to_owned(),
        1004 => "Display is busy (full screen or captured)".to_owned(),
        _ => format!("Couldn't change resolution (CoreGraphics error {code})"),
    }
}

pub fn displays() -> Vec<Display> {
    let mut displays = try_displays().unwrap_or_default();
    displays.extend(active_builtin_displays());
    displays
}

pub fn lid_is_closed() -> bool {
    #[cfg(target_os = "macos")]
    return builtin::lid_is_closed();
    #[cfg(not(target_os = "macos"))]
    return false;
}

#[cfg(target_os = "macos")]
pub use builtin::{DisplayWatcher, LidWatcher, main_display_id};

#[cfg(target_os = "macos")]
pub fn ddc_display_ids() -> Vec<(u32, Display)> {
    let Ok((output, builtin_uuids)) = external_display_listing() else {
        return Vec::new();
    };
    let displays = output
        .lines()
        .filter_map(parse_display_line)
        .filter(|display| !builtin_uuids.contains(&display.uuid.to_ascii_uppercase()))
        .collect::<Vec<_>>();
    join_ddc(&builtin::ddc_candidates(), &displays)
}

#[cfg(any(target_os = "macos", test))]
fn join_ddc(ids: &[(u32, String)], displays: &[Display]) -> Vec<(u32, Display)> {
    ids.iter()
        .filter(|(id, uuid)| {
            ids.iter()
                .filter(|(other, candidate)| id == other || uuid.eq_ignore_ascii_case(candidate))
                .count()
                == 1
        })
        .filter_map(|(id, uuid)| {
            let mut matches = displays
                .iter()
                .filter(|display| display.uuid.eq_ignore_ascii_case(uuid));
            let display = matches.next()?;
            matches.next().is_none().then(|| (*id, display.clone()))
        })
        .collect()
}

pub fn display_for_audio(name: &str) -> Option<Display> {
    let displays = try_displays().ok()?;
    match_audio_display(&displays, name).cloned()
}

fn match_audio_display<'a>(displays: &'a [Display], audio_name: &str) -> Option<&'a Display> {
    let audio_name = audio_name.trim();
    let name = audio_name
        .strip_suffix(" (HDMI)")
        .or_else(|| audio_name.strip_suffix(" (DisplayPort)"))
        .unwrap_or(audio_name);
    let mut matches = displays.iter().filter(|display| {
        display.name.eq_ignore_ascii_case(audio_name) || display.name.eq_ignore_ascii_case(name)
    });
    let display = matches.next()?;
    matches.next().is_none().then_some(display)
}

pub fn brightness(display: &Display) -> Option<f32> {
    if let Some(id) = builtin_id(display) {
        return builtin_brightness(id);
    }
    control_level(display, "luminance")
}

pub fn set_brightness(display: &Display, value: f32) -> Result<(), String> {
    if let Some(id) = builtin_id(display) {
        if !value.is_finite() || !(0.0..=1.0).contains(&value) {
            return Err("Display level must be between 0 and 1".to_owned());
        }
        return record_write(set_builtin_brightness(id, value));
    }
    set_level(display, "luminance", value).map(|_| ())
}

pub fn volume(display: &Display) -> Control<f32> {
    let Ok(mut levels) = AUDIO_LEVELS.lock() else {
        return Control::Unavailable;
    };
    let Ok(mut maxima) = MAXIMA.lock() else {
        return Control::Unavailable;
    };
    read_volume(display, &mut maxima, &mut levels, run)
}

pub fn set_volume(display: &Display, value: f32) -> Result<(), String> {
    if builtin_id(display).is_some() {
        return Err("The built-in display does not support audio volume".to_owned());
    }
    let mut levels = AUDIO_LEVELS.lock().map_err(|_| unavailable())?;
    let value = set_level(display, "volume", value)?;
    levels.level(&display.uuid, Some(value), |levels| &mut levels.volume);
    Ok(())
}

pub fn muted(display: &Display) -> Control<bool> {
    if builtin_id(display).is_some() {
        return Control::Unavailable;
    }
    let Ok(mut levels) = AUDIO_LEVELS.lock() else {
        return Control::Unavailable;
    };
    let Ok(display) = resolve_display(display) else {
        return Control::Unavailable;
    };
    read_mute(&display, &mut levels, run)
}

fn read_mute(
    display: &Display,
    levels: &mut RememberedAudio,
    command: impl FnOnce(&[&str]) -> Result<String, String>,
) -> Control<bool> {
    let Ok(output) = command(&["display", &display.uuid, "get", "mute"]) else {
        return Control::Unavailable;
    };
    if let Some(muted) = parse_mute(&output) {
        levels.record_mute_reading(&display.uuid, muted);
    }
    levels.mute(&display.uuid)
}

pub fn set_muted(display: &Display, muted: bool) -> Result<(), String> {
    if builtin_id(display).is_some() {
        return Err("The built-in display does not support audio mute".to_owned());
    }
    let mut levels = AUDIO_LEVELS.lock().map_err(|_| unavailable())?;
    let display = resolve_display(display)?;
    record_write(write_mute(&display, &mut levels, muted, run))
}

fn write_mute(
    display: &Display,
    levels: &mut RememberedAudio,
    muted: bool,
    command: impl FnOnce(&[&str]) -> Result<String, String>,
) -> Result<(), String> {
    if !levels.mute(&display.uuid).is_available() {
        return Err("Display mute support has not been confirmed".to_owned());
    }
    command(&[
        "display",
        &display.uuid,
        "set",
        "mute",
        if muted { "on" } else { "off" },
    ])?;
    levels.level(&display.uuid, Some(muted), |levels| &mut levels.muted);
    Ok(())
}

fn read_volume(
    display: &Display,
    maxima: &mut Maxima,
    levels: &mut RememberedAudio,
    command: impl Fn(&[&str]) -> Result<String, String>,
) -> Control<f32> {
    if !is_uuid(&display.uuid) {
        return Control::Unavailable;
    }
    maxima
        .with_level(display, "volume", |maximum| {
            let current = command(&["display", &display.uuid, "get", "volume"]);
            if current.is_err() {
                *maximum = None;
            }
            let maximum = control_maximum(display, "volume", maximum, command)?;
            let value = current
                .ok()
                .and_then(|output| parse_integer(&output))
                .and_then(|current| normalize(current, maximum));
            Ok(Control::available(levels.level(
                &display.uuid,
                value,
                |levels| &mut levels.volume,
            )))
        })
        .unwrap_or_default()
}

fn control_level(display: &Display, control: &'static str) -> Option<f32> {
    if !is_uuid(&display.uuid) {
        return None;
    }
    MAXIMA
        .lock()
        .ok()?
        .with_level(display, control, |maximum| {
            let current = run(&["display", &display.uuid, "get", control])
                .and_then(|output| parse_integer(&output).ok_or_else(|| invalid_number(control)))?;
            normalize(current, control_maximum(display, control, maximum, run)?)
                .ok_or_else(|| invalid_number(control))
        })
        .ok()
}

fn set_level(display: &Display, control: &'static str, value: f32) -> Result<f32, String> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err("Display level must be between 0 and 1".to_owned());
    }
    MAXIMA
        .lock()
        .map_err(|_| unavailable())?
        .with_level(display, control, |maximum| {
            let display = resolve_display(display)?;
            record_write(write_level(&display, control, maximum, value, run))
        })
}

fn write_level(
    display: &Display,
    control: &str,
    cached: &mut Option<i32>,
    value: f32,
    command: impl Fn(&[&str]) -> Result<String, String>,
) -> Result<f32, String> {
    let maximum = control_maximum(display, control, cached, &command)?;
    let raw = (value * maximum as f32).round() as i32;
    command(&["display", &display.uuid, "set", control, &raw.to_string()])?;
    Ok(raw as f32 / maximum as f32)
}

fn control_maximum(
    display: &Display,
    control: &str,
    cached: &mut Option<i32>,
    command: impl FnOnce(&[&str]) -> Result<String, String>,
) -> Result<i32, String> {
    if let Some(maximum) = *cached {
        return Ok(maximum);
    }
    let maximum = command(&["display", &display.uuid, "max", control])
        .and_then(|output| parse_integer(&output).ok_or_else(|| invalid_number(control)))?;
    if maximum <= 0 {
        return Err(format!("Display returned an invalid maximum for {control}"));
    }
    *cached = Some(maximum);
    Ok(maximum)
}

fn try_displays() -> Result<Vec<Display>, String> {
    let (output, builtin_uuids) = external_display_listing()?;
    Ok(parse_external_displays(&output, builtin_uuids))
}

fn external_display_listing() -> Result<(String, HashSet<String>), String> {
    let output = run(&["display", "list"])?;
    #[cfg(target_os = "macos")]
    let builtin_uuids = builtin::online_builtin_ids()
        .into_iter()
        .filter_map(builtin::display_uuid)
        .collect();
    #[cfg(not(target_os = "macos"))]
    let builtin_uuids = HashSet::new();
    Ok((output, builtin_uuids))
}

fn resolve_display(display: &Display) -> Result<Display, String> {
    if let Some(id) = builtin_id(display) {
        return active_builtin_displays()
            .into_iter()
            .find(|candidate| candidate.uuid == display.uuid && candidate.name == display.name)
            .ok_or_else(|| format!("Display {} is no longer available", id));
    }
    let displays = try_displays()?;
    matching_display(&displays, display).cloned()
}

fn matching_display<'a>(
    displays: &'a [Display],
    requested: &Display,
) -> Result<&'a Display, String> {
    displays
        .iter()
        .find(|candidate| {
            candidate.uuid.eq_ignore_ascii_case(&requested.uuid) && candidate.name == requested.name
        })
        .ok_or_else(|| format!("Display {} is no longer available", requested.name))
}

fn builtin_id(display: &Display) -> Option<u32> {
    display
        .uuid
        .strip_prefix(BUILTIN_PREFIX)?
        .parse::<u32>()
        .ok()
}

#[cfg(target_os = "macos")]
fn active_builtin_displays() -> Vec<Display> {
    builtin::active_display_ids()
        .into_iter()
        .map(|id| Display {
            uuid: format!("{BUILTIN_PREFIX}{id}"),
            name: builtin::display_name(id),
        })
        .collect()
}

#[cfg(not(target_os = "macos"))]
fn active_builtin_displays() -> Vec<Display> {
    Vec::new()
}

#[cfg(target_os = "macos")]
fn builtin_brightness(id: u32) -> Option<f32> {
    builtin::brightness(id)
}

#[cfg(not(target_os = "macos"))]
fn builtin_brightness(_id: u32) -> Option<f32> {
    None
}

#[cfg(target_os = "macos")]
fn set_builtin_brightness(id: u32, value: f32) -> Result<(), String> {
    builtin::set_brightness(id, value)
}

#[cfg(not(target_os = "macos"))]
fn set_builtin_brightness(_id: u32, _value: f32) -> Result<(), String> {
    Err("Built-in display brightness is available on macOS only".to_owned())
}

fn parse_external_displays(output: &str, mut seen: HashSet<String>) -> Vec<Display> {
    output
        .lines()
        .filter_map(parse_display_line)
        .filter(|display| seen.insert(display.uuid.to_ascii_uppercase()))
        .collect()
}

fn parse_display_line(line: &str) -> Option<Display> {
    let line = line.trim();
    let close_index = line.find(']')?;
    if !line.starts_with('[') || !line[1..close_index].parse::<u8>().is_ok() {
        return None;
    }
    let entry = line[close_index + 1..].trim();
    let entry = entry.strip_suffix(')')?;
    let separator = entry.rfind(" (")?;
    let name = entry[..separator].trim();
    let uuid = entry[separator + 2..].trim();
    if name.is_empty() || name == "(null)" || !is_uuid(uuid) {
        return None;
    }
    Some(Display {
        uuid: uuid.to_owned(),
        name: name.to_owned(),
    })
}

fn is_uuid(value: &str) -> bool {
    let parts = value.split('-').collect::<Vec<_>>();
    parts.len() == 5
        && [8, 4, 4, 4, 12]
            .into_iter()
            .zip(parts)
            .all(|(length, part)| {
                part.len() == length && part.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
}

fn parse_integer(output: &str) -> Option<i32> {
    output.trim().parse().ok()
}

fn normalize(current: i32, maximum: i32) -> Option<f32> {
    (maximum > 0 && current >= 0 && current <= maximum).then(|| current as f32 / maximum as f32)
}

fn parse_mute(output: &str) -> Option<bool> {
    match output.trim() {
        "1" | "on" => Some(true),
        "2" | "off" => Some(false),
        _ => None,
    }
}

fn invalid_number(control: &str) -> String {
    format!("Display returned an invalid value for {control}")
}

fn unavailable() -> String {
    "Display control is unavailable".to_owned()
}

fn run(args: &[&str]) -> Result<String, String> {
    let executable =
        executable().ok_or_else(|| "The packaged m1ddc helper is unavailable".to_owned())?;
    let _guard = DDC_COMMAND.lock().map_err(|_| unavailable())?;
    let output = Command::new(executable)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|_| "Could not run the packaged m1ddc helper".to_owned())?;
    if !output.status.success() {
        return Err("m1ddc could not complete the display command".to_owned());
    }
    String::from_utf8(output.stdout).map_err(|_| "m1ddc returned invalid output".to_owned())
}

fn executable() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(path) = option_env!("DEVICE_SWITCHER_M1DDC") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }

    let executable = std::env::current_exe().ok()?;
    let contents = executable.parent()?.parent()?;
    let helper = contents.join("Helpers/m1ddc");
    helper.is_file().then_some(helper)
}

#[cfg(target_os = "macos")]
mod builtin {
    use std::collections::HashMap;
    use std::ffi::{CStr, c_char, c_void};
    use std::ptr;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, LazyLock, Mutex, OnceLock};

    use super::modes::{self, ModeInfo, ModeList, ModeTarget, Resolution};
    use super::{Display, Screen, cg_error, disambiguate_screen_names};

    type DisplayId = u32;
    type CGDisplayModeRef = *const c_void;
    type CGDisplayConfigRef = *mut c_void;
    type CfArrayRef = *const c_void;
    type CfIndex = isize;
    type CfStringRef = *const c_void;
    type CfDictionaryRef = *const c_void;
    type GetBrightness = unsafe extern "C" fn(DisplayId, *mut f32) -> i32;
    type SetBrightness = unsafe extern "C" fn(DisplayId, f32) -> i32;
    type CanChangeBrightness = unsafe extern "C" fn(DisplayId) -> bool;
    type ReconfigurationCallback = unsafe extern "C" fn(DisplayId, u32, *mut c_void);

    const MAX_DISPLAYS: u32 = 32;
    const RTLD_LAZY: i32 = 1;
    const UTF8_ENCODING: u32 = 0x0800_0100;
    const CONFIGURE_PERMANENTLY: u32 = 2;
    // kIOPMMessageClamshellStateChange, from IOKit/pwr_mgt/IOPM.h.
    const CLAMSHELL_STATE_CHANGED: u32 = (0x38 << 26) | (13 << 14) | 0x100;

    type InterestCallback = unsafe extern "C" fn(*mut c_void, u32, u32, *mut c_void);

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGGetOnlineDisplayList(
            max_display_count: u32,
            active_displays: *mut DisplayId,
            display_count: *mut u32,
        ) -> i32;
        fn CGDisplayIsBuiltin(display: DisplayId) -> i32;
        fn CGDisplayIsActive(display: DisplayId) -> i32;
        fn CGDisplayIsInMirrorSet(display: DisplayId) -> u32;
        fn CGDisplayMirrorsDisplay(display: DisplayId) -> DisplayId;
        fn CGDisplayIOServicePort(display: DisplayId) -> u32;
        fn CGMainDisplayID() -> DisplayId;
        static kCGDisplayShowDuplicateLowResolutionModes: CfStringRef;
        fn CGDisplayCopyAllDisplayModes(display: DisplayId, options: CfDictionaryRef)
        -> CfArrayRef;
        fn CGDisplayCopyDisplayMode(display: DisplayId) -> CGDisplayModeRef;
        fn CGDisplayModeGetWidth(mode: CGDisplayModeRef) -> usize;
        fn CGDisplayModeGetHeight(mode: CGDisplayModeRef) -> usize;
        fn CGDisplayModeGetPixelWidth(mode: CGDisplayModeRef) -> usize;
        fn CGDisplayModeGetPixelHeight(mode: CGDisplayModeRef) -> usize;
        fn CGDisplayModeGetRefreshRate(mode: CGDisplayModeRef) -> f64;
        fn CGDisplayModeGetIOFlags(mode: CGDisplayModeRef) -> u32;
        fn CGDisplayModeGetIODisplayModeID(mode: CGDisplayModeRef) -> i32;
        fn CGDisplayModeIsUsableForDesktopGUI(mode: CGDisplayModeRef) -> bool;
        fn CGDisplayModeRelease(mode: CGDisplayModeRef);
        fn CGBeginDisplayConfiguration(config: *mut CGDisplayConfigRef) -> i32;
        fn CGConfigureDisplayWithDisplayMode(
            config: CGDisplayConfigRef,
            display: DisplayId,
            mode: CGDisplayModeRef,
            options: CfDictionaryRef,
        ) -> i32;
        fn CGCompleteDisplayConfiguration(config: CGDisplayConfigRef, option: u32) -> i32;
        fn CGCancelDisplayConfiguration(config: CGDisplayConfigRef) -> i32;
        fn CGDisplayRegisterReconfigurationCallback(
            callback: ReconfigurationCallback,
            context: *mut c_void,
        ) -> i32;
        fn CGDisplayRemoveReconfigurationCallback(
            callback: ReconfigurationCallback,
            context: *mut c_void,
        ) -> i32;
    }

    #[link(name = "ColorSync", kind = "framework")]
    unsafe extern "C" {
        fn CGDisplayCreateUUIDFromDisplayID(display: DisplayId) -> *const c_void;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFRunLoopCommonModes: CfStringRef;
        static kCFBooleanTrue: *const c_void;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        fn CFArrayGetCount(array: CfArrayRef) -> CfIndex;
        fn CFArrayGetValueAtIndex(array: CfArrayRef, index: CfIndex) -> *const c_void;
        fn CFDictionaryCreate(
            allocator: *const c_void,
            keys: *const *const c_void,
            values: *const *const c_void,
            count: CfIndex,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> CfDictionaryRef;
        fn CFRunLoopGetMain() -> *mut c_void;
        fn CFRunLoopAddSource(run_loop: *mut c_void, source: *mut c_void, mode: CfStringRef);
        fn CFRunLoopRemoveSource(run_loop: *mut c_void, source: *mut c_void, mode: CfStringRef);
        fn CFUUIDCreateString(allocator: *const c_void, uuid: *const c_void) -> CfStringRef;
        fn CFStringGetLength(string: CfStringRef) -> CfIndex;
        fn CFStringGetMaximumSizeForEncoding(length: CfIndex, encoding: u32) -> CfIndex;
        fn CFStringGetCString(
            string: CfStringRef,
            buffer: *mut c_char,
            buffer_size: CfIndex,
            encoding: u32,
        ) -> bool;
        fn CFStringCreateWithCString(
            allocator: *const c_void,
            string: *const c_char,
            encoding: u32,
        ) -> CfStringRef;
        fn CFGetTypeID(value: *const c_void) -> usize;
        fn CFBooleanGetTypeID() -> usize;
        fn CFBooleanGetValue(value: *const c_void) -> bool;
        fn CFStringGetTypeID() -> usize;
        fn CFDictionaryGetTypeID() -> usize;
        fn CFDictionaryGetValue(dictionary: CfDictionaryRef, key: *const c_void) -> *const c_void;
        fn CFDictionaryGetCount(dictionary: CfDictionaryRef) -> CfIndex;
        fn CFDictionaryGetKeysAndValues(
            dictionary: CfDictionaryRef,
            keys: *mut *const c_void,
            values: *mut *const c_void,
        );
        fn CFRelease(value: *const c_void);
    }

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IODisplayCreateInfoDictionary(framebuffer: u32, options: u32) -> CfDictionaryRef;
        fn IOServiceMatching(name: *const c_char) -> CfDictionaryRef;
        fn IOServiceGetMatchingService(port: u32, matching: CfDictionaryRef) -> u32;
        fn IORegistryEntryCreateCFProperty(
            entry: u32,
            key: CfStringRef,
            allocator: *const c_void,
            options: u32,
        ) -> *const c_void;
        fn IOObjectRelease(object: u32) -> i32;
        fn IONotificationPortCreate(port: u32) -> *mut c_void;
        fn IONotificationPortDestroy(port: *mut c_void);
        fn IONotificationPortGetRunLoopSource(port: *mut c_void) -> *mut c_void;
        fn IOServiceAddInterestNotification(
            port: *mut c_void,
            service: u32,
            interest: *const c_char,
            callback: InterestCallback,
            context: *mut c_void,
            notification: *mut u32,
        ) -> i32;
    }

    #[link(name = "System")]
    unsafe extern "C" {
        fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }

    struct DisplayServices {
        get_brightness: Option<GetBrightness>,
        set_brightness: Option<SetBrightness>,
        can_change_brightness: Option<CanChangeBrightness>,
        _handle: usize,
    }

    static DISPLAY_SERVICES: OnceLock<Option<DisplayServices>> = OnceLock::new();

    type ChangeHandler = Arc<dyn Fn(bool) + Send + Sync>;
    static NEXT_WATCHER_ID: AtomicUsize = AtomicUsize::new(1);
    static DISPLAY_WATCHERS: LazyLock<Mutex<HashMap<usize, ChangeHandler>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));

    pub struct DisplayWatcher(usize);

    impl DisplayWatcher {
        pub fn new(on_change: impl Fn(bool) + Send + Sync + 'static) -> Result<Self, String> {
            let id = NEXT_WATCHER_ID
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                .map_err(|_| "Display watcher identifier space is exhausted".to_owned())?;
            DISPLAY_WATCHERS
                .lock()
                .map_err(|_| "Display watcher registry is unavailable".to_owned())?
                .insert(id, Arc::new(on_change));
            let status = unsafe {
                CGDisplayRegisterReconfigurationCallback(display_changed, id as *mut c_void)
            };
            if status != 0 {
                remove_display_handler(id);
                return Err(format!(
                    "Could not watch display changes (CoreGraphics status {status})"
                ));
            }
            Ok(Self(id))
        }
    }

    impl Drop for DisplayWatcher {
        fn drop(&mut self) {
            remove_display_handler(self.0);
            unsafe {
                CGDisplayRemoveReconfigurationCallback(display_changed, self.0 as *mut c_void)
            };
        }
    }

    fn remove_display_handler(id: usize) {
        if let Ok(mut watchers) = DISPLAY_WATCHERS.lock() {
            watchers.remove(&id);
        }
    }

    unsafe extern "C" fn display_changed(_: DisplayId, flags: u32, context: *mut c_void) {
        let _ = std::panic::catch_unwind(|| {
            let callback = DISPLAY_WATCHERS
                .lock()
                .ok()
                .and_then(|watchers| watchers.get(&(context as usize)).cloned());
            if let Some(callback) = callback {
                callback(flags & 1 != 0);
            }
        });
    }

    pub struct LidWatcher {
        port: *mut c_void,
        source: *mut c_void,
        notification: u32,
        _callback: Box<Box<dyn Fn()>>,
    }

    impl LidWatcher {
        pub fn new(on_change: impl Fn() + 'static) -> Result<Self, String> {
            let mut callback: Box<Box<dyn Fn()>> = Box::new(Box::new(on_change));
            unsafe {
                let service = power_service();
                if service == 0 {
                    return Err("IOPMrootDomain is unavailable".to_owned());
                }
                let port = IONotificationPortCreate(0);
                if port.is_null() {
                    IOObjectRelease(service);
                    return Err("Could not allocate the lid notification port".to_owned());
                }
                let source = IONotificationPortGetRunLoopSource(port);
                let mut notification = 0;
                let status = IOServiceAddInterestNotification(
                    port,
                    service,
                    c"IOGeneralInterest".as_ptr(),
                    clamshell_changed,
                    std::ptr::from_mut(callback.as_mut()).cast(),
                    &mut notification,
                );
                IOObjectRelease(service);
                if status != 0 || source.is_null() {
                    if notification != 0 {
                        IOObjectRelease(notification);
                    }
                    IONotificationPortDestroy(port);
                    return Err(format!(
                        "Could not watch the MacBook lid (IOKit status {status})"
                    ));
                }
                CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes);
                Ok(Self {
                    port,
                    source,
                    notification,
                    _callback: callback,
                })
            }
        }
    }

    impl Drop for LidWatcher {
        fn drop(&mut self) {
            unsafe {
                CFRunLoopRemoveSource(CFRunLoopGetMain(), self.source, kCFRunLoopCommonModes);
                IOObjectRelease(self.notification);
                IONotificationPortDestroy(self.port);
            }
        }
    }

    unsafe extern "C" fn clamshell_changed(
        context: *mut c_void,
        _service: u32,
        message: u32,
        _argument: *mut c_void,
    ) {
        if message == CLAMSHELL_STATE_CHANGED {
            let callback = unsafe { &*context.cast::<Box<dyn Fn()>>() };
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(callback));
        }
    }

    fn power_service() -> u32 {
        unsafe {
            let matching = IOServiceMatching(c"IOPMrootDomain".as_ptr());
            if matching.is_null() {
                return 0;
            }
            IOServiceGetMatchingService(0, matching)
        }
    }

    pub fn active_display_ids() -> Vec<DisplayId> {
        if lid_is_closed() {
            return Vec::new();
        }
        online_builtin_ids()
            .into_iter()
            .filter(|id| unsafe { CGDisplayIsActive(*id) != 0 })
            .collect()
    }

    pub fn online_builtin_ids() -> Vec<DisplayId> {
        online_display_ids()
            .into_iter()
            .filter(|id| unsafe { CGDisplayIsBuiltin(*id) != 0 })
            .collect()
    }

    pub(super) fn ddc_candidates() -> Vec<(DisplayId, String)> {
        online_display_ids()
            .into_iter()
            .filter(|id| unsafe { CGDisplayIsBuiltin(*id) == 0 && CGDisplayIsActive(*id) != 0 })
            .filter(|id| !macos_controls_brightness(*id))
            .filter_map(|id| display_uuid(id).map(|uuid| (id, uuid)))
            .collect()
    }

    pub fn main_display_id() -> DisplayId {
        unsafe { CGMainDisplayID() }
    }

    pub(super) fn screens(displays: &[Display]) -> Vec<Screen> {
        let main = main_display_id();
        let mut screens = online_display_ids()
            .into_iter()
            .filter(|id| unsafe {
                CGDisplayIsActive(*id) != 0
                    && (CGDisplayIsInMirrorSet(*id) == 0 || CGDisplayMirrorsDisplay(*id) == 0)
            })
            .filter_map(|id| {
                let mut screen = Screen {
                    id,
                    uuid: display_uuid(id)?,
                    name: String::new(),
                    builtin: unsafe { CGDisplayIsBuiltin(id) != 0 },
                };
                screen.name = displays
                    .iter()
                    .find(|display| screen.owns(display))
                    .map_or_else(|| display_name(id), |display| display.name.clone());
                Some(screen)
            })
            .collect::<Vec<_>>();
        disambiguate_screen_names(&mut screens);
        screens.sort_by(|a, b| {
            (!a.builtin, a.id != main, &a.name).cmp(&(!b.builtin, b.id != main, &b.name))
        });
        screens
    }

    struct Cf(*const c_void);

    impl Cf {
        fn owned(value: *const c_void) -> Option<Self> {
            if value.is_null() {
                None
            } else {
                Some(Self(value))
            }
        }
    }

    impl Drop for Cf {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) };
        }
    }

    struct DisplayMode(CGDisplayModeRef);

    impl Drop for DisplayMode {
        fn drop(&mut self) {
            unsafe { CGDisplayModeRelease(self.0) };
        }
    }

    fn mode_info(mode: CGDisplayModeRef) -> ModeInfo {
        unsafe {
            ModeInfo {
                id: CGDisplayModeGetIODisplayModeID(mode),
                resolution: Resolution {
                    width: CGDisplayModeGetWidth(mode) as u32,
                    height: CGDisplayModeGetHeight(mode) as u32,
                    pixel_width: CGDisplayModeGetPixelWidth(mode) as u32,
                    pixel_height: CGDisplayModeGetPixelHeight(mode) as u32,
                },
                refresh_mhz: (CGDisplayModeGetRefreshRate(mode) * 1000.0).round() as u32,
                flags: CGDisplayModeGetIOFlags(mode),
                desktop: CGDisplayModeIsUsableForDesktopGUI(mode),
            }
        }
    }

    fn current_mode(id: DisplayId) -> Option<ModeInfo> {
        let mode = unsafe { CGDisplayCopyDisplayMode(id) };
        if mode.is_null() {
            return None;
        }
        let mode = DisplayMode(mode);
        Some(mode_info(mode.0))
    }

    struct DisplayModes(Cf);

    impl DisplayModes {
        fn copy(id: DisplayId) -> Result<Self, String> {
            let unavailable = || "Couldn't list display resolutions".to_owned();
            unsafe {
                // Some displays omit every HiDPI mode without this option.
                let options = Cf::owned(CFDictionaryCreate(
                    ptr::null(),
                    &raw const kCGDisplayShowDuplicateLowResolutionModes,
                    &raw const kCFBooleanTrue,
                    1,
                    &raw const kCFTypeDictionaryKeyCallBacks,
                    &raw const kCFTypeDictionaryValueCallBacks,
                ))
                .ok_or_else(unavailable)?;
                Cf::owned(CGDisplayCopyAllDisplayModes(id, options.0))
                    .map(Self)
                    .ok_or_else(unavailable)
            }
        }

        fn iter(&self) -> impl Iterator<Item = CGDisplayModeRef> + '_ {
            let Self(Cf(array)) = *self;
            (0..unsafe { CFArrayGetCount(array) })
                .map(move |index| unsafe { CFArrayGetValueAtIndex(array, index) })
                .filter(|mode| !mode.is_null())
        }
    }

    pub(super) fn screen_modes(id: DisplayId) -> Result<ModeList, String> {
        let modes = DisplayModes::copy(id)?
            .iter()
            .map(mode_info)
            .collect::<Vec<_>>();
        Ok(modes::mode_list(&modes, current_mode(id).as_ref()))
    }

    pub(super) fn set_screen_mode(
        id: DisplayId,
        uuid: &str,
        resolution: Resolution,
    ) -> Result<ModeTarget, String> {
        if !display_uuid(id).is_some_and(|actual| actual.eq_ignore_ascii_case(uuid)) {
            return Err("Display changed; try again".to_owned());
        }
        let modes = DisplayModes::copy(id)?;
        let modes_with_info = modes
            .iter()
            .map(|mode| (mode_info(mode), mode))
            .collect::<Vec<_>>();
        let infos = modes_with_info
            .iter()
            .map(|(info, _)| *info)
            .collect::<Vec<_>>();
        let current = current_mode(id);
        let unavailable = || "That resolution is no longer available".to_owned();
        let picked = modes::find(&infos, resolution, current.as_ref()).ok_or_else(unavailable)?;
        if let Some(current) = current
            && picked.resolution == current.resolution
            && picked.refresh_mhz == current.refresh_mhz
        {
            return Ok(current.into());
        }
        let (_, mode) = modes_with_info
            .into_iter()
            .find(|(info, _)| *info == picked)
            .ok_or_else(unavailable)?;
        // The ID can be reassigned while the mode list is being copied.
        if !display_uuid(id).is_some_and(|actual| actual.eq_ignore_ascii_case(uuid)) {
            return Err("Display changed; try again".to_owned());
        }
        unsafe {
            let mut config = ptr::null_mut();
            let status = CGBeginDisplayConfiguration(&mut config);
            if status != 0 {
                return Err(cg_error(status));
            }
            let status = CGConfigureDisplayWithDisplayMode(config, id, mode, ptr::null());
            if status != 0 {
                CGCancelDisplayConfiguration(config);
                return Err(cg_error(status));
            }
            let status = CGCompleteDisplayConfiguration(config, CONFIGURE_PERMANENTLY);
            if status != 0 {
                return Err(cg_error(status));
            }
        }
        current_mode(id)
            .filter(|mode| mode.resolution == resolution)
            .map(Into::into)
            .ok_or_else(|| "macOS kept the previous resolution".to_owned())
    }

    fn online_display_ids() -> Vec<DisplayId> {
        let mut display_ids = [0; MAX_DISPLAYS as usize];
        let mut count = 0;
        let status =
            unsafe { CGGetOnlineDisplayList(MAX_DISPLAYS, display_ids.as_mut_ptr(), &mut count) };
        if status != 0 {
            return Vec::new();
        }
        display_ids[..count.min(MAX_DISPLAYS) as usize].to_vec()
    }

    pub(crate) fn display_uuid(id: DisplayId) -> Option<String> {
        unsafe {
            let uuid = Cf::owned(CGDisplayCreateUUIDFromDisplayID(id))?;
            let value = Cf::owned(CFUUIDCreateString(ptr::null(), uuid.0))?;
            cf_string_to_rust(value.0).map(|value| value.to_ascii_uppercase())
        }
    }

    pub fn display_name(id: DisplayId) -> String {
        display_product_name(id).unwrap_or_else(|| {
            if unsafe { CGDisplayIsBuiltin(id) != 0 } {
                "Built-in Display".to_owned()
            } else {
                "Display".to_owned()
            }
        })
    }

    pub fn lid_is_closed() -> bool {
        unsafe {
            let service = power_service();
            if service == 0 {
                return false;
            }
            let key = CFStringCreateWithCString(
                std::ptr::null(),
                c"AppleClamshellState".as_ptr(),
                UTF8_ENCODING,
            );
            if key.is_null() {
                IOObjectRelease(service);
                return false;
            }
            let value = IORegistryEntryCreateCFProperty(service, key, std::ptr::null(), 0);
            IOObjectRelease(service);
            CFRelease(key);
            if value.is_null() {
                return false;
            }
            let closed = CFGetTypeID(value) == CFBooleanGetTypeID() && CFBooleanGetValue(value);
            CFRelease(value);
            closed
        }
    }

    fn display_product_name(id: DisplayId) -> Option<String> {
        let info =
            unsafe { IODisplayCreateInfoDictionary(CGDisplayIOServicePort(id), 0x0000_0200) };
        if info.is_null() {
            return None;
        }
        let key = unsafe {
            CFStringCreateWithCString(
                std::ptr::null(),
                c"DisplayProductName".as_ptr(),
                UTF8_ENCODING,
            )
        };
        if key.is_null() {
            unsafe { CFRelease(info) };
            return None;
        }
        let product_names = unsafe { CFDictionaryGetValue(info, key) };
        let name = if !product_names.is_null()
            && unsafe { CFGetTypeID(product_names) == CFStringGetTypeID() }
        {
            cf_string_to_rust(product_names)
        } else if !product_names.is_null()
            && unsafe { CFGetTypeID(product_names) == CFDictionaryGetTypeID() }
        {
            let count = unsafe { CFDictionaryGetCount(product_names) };
            let mut values = vec![std::ptr::null(); count.max(0) as usize];
            unsafe {
                CFDictionaryGetKeysAndValues(
                    product_names,
                    std::ptr::null_mut(),
                    values.as_mut_ptr(),
                )
            };
            values
                .into_iter()
                .find(|value| {
                    !value.is_null() && unsafe { CFGetTypeID(*value) == CFStringGetTypeID() }
                })
                .and_then(cf_string_to_rust)
        } else {
            None
        };
        unsafe {
            CFRelease(key);
            CFRelease(info);
        }
        name
    }

    fn cf_string_to_rust(string: CfStringRef) -> Option<String> {
        let length = unsafe { CFStringGetLength(string) };
        let maximum_size = unsafe { CFStringGetMaximumSizeForEncoding(length, UTF8_ENCODING) };
        if maximum_size < 0 {
            return None;
        }
        let mut buffer = vec![0_u8; maximum_size as usize + 1];
        let converted = unsafe {
            CFStringGetCString(
                string,
                buffer.as_mut_ptr().cast(),
                buffer.len() as CfIndex,
                UTF8_ENCODING,
            )
        };
        converted.then(|| {
            unsafe { CStr::from_ptr(buffer.as_ptr().cast()) }
                .to_string_lossy()
                .into_owned()
        })
    }

    pub fn brightness(id: DisplayId) -> Option<f32> {
        let get_brightness = display_services()?.get_brightness?;
        if !active_display_ids().contains(&id) {
            return None;
        }
        let mut value = 0.0;
        let status = unsafe { get_brightness(id, &mut value) };
        (status == 0 && value.is_finite() && (0.0..=1.0).contains(&value)).then_some(value)
    }

    pub fn set_brightness(id: DisplayId, value: f32) -> Result<(), String> {
        if !active_display_ids().contains(&id) {
            return Err("Built-in display is no longer active".to_owned());
        }
        let set_brightness = display_services()
            .and_then(|services| services.set_brightness)
            .ok_or_else(|| "DisplayServices brightness is unavailable".to_owned())?;
        let status = unsafe { set_brightness(id, value) };
        if status == 0 {
            Ok(())
        } else {
            Err(format!("DisplayServices rejected brightness ({status})"))
        }
    }

    fn macos_controls_brightness(id: DisplayId) -> bool {
        let Some(services) = display_services() else {
            return true;
        };
        if let Some(can_change) = services.can_change_brightness {
            return unsafe { can_change(id) };
        }
        services.get_brightness.is_none_or(|get_brightness| {
            let mut value = 0.0;
            unsafe { get_brightness(id, &mut value) == 0 }
        })
    }

    fn display_services() -> Option<&'static DisplayServices> {
        DISPLAY_SERVICES
            .get_or_init(|| unsafe {
                let path =
                    c"/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices";
                let handle = dlopen(path.as_ptr(), RTLD_LAZY);
                if handle.is_null() {
                    return None;
                }
                let get_brightness = dlsym(handle, c"DisplayServicesGetBrightness".as_ptr());
                let set_brightness = dlsym(handle, c"DisplayServicesSetBrightness".as_ptr());
                let can_change_brightness =
                    dlsym(handle, c"DisplayServicesCanChangeBrightness".as_ptr());
                Some(DisplayServices {
                    get_brightness: (!get_brightness.is_null())
                        .then(|| std::mem::transmute::<*mut c_void, GetBrightness>(get_brightness)),
                    set_brightness: (!set_brightness.is_null())
                        .then(|| std::mem::transmute::<*mut c_void, SetBrightness>(set_brightness)),
                    can_change_brightness: (!can_change_brightness.is_null()).then(|| {
                        std::mem::transmute::<*mut c_void, CanChangeBrightness>(
                            can_change_brightness,
                        )
                    }),
                    _handle: handle as usize,
                })
            })
            .as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_owns_ddc_and_builtin() {
        let screen = Screen {
            id: 42,
            uuid: DELL_UUID.to_owned(),
            name: "Display".to_owned(),
            builtin: true,
        };
        for uuid in [
            DELL_UUID.to_owned(),
            DELL_UUID.to_ascii_lowercase(),
            "builtin:42".to_owned(),
        ] {
            assert!(screen.owns(&Display {
                uuid,
                name: String::new()
            }));
        }
        assert!(!screen.owns(&Display {
            uuid: "builtin:40".to_owned(),
            name: String::new()
        }));
    }

    #[test]
    fn disambiguates_screen_names_by_uuid_without_reusing_existing_names() {
        let mut screens = [
            (11, "C", "Display 2"),
            (12, "B", "Display"),
            (13, "A", "Display"),
            (14, "D", "Display"),
        ]
        .map(|(id, uuid, name)| Screen {
            id,
            uuid: uuid.to_owned(),
            name: name.to_owned(),
            builtin: false,
        });

        let mut reversed = screens.clone();
        reversed.reverse();
        disambiguate_screen_names(&mut screens);
        disambiguate_screen_names(&mut reversed);

        assert_eq!(screens, reversed);
        assert_eq!(
            screens.map(|screen| (screen.id, screen.name)),
            [
                (13, "Display".to_owned()),
                (12, "Display 3".to_owned()),
                (11, "Display 2".to_owned()),
                (14, "Display 4".to_owned()),
            ]
        );
    }

    #[test]
    fn cg_error_messages() {
        assert_eq!(cg_error(1001), "macOS rejected that resolution");
        assert_eq!(cg_error(1004), "Display is busy (full screen or captured)");
        assert_eq!(
            cg_error(1002),
            "Couldn't change resolution (CoreGraphics error 1002)"
        );
    }

    const DELL_UUID: &str = "00000000-0000-4000-8000-000000000001";
    const SECOND_UUID: &str = "A0B1C2D3-0001-0002-0003-010203040506";

    #[test]
    fn joins_only_unique_display_ids_and_uuids_case_insensitively() {
        let display = Display {
            uuid: DELL_UUID.into(),
            name: "Dell".into(),
        };
        let candidates = [(1, DELL_UUID.to_ascii_lowercase()), (2, SECOND_UUID.into())];
        assert_eq!(
            join_ddc(&candidates, std::slice::from_ref(&display)),
            [(1, display.clone())]
        );
        assert!(join_ddc(&candidates, &[display.clone(), display.clone()]).is_empty());
        assert!(
            join_ddc(
                &[candidates[0].clone(), (2, DELL_UUID.into())],
                std::slice::from_ref(&display)
            )
            .is_empty()
        );
        assert!(
            join_ddc(
                &[candidates[0].clone(), (1, SECOND_UUID.into())],
                &[display]
            )
            .is_empty()
        );
    }

    #[test]
    fn a_failed_operation_invalidates_only_its_cached_maximum() {
        let display = Display {
            uuid: DELL_UUID.into(),
            name: "Dell".into(),
        };
        let mut maxima = Maxima::default();
        for control in ["volume", "luminance"] {
            maxima
                .with_level(&display, control, |maximum| {
                    assert_eq!(*maximum, None);
                    *maximum = Some(100);
                    Ok(())
                })
                .unwrap();
        }
        assert!(
            maxima
                .with_level(&display, "volume", |maximum| {
                    assert_eq!(*maximum, Some(100));
                    Err::<(), _>("DDC failure".into())
                })
                .is_err()
        );
        maxima
            .with_level(&display, "volume", |maximum| {
                assert_eq!(*maximum, None);
                Ok(())
            })
            .unwrap();
        maxima
            .with_level(&display, "luminance", |maximum| {
                assert_eq!(*maximum, Some(100));
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn volume_with_a_valid_maximum_can_be_written_before_it_can_be_read() {
        let display = Display {
            uuid: DELL_UUID.into(),
            name: "Dell".into(),
        };
        let mut maxima = Maxima::default();
        let mut levels = RememberedAudio::default();
        let current = std::cell::Cell::new("-128");
        let command = |args: &[&str]| -> Result<String, String> {
            assert_eq!(&args[..2], &["display", DELL_UUID]);
            match &args[2..] {
                ["get", "volume"] => Ok(current.get().into()),
                ["max", "volume"] => Ok("100".into()),
                ["set", "volume", "20"] => {
                    current.set("20");
                    Ok(String::new())
                }
                _ => panic!("Unexpected DDC command: {args:?}"),
            }
        };
        assert_eq!(
            read_volume(&display, &mut maxima, &mut levels, command),
            Control::Unknown
        );
        let written = maxima
            .with_level(&display, "volume", |maximum| {
                assert_eq!(*maximum, Some(100));
                write_level(&display, "volume", maximum, 0.2, command)
            })
            .unwrap();
        assert_eq!(written, 0.2);
        assert_eq!(
            read_volume(&display, &mut maxima, &mut levels, command),
            Control::Known(0.2)
        );
        for unreported in ["-128", "invalid", "101"] {
            current.set(unreported);
            assert_eq!(
                read_volume(&display, &mut maxima, &mut levels, command),
                Control::Known(0.2)
            );
        }
        assert_eq!(
            read_volume(&display, &mut maxima, &mut levels, |args| match args[2] {
                "get" => Err("Could not get volume".into()),
                "max" => Ok("-1".into()),
                _ => unreachable!(),
            }),
            Control::Unavailable
        );
    }

    #[test]
    fn mute_falls_back_to_the_last_reading_only_after_a_successful_command() {
        let display = Display {
            uuid: DELL_UUID.into(),
            name: "Dell".into(),
        };
        let mut levels = RememberedAudio::default();
        let mut read = |result| {
            read_mute(&display, &mut levels, |args| {
                assert_eq!(args, ["display", DELL_UUID, "get", "mute"]);
                result
            })
        };
        assert_eq!(read(Ok("-128".into())), Control::Unavailable);
        assert_eq!(read(Ok("1".into())), Control::Known(true));
        assert_eq!(read(Err("Display is asleep".into())), Control::Unavailable);
        assert_eq!(read(Ok("-128".into())), Control::Known(true));
        assert_eq!(read(Ok("2".into())), Control::Known(false));
    }

    #[test]
    fn mute_writes_require_a_readable_mute_control() {
        let display = Display {
            uuid: DELL_UUID.into(),
            name: "Dell".into(),
        };
        let mut levels = RememberedAudio::default();
        assert!(
            write_mute(&display, &mut levels, true, |_| panic!(
                "unexpected mute write"
            ))
            .is_err()
        );
        read_mute(&display, &mut levels, |_| Ok("2".into()));
        write_mute(&display, &mut levels, true, |args| {
            assert_eq!(args, ["display", DELL_UUID, "set", "mute", "on"]);
            Ok(String::new())
        })
        .unwrap();
        assert_eq!(
            read_mute(&display, &mut levels, |_| Ok("-128".into())),
            Control::Known(true)
        );
    }

    #[test]
    fn parses_only_display_records_with_valid_uuids() {
        let output = format!(
            "[1] DELL U5226KW ({DELL_UUID})\n[2] Office (wide) ({SECOND_UUID})\n[3] invalid (not-a-uuid)\n[4] (null) (00000000-0000-4000-8000-000000000004)\n"
        );
        assert_eq!(
            parse_external_displays(&output, HashSet::new()),
            [
                Display {
                    uuid: DELL_UUID.to_owned(),
                    name: "DELL U5226KW".to_owned(),
                },
                Display {
                    uuid: SECOND_UUID.to_owned(),
                    name: "Office (wide)".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn display_resolution_requires_exact_uuid_and_name() {
        let displays = [
            Display {
                uuid: DELL_UUID.to_owned(),
                name: "DELL U5226KW".to_owned(),
            },
            Display {
                uuid: SECOND_UUID.to_owned(),
                name: "DELL U5226KW".to_owned(),
            },
        ];
        assert_eq!(matching_display(&displays, &displays[1]), Ok(&displays[1]));
        assert!(
            matching_display(
                &displays,
                &Display {
                    uuid: DELL_UUID.to_owned(),
                    name: "Office".to_owned(),
                }
            )
            .is_err()
        );
    }

    #[test]
    fn normalizes_only_valid_current_max_pairs() {
        assert_eq!(normalize(31, 100), Some(0.31));
        assert_eq!(normalize(-128, 100), None);
        assert_eq!(normalize(128, 100), None);
        assert_eq!(normalize(0, 0), None);
        assert_eq!(normalize(101, 100), None);
    }

    #[test]
    fn parses_supported_mute_values() {
        assert_eq!(parse_mute("1\n"), Some(true));
        assert_eq!(parse_mute("on\n"), Some(true));
        assert_eq!(parse_mute("2\n"), Some(false));
        assert_eq!(parse_mute("off\n"), Some(false));
        assert_eq!(parse_mute("-128\n"), None);
    }

    #[test]
    fn excludes_the_builtin_uuid_and_deduplicates_ddc_displays() {
        let output = format!(
            "[1] Built-in Retina Display ({SECOND_UUID})\n[2] Dell ({DELL_UUID})\n[3] Dell ({})\n",
            DELL_UUID.to_ascii_lowercase()
        );
        let displays = parse_external_displays(&output, HashSet::from([SECOND_UUID.to_owned()]));
        assert_eq!(displays.len(), 1);
        assert_eq!(displays[0].uuid, DELL_UUID);
    }

    #[test]
    fn resolves_display_audio_names_without_guessing_between_identical_monitors() {
        let dell = Display {
            uuid: DELL_UUID.to_owned(),
            name: "DELL U5226KW".to_owned(),
        };
        let displays = [dell.clone()];
        assert_eq!(
            match_audio_display(&displays, "Dell U5226KW (HDMI)"),
            Some(&dell)
        );
        assert_eq!(match_audio_display(&displays, "DELL"), None);
        let duplicate = Display {
            uuid: SECOND_UUID.to_owned(),
            ..dell.clone()
        };
        assert_eq!(
            match_audio_display(&[dell, duplicate], "DELL U5226KW"),
            None
        );
    }
}
