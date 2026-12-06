const PICKER_WINDOW = path self ../picker-window.js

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
