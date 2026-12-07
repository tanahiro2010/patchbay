use ../e2e-recording.nu record

export const PATCHBAY = 'com.ryoppippi.patchbay'
const PICKER_WINDOW = path self ../picker-window.js

export def run-suite [
    app: path
    out: path
    suite: closure
    --record
] {
    mkdir $out
    let out = $out | path expand
    let app = $app | path expand
    let plist = $app | path join Contents Info.plist
    let bundle_id = ^plutil -extract CFBundleIdentifier raw -o - $plist | str trim
    if $bundle_id != $PATCHBAY {
        error make {msg: $"($app) is ($bundle_id), not ($PATCHBAY)"}
    }
    let executable = ^plutil -extract CFBundleExecutable raw -o - $plist | str trim

    for command in [version status] {
        ad $out $command $command | to json | print
    }
    let denied = ad $out permissions permissions
    | get data
    | transpose permission grant
    | where permission in [accessibility screen_recording] and grant.state != granted
    if ($denied | is-not-empty) {
        error make {msg: $"not granted: ($denied.permission | str join ', ')"}
    }
    if (running $executable) {
        error make {
            msg: 'Patchbay is already running. Close it before running native E2E.'
        }
    }

    let log = $out | path join patchbay.log
    let patchbay = job spawn {
        ^($app | path join Contents MacOS $executable) --e2e-window o+e> $log
    }

    let failure = try {
        wait-for $executable true
        let run = {
            do $suite {out: $out, bundle_id: $bundle_id, executable: $executable}
        }
        if $record {
            record $out $run
        } else {
            do $run
        }
        null
    } catch {|error| $error }

    let stop_failure = try {
        job kill $patchbay
        wait-for $executable false
        null
    } catch {|error|
        $error
    }
    if $failure != null { error make $failure }
    if $stop_failure != null { error make $stop_failure }
}

def running [executable: string]: nothing -> bool {
    let result = ^pgrep -x $executable | complete
    match $result.exit_code {
        0 => true
        1 => false
        _ => {
            error make {
                msg: $'Could not inspect running Patchbay instances: ($result.stderr)'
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

export def --wrapped ad [out: path, name: string, ...args: string]: nothing -> record {
    let result = ^agent-desktop ...$args | complete
    $result.stdout | save --force ($out | path join $'($name).json')
    $result.stderr | save --append ($out | path join agent-desktop.stderr)
    try {
        $result.stdout | from json
    } catch {
        {ok: false}
    }
}

export def --wrapped poll [
    out: path
    name: string
    ready: closure
    ...args: string
] {
    mut reply = {ok: false}
    for _ in 1..20 {
        $reply = ad $out $name ...$args
        if (do $ready $reply) { return $reply }
        sleep 500ms
    }
    error make {msg: $'Timed out waiting for ($name): ($reply | to json --raw)'}
}

export def evidence [context: record, name: string] {
    let snapshot = (ad
        $context.out
        $'($name)-accessibility'
        snapshot
        --app
        $context.bundle_id
    )
    if not $snapshot.ok { error make {msg: $'Could not capture the accessibility snapshot for ($name)'} }
    let pid = ^pgrep -x $context.executable | str trim
    let window = ^osascript -l JavaScript $PICKER_WINDOW $pid | str trim
    ^screencapture -x -o -l $window ($context.out | path join $'($name).png')
}
