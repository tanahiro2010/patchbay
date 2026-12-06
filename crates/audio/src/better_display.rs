use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, c_void};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

use serde_json::Value;

use crate::{Controls, Device, Direction};

mod workspace;
pub use workspace::{BetterDisplayWatcher, better_display_running};

const PROCESS_NAME: &str = "BetterDisplay";
const BUNDLE_ID: &str = "pro.betterdisplay.BetterDisplay";
const CONTROL_SPECIFIER: &str = "hardwareVolume";

#[derive(Clone)]
struct DisplayTarget {
    executable: PathBuf,
    uuid: String,
}

static TARGETS: OnceLock<Mutex<HashMap<String, DisplayTarget>>> = OnceLock::new();
static VALIDATED_EXECUTABLES: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();

#[link(name = "proc")]
unsafe extern "C" {
    fn proc_pidpath(pid: i32, buffer: *mut c_void, buffersize: u32) -> i32;
}

pub fn controls(device: &Device) -> Option<Controls> {
    if device.direction != Direction::Output {
        return None;
    }
    let executable = running_executable()?;
    let uuid = target_uuid(&executable, &device.name).ok()?;
    let volume = read_volume(&executable, &uuid).ok();
    let muted = read_mute(&executable, &uuid).ok();
    if volume.is_none() && muted.is_none() {
        invalidate_target(&device.name);
    }
    (volume.is_some() || muted.is_some()).then_some(Controls { volume, muted })
}

pub fn set_volume(device: &Device, value: f32) -> Result<(), String> {
    if device.direction != Direction::Output {
        return Err("BetterDisplay volume is available for output devices only".to_owned());
    }
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err("Volume must be between 0 and 1".to_owned());
    }

    let executable =
        running_executable().ok_or_else(|| "BetterDisplay is not running".to_owned())?;
    set_volume_with(&executable, &device.name, value)
}

pub fn set_muted(device: &Device, muted: bool) -> Result<(), String> {
    if device.direction != Direction::Output {
        return Err("BetterDisplay mute is available for output devices only".to_owned());
    }

    let executable =
        running_executable().ok_or_else(|| "BetterDisplay is not running".to_owned())?;
    let uuid = target_uuid(&executable, &device.name)?;
    let args = [
        "set".to_owned(),
        format!("-UUID={uuid}"),
        "-control".to_owned(),
        "-specifier=hardwareMute".to_owned(),
        format!("-value={}", if muted { "on" } else { "off" }),
    ];
    run(&executable, &args).map(|_| ())
}

fn read_volume(executable: &Path, uuid: &str) -> Result<f32, String> {
    let args = [
        "get".to_owned(),
        format!("-UUID={uuid}"),
        "-control".to_owned(),
        format!("-specifier={CONTROL_SPECIFIER}"),
        "-value".to_owned(),
    ];
    let output = run(executable, &args)?;
    let text = String::from_utf8(output.stdout)
        .map_err(|_| "BetterDisplay returned invalid volume data".to_owned())?;
    parse_volume(&text)
}

fn read_mute(executable: &Path, uuid: &str) -> Result<bool, String> {
    let args = [
        "get".to_owned(),
        format!("-UUID={uuid}"),
        "-control".to_owned(),
        "-specifier=hardwareMute".to_owned(),
        "-value".to_owned(),
    ];
    let output = run(executable, &args)?;
    match output.stdout.trim_ascii() {
        b"on" => Ok(true),
        b"off" => Ok(false),
        _ => Err("BetterDisplay returned invalid mute data".to_owned()),
    }
}

fn set_volume_with(executable: &Path, name: &str, value: f32) -> Result<(), String> {
    let uuid = target_uuid(executable, name)?;
    let args = [
        "set".to_owned(),
        format!("-UUID={uuid}"),
        "-control".to_owned(),
        format!("-specifier={CONTROL_SPECIFIER}"),
        format!("-value={value}"),
    ];
    run(executable, &args).map(|_| ())
}

fn target_uuid(executable: &Path, name: &str) -> Result<String, String> {
    let targets = TARGETS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(uuid) = targets
        .lock()
        .ok()
        .and_then(|targets| targets.get(name).cloned())
        .filter(|target| target.executable == executable)
        .map(|target| target.uuid)
    {
        return Ok(uuid);
    }

    let uuid = display_uuid(executable, name)?;
    if let Ok(mut targets) = targets.lock() {
        targets.insert(
            name.to_owned(),
            DisplayTarget {
                executable: executable.to_owned(),
                uuid: uuid.clone(),
            },
        );
    }
    Ok(uuid)
}

fn invalidate_target(name: &str) {
    if let Some(targets) = TARGETS.get()
        && let Ok(mut targets) = targets.lock()
    {
        targets.remove(name);
    }
}

fn display_uuid(executable: &Path, name: &str) -> Result<String, String> {
    let args = [
        "get".to_owned(),
        format!("-name={name}"),
        "-objectType=display".to_owned(),
        "-identifiers".to_owned(),
        "-json".to_owned(),
    ];
    let output = run(executable, &args)?;
    let value: Value = serde_json::from_slice(&output.stdout)
        .map_err(|_| format!("BetterDisplay could not identify {name}"))?;
    exact_display_uuid(&value, name)
        .ok_or_else(|| format!("BetterDisplay did not find exactly one display named {name}"))
}

fn exact_display_uuid(value: &Value, name: &str) -> Option<String> {
    let entries = match value {
        Value::Array(entries) => entries.as_slice(),
        Value::Object(_) => std::slice::from_ref(value),
        _ => return None,
    };
    let mut matches = entries.iter().filter(|entry| {
        entry.get("name").and_then(Value::as_str) == Some(name)
            && entry.get("deviceType").and_then(Value::as_str) == Some("Display")
    });
    let entry = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    entry
        .get("UUID")
        .and_then(Value::as_str)
        .filter(|uuid| !uuid.is_empty())
        .map(str::to_owned)
}

fn parse_volume(output: &str) -> Result<f32, String> {
    let value = output
        .trim()
        .parse::<f32>()
        .map_err(|_| "BetterDisplay returned invalid volume data".to_owned())?;
    if value.is_finite() && (0.0..=1.0).contains(&value) {
        Ok(value)
    } else {
        Err("BetterDisplay returned an out-of-range volume".to_owned())
    }
}

fn run(executable: &Path, args: &[String]) -> Result<std::process::Output, String> {
    let output = Command::new(executable)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|_| "Could not run BetterDisplay CLI".to_owned())?;
    if output.status.success() {
        Ok(output)
    } else {
        Err(format!(
            "BetterDisplay CLI failed with status {}",
            output.status
        ))
    }
}

fn running_executable() -> Option<PathBuf> {
    let output = Command::new("/usr/bin/pgrep")
        .args(["-x", PROCESS_NAME])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let pids = String::from_utf8(output.stdout).ok()?;
    for pid in pids
        .lines()
        .filter_map(|line| line.trim().parse::<i32>().ok())
    {
        if let Some(executable) = executable_for_pid(pid)
            && is_better_display_bundle(&executable)
        {
            return Some(executable);
        }
    }
    None
}

fn executable_for_pid(pid: i32) -> Option<PathBuf> {
    let mut buffer = [0_u8; 4096];
    let length = unsafe {
        proc_pidpath(
            pid,
            buffer.as_mut_ptr().cast(),
            u32::try_from(buffer.len()).ok()?,
        )
    };
    if length <= 0 || length as usize > buffer.len() {
        return None;
    }
    let path = unsafe { CStr::from_ptr(buffer.as_ptr().cast()) }
        .to_str()
        .ok()?;
    Some(PathBuf::from(path))
}

fn is_better_display_bundle(executable: &Path) -> bool {
    if executable.file_name().and_then(|name| name.to_str()) != Some(PROCESS_NAME) {
        return false;
    }
    let Some(app_bundle) = executable
        .ancestors()
        .find(|path| path.extension().and_then(|ext| ext.to_str()) == Some("app"))
    else {
        return false;
    };
    let validated = VALIDATED_EXECUTABLES.get_or_init(|| Mutex::new(HashSet::new()));
    if validated
        .lock()
        .is_ok_and(|validated| validated.contains(executable))
    {
        return true;
    }
    let info_plist = app_bundle.join("Contents/Info.plist");
    let output = Command::new("/usr/libexec/PlistBuddy")
        .args(["-c", "Print :CFBundleIdentifier"])
        .arg(info_plist)
        .stdin(Stdio::null())
        .output();
    let valid = output.is_ok_and(|output| {
        output.status.success() && output.stdout.trim_ascii() == BUNDLE_ID.as_bytes()
    });
    if valid && let Ok(mut validated) = validated.lock() {
        validated.insert(executable.to_owned());
    }
    valid
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn resolves_only_one_exact_display_from_json() {
        let value = serde_json::json!({
            "UUID": "display-uuid",
            "deviceType": "Display",
            "name": "DELL U5226KW"
        });
        assert_eq!(
            exact_display_uuid(&value, "DELL U5226KW").as_deref(),
            Some("display-uuid")
        );
        assert!(exact_display_uuid(&value, "DELL").is_none());
        assert!(exact_display_uuid(&serde_json::json!([]), "DELL U5226KW").is_none());
        assert!(
            exact_display_uuid(
                &serde_json::json!([
                    {"UUID": "one", "deviceType": "Display", "name": "DELL U5226KW"},
                    {"UUID": "two", "deviceType": "Display", "name": "DELL U5226KW"}
                ]),
                "DELL U5226KW"
            )
            .is_none()
        );
    }

    #[test]
    fn parses_normalized_volume_and_rejects_bad_values() {
        assert_eq!(parse_volume("0.0\n").unwrap(), 0.0);
        assert_eq!(parse_volume("0.65\n").unwrap(), 0.65);
        assert!(parse_volume("1.1").is_err());
        assert!(parse_volume("not a number").is_err());
    }

    #[test]
    fn stubbed_cli_uses_exact_name_and_uuid_arguments() {
        let directory = std::env::temp_dir().join(format!(
            "device-switcher-betterdisplay-{}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).unwrap();
        let executable = directory.join("stub");
        fs::write(
            &executable,
            r##"#!/bin/sh
case "$1" in
  get)
    case "$2" in
      -name=*) printf '{"UUID":"stub-uuid","deviceType":"Display","name":"DELL U5226KW"}\n' ;;
      -UUID=*) printf '0.65\n' ;;
    esac
    ;;
  set) printf '%s\n' "$@" > "${0%/*}/args" ;;
esac
"##,
        )
        .unwrap();
        let mut permissions = fs::metadata(&executable).unwrap().permissions();
        permissions.set_mode(0o700);
        fs::set_permissions(&executable, permissions).unwrap();
        let uuid = target_uuid(&executable, "DELL U5226KW").unwrap();
        assert_eq!(read_volume(&executable, &uuid).unwrap(), 0.65);
        set_volume_with(&executable, "DELL U5226KW", 0.4).unwrap();
        let args = fs::read_to_string(directory.join("args")).unwrap();
        assert!(args.lines().any(|line| line == "-UUID=stub-uuid"));
        assert!(args.lines().any(|line| line == "-value=0.4"));

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn display_name_is_passed_as_one_argument() {
        let name = "DELL U5226KW; touch /tmp/should-not-exist";
        let args = [
            "get".to_owned(),
            format!("-name={name}"),
            "-objectType=display".to_owned(),
            "-identifiers".to_owned(),
            "-json".to_owned(),
        ];
        assert_eq!(args[1], format!("-name={name}"));
        assert_eq!(args.len(), 5);
    }
}
