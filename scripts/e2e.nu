#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

const BUNDLE_ID = 'com.ryoppippi.audio-switcher'
const PICKER_WINDOW = path self picker-window.js

def main [app: path, --out: path = 'target/e2e', --expected-bundle-id: string = $BUNDLE_ID] {
    let app = $app | path expand
    let out = $out | path expand
    if not ($app | path exists) {
        error make {msg: $'App bundle not found: ($app)'}
    }
    mkdir $out

    let plist = $app | path join Contents Info.plist
    let bundle_id = (^plutil -extract CFBundleIdentifier raw -o - $plist | str trim)
    if $bundle_id != $expected_bundle_id {
        error make {msg: $'Expected bundle ID ($expected_bundle_id), got ($bundle_id)'}
    }
    let executable = ^plutil -extract CFBundleExecutable raw -o - $plist | str trim
    let version = ^plutil -extract CFBundleShortVersionString raw -o - $plist | str trim

    let running = (^pgrep -x $executable | complete)
    if $running.exit_code == 0 {
        error make {
            msg: 'Device Switcher is already running; refusing to interact with an existing app'
        }
    }
    if $running.exit_code != 1 {
        error make {
            msg: $'Could not check whether Device Switcher is running: ($running.stderr)'
        }
    }

    let permissions = ad $out permissions permissions
    if not $permissions.ok {
        error make {msg: 'Could not inspect macOS accessibility permissions'}
    }
    let denied = $permissions.data
    | transpose permission grant
    | where permission in [accessibility screen_recording] and grant.state != granted
    if ($denied | is-not-empty) {
        error make {
            msg: $'Native E2E permissions are not granted: ($denied.permission | str join ", ")'
        }
    }

    let launch = (^open -na $app --args --fixture-audio | complete)
    if $launch.exit_code != 0 {
        error make {msg: $'Could not launch Device Switcher: ($launch.stderr)'}
    }

    let failure = try {
        if not (wait-running $executable) {
            error make {msg: 'Device Switcher did not start'}
        }
        let reopen = (^open -a $app | complete)
        if $reopen.exit_code != 0 {
            error make {msg: $'Could not reopen Device Switcher: ($reopen.stderr)'}
        }

        (poll
            $out
            airpods-stereo-switch
            {|reply| $reply.ok and $reply.data?.match?.ref_id? != null }
            find
            --app
            $bundle_id
            --role
            switch
            --name
            'Stereo HFP'
            --exact
            --first
        ) | ignore
        (poll
            $out
            current-airpods
            {|reply| $reply.ok and $reply.data?.match?.ref_id? != null }
            find
            --app
            $bundle_id
            --role
            button
            --name
            'AirPods Pro Output, current'
            --exact
            --first
        ) | ignore
        evidence $out airpods-controls $bundle_id $executable

        let target = (poll
            $out
            select-speakers
            {|reply| $reply.ok and $reply.data?.match?.ref_id? != null }
            find
            --app
            $bundle_id
            --role
            button
            --name
            'MacBook Pro Speakers Output'
            --exact
            --first
        )
        let clicked = ad $out click-speakers click $target.data.match.ref_id
        if not $clicked.ok {
            error make {msg: 'Could not select MacBook Pro Speakers'}
        }

        (poll
            $out
            selected-speakers
            {|reply| $reply.ok and $reply.data?.match? == null }
            find
            --app
            $bundle_id
            --role
            switch
            --name
            'Stereo HFP'
            --exact
            --first
        ) | ignore
        (poll
            $out
            current-airpods-after-selection
            {|reply| $reply.ok and $reply.data?.match?.ref_id? != null }
            find
            --app
            $bundle_id
            --role
            button
            --name
            'AirPods Pro Output, current'
            --exact
            --first
        ) | ignore
        let speakers_current = (ad
            $out
            speakers-current
            find
            --app
            $bundle_id
            --role
            button
            --name
            'MacBook Pro Speakers Output, current'
            --exact
            --first
        )
        if $speakers_current.data?.match? != null {
            error make {msg: 'Selecting MacBook Pro Speakers changed the current output'}
        }
        evidence $out selected-speakers $bundle_id $executable

        let settings = (poll
            $out
            settings-button
            {|reply| $reply.ok and $reply.data?.match?.ref_id? != null }
            find
            --app
            $bundle_id
            --role
            button
            --name
            Settings
            --exact
            --first
        )
        let opened_settings = ad $out open-settings click $settings.data.match.ref_id
        if not $opened_settings.ok {
            error make {msg: 'Could not open Settings'}
        }
        (poll
            $out
            automatic-switch-option
            {|reply| $reply.ok and $reply.data?.match?.ref_id? != null }
            find
            --app
            $bundle_id
            --role
            switch
            --name
            'Auto-switch by priority'
            --exact
            --first
        ) | ignore
        (poll
            $out
            version-label
            {|reply| $reply.ok and $reply.data?.match?.ref_id? != null }
            find
            --app
            $BUNDLE_ID
            --name
            $'Version ($version)'
            --exact
            --first
        ) | ignore
        evidence $out settings-version $bundle_id $executable
        print 'e2e: AirPods controls, non-switching device selection, Settings and version passed'
        null
    } catch {|error| $error }

    let quit = ad $out close-app close-app $bundle_id
    let stopped = wait-stopped $executable
    if $failure != null {
        error make $failure
    }
    if not $quit.ok {
        error make {msg: $'Could not close the E2E app: ($quit.error? | to json --raw)'}
    }
    if not $stopped {
        error make {msg: 'Device Switcher did not exit after the E2E run'}
    }
}

def --wrapped ad [out: path, name: string, ...args: string]: nothing -> record {
    let result = ^agent-desktop ...$args | complete
    $result.stdout | save --force ($out | path join $'($name).json')
    $result.stderr | save --append ($out | path join 'agent-desktop.stderr')
    try {
        $result.stdout | from json
    } catch {
        {ok: false}
    }
}

def --wrapped poll [
    out: path
    name: string
    ready: closure
    --tries: int = 20
    ...args: string
]: nothing -> any {
    mut reply = {ok: false}
    for _ in 1..$tries {
        $reply = ad $out $name ...$args
        if (do $ready $reply) {
            return $reply
        }
        sleep 500ms
    }
    error make {msg: $'Timed out waiting for ($name): ($reply | to json --raw)'}
}

def evidence [
    out: path
    name: string
    bundle_id: string
    executable: string
] {
    ad $out $'($name)-accessibility' snapshot --app $bundle_id | ignore
    let pid = ^pgrep -x $executable | str trim
    let picker = ^osascript -l JavaScript $PICKER_WINDOW $pid | complete
    if $picker.exit_code != 0 {
        error make {
            msg: $'Could not locate the on-screen picker for ($name): ($picker.stderr)'
        }
    }
    let path = $out | path join $'($name).png'
    let id = $picker.stdout | str trim
    let screenshot = ^screencapture -x -o -l $id $path | complete
    if $screenshot.exit_code != 0 {
        error make {msg: $'Could not capture ($name): ($screenshot.stderr)'}
    }
}

def wait-running [executable: string]: nothing -> bool {
    for _ in 1..20 {
        let running = (^pgrep -x $executable | complete)
        if $running.exit_code == 0 {
            return true
        }
        sleep 500ms
    }
    false
}

def wait-stopped [executable: string]: nothing -> bool {
    for _ in 1..20 {
        let running = (^pgrep -x $executable | complete)
        if $running.exit_code == 1 {
            return true
        }
        sleep 500ms
    }
    false
}
