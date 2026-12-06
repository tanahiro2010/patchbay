use std::collections::HashSet;
use std::path::PathBuf;
use std::process::{Command, Stdio};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Display {
    pub uuid: String,
    pub name: String,
}

pub fn displays() -> Vec<Display> {
    try_displays().unwrap_or_default()
}

pub fn display_for_audio(name: &str) -> Option<Display> {
    let matches = try_displays()
        .ok()?
        .into_iter()
        .filter(|display| display.name == name)
        .collect::<Vec<_>>();
    match matches.as_slice() {
        [display] => Some(display.clone()),
        _ => None,
    }
}

pub fn brightness(display: &Display) -> Option<f32> {
    control_level(display, "luminance")
}

pub fn set_brightness(display: &Display, value: f32) -> Result<(), String> {
    set_level(display, "luminance", value)
}

pub fn volume(display: &Display) -> Option<f32> {
    control_level(display, "volume")
}

pub fn set_volume(display: &Display, value: f32) -> Result<(), String> {
    set_level(display, "volume", value)
}

pub fn muted(display: &Display) -> Option<bool> {
    let display = resolve_display(display).ok()?;
    let value = run(&["display", &display.uuid, "get", "mute"]).ok()?;
    parse_mute(&value)
}

pub fn set_muted(display: &Display, muted: bool) -> Result<(), String> {
    let display = resolve_display(display)?;
    run(&[
        "display",
        &display.uuid,
        "set",
        "mute",
        if muted { "on" } else { "off" },
    ])?;
    Ok(())
}

fn control_level(display: &Display, control: &str) -> Option<f32> {
    let display = resolve_display(display).ok()?;
    let current = run(&["display", &display.uuid, "get", control])
        .ok()
        .and_then(|output| parse_integer(&output))?;
    let maximum = run(&["display", &display.uuid, "max", control])
        .ok()
        .and_then(|output| parse_integer(&output))?;
    normalize(current, maximum)
}

fn set_level(display: &Display, control: &str, value: f32) -> Result<(), String> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err("Display level must be between 0 and 1".to_owned());
    }
    let display = resolve_display(display)?;
    let maximum = run(&["display", &display.uuid, "max", control])
        .and_then(|output| parse_integer(&output).ok_or_else(|| invalid_number(control)))?;
    if maximum <= 0 {
        return Err(format!("Display returned an invalid maximum for {control}"));
    }
    let raw_value = (value * maximum as f32).round() as i32;
    run(&[
        "display",
        &display.uuid,
        "set",
        control,
        &raw_value.to_string(),
    ])?;
    Ok(())
}

fn try_displays() -> Result<Vec<Display>, String> {
    let output = run(&["display", "list"])?;
    Ok(parse_displays(&output))
}

fn resolve_display(display: &Display) -> Result<Display, String> {
    let matches = try_displays()?
        .into_iter()
        .filter(|candidate| candidate.uuid == display.uuid && candidate.name == display.name)
        .collect::<Vec<_>>();
    match matches.as_slice() {
        [display] => Ok(display.clone()),
        [] => Err(format!("Display {} is no longer available", display.name)),
        _ => Err(format!("Display {} is ambiguous", display.name)),
    }
}

fn parse_displays(output: &str) -> Vec<Display> {
    let mut seen = HashSet::new();
    output
        .lines()
        .filter_map(parse_display_line)
        .filter(|display| seen.insert(display.uuid.clone()))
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
    if name.is_empty() || !is_uuid(uuid) {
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

fn run(args: &[&str]) -> Result<String, String> {
    let executable =
        executable().ok_or_else(|| "The packaged m1ddc helper is unavailable".to_owned())?;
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

#[cfg(test)]
mod tests {
    use super::*;

    const DELL_UUID: &str = "5F129C20-8DDC-4167-B365-41567CECAD93";
    const SECOND_UUID: &str = "A0B1C2D3-0001-0002-0003-010203040506";

    #[test]
    fn parses_only_display_records_with_valid_uuids() {
        let output = format!(
            "[1] DELL U5226KW ({DELL_UUID})\n[2] Office (wide) ({SECOND_UUID})\n[3] invalid (not-a-uuid)\n"
        );
        assert_eq!(
            parse_displays(&output),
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
        assert_eq!(
            matching_display(&displays, &displays[1]),
            Ok(displays[1].clone())
        );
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

    fn matching_display(displays: &[Display], requested: &Display) -> Result<Display, String> {
        let matches = displays
            .iter()
            .filter(|display| display.uuid == requested.uuid && display.name == requested.name)
            .collect::<Vec<_>>();
        match matches.as_slice() {
            [display] => Ok((*display).clone()),
            [] => Err("not found".to_owned()),
            _ => Err("ambiguous".to_owned()),
        }
    }
}
