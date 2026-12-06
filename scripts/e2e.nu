#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

use ./bundle.nu plist-value
use ./e2e/driver.nu ad
use ./e2e/picker.nu
use ./e2e-recording.nu record

const BUNDLE_ID = 'com.ryoppippi.audio-switcher'

def main [] { help main }

def 'main run' [app: path, --out: path = 'target/e2e', --record] {
    let app = $app | path expand
    let out = $out | path expand
    let context = {
        out: $out
        bundle_id: (plist-value $app CFBundleIdentifier)
        executable: (plist-value $app CFBundleExecutable)
        version_label: $'Nightly (plist-value $app DeviceSwitcherNightlyRevision)'
    }
    if $context.bundle_id != $BUNDLE_ID {
        error make {msg: $'Expected bundle ID ($BUNDLE_ID), got ($context.bundle_id)'}
    }
    if ($context.version_label | str trim) == Nightly {
        error make {msg: 'Native E2E requires a nightly bundle from nix build .#app'}
    }
    if (running $context.executable) {
        error make {
            msg: 'Device Switcher is already running. Close it before running native E2E.'
        }
    }

    mkdir $out
    let permissions = ad $out permissions permissions
    if not $permissions.ok { error make {msg: 'Could not inspect macOS accessibility permissions'} }
    let denied = $permissions.data
    | transpose permission grant
    | where permission in [accessibility screen_recording] and grant.state != granted
    if ($denied | is-not-empty) {
        error make {
            msg: $'Native E2E permissions are missing for ($denied.permission | str join ", ")'
        }
    }

    let scenario = {|| run-picker $app $context }
    if $record { record $out $scenario } else { do $scenario }
}

def run-picker [app: path, context: record] {
    if (running $context.executable) {
        error make {msg: 'Device Switcher started before the fixture could launch'}
    }
    ^open -na $app --args --e2e-window
    let failure = try {
        wait-for $context.executable true
        picker audio $context
        picker bluetooth $context
        picker displays $context
        picker shortcuts $context
        picker settings $context
        null
    } catch {|err| $err }

    let cleanup = try {
        if (running $context.executable) {
            let quit = ad $context.out close-app close-app $context.bundle_id
            if not $quit.ok {
                error make {
                    msg: $'Could not close the E2E app: ($quit.error? | to json --raw)'
                }
            }
            wait-for $context.executable false
        }
        null
    } catch {|err| $err }
    if $failure != null {
        if $cleanup != null { print --stderr $cleanup.msg }
        error make $failure
    }
    if $cleanup != null { error make $cleanup }
    print 'Native picker and Settings scenarios passed'
}

def running [executable: string]: nothing -> bool {
    let result = ^pgrep -x $executable | complete
    match $result.exit_code {
        0 => true
        1 => false
        _ => {
            error make {
                msg: $'Could not inspect running Device Switcher instances: ($result.stderr)'
            }
        }
    }
}

def wait-for [executable: string, expected: bool] {
    for _ in 1..20 {
        if (running $executable) == $expected { return }
        sleep 500ms
    }
    error make {
        msg: $'Timed out waiting for ($executable) to (if $expected { "start" } else { "stop" })'
    }
}
