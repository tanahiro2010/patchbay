export def record [out: path, scenario: closure] {
    let logs = $out | path join recording
    mkdir $logs
    let movie = $logs | path join picker-flow.mp4
    let progress = $logs | path join capture.progress
    let errors = $logs | path join capture.stderr
    let published = $out | path join picker-flow.mp4
    rm --force $published $movie $progress $errors
    let started = date now
    job spawn {
        let status = try {
            (^timeout --signal=INT --kill-after=5s 90s
                ffmpeg -nostdin -hide_banner -y
                -f avfoundation -framerate 15 -capture_cursor 1 -capture_mouse_clicks 1
                -i 'Capture screen 0:none' -t 75 -an
                -vf 'scale=1920:1080:force_original_aspect_ratio=decrease:force_divisible_by=2'
                -c:v libx264 -preset veryfast -crf 23 -pix_fmt yuv420p -movflags +faststart
                -map_metadata -1 -progress pipe:1 $movie
                o> $progress e> $errors)
            0
        } catch {|err|
            $err.rendered | ansi strip | save --append $errors
            $err.exit_code? | default 1
        }
        $status | job send 0 --tag 1
    } | ignore
    let scenario_error = try {
        wait-for-frame $progress
        do $scenario
        null
    } catch {|err| $err }
    let elapsed = ((date now) - $started) / 1sec
    let recording_error = try {
        let status = job recv --tag 1 --timeout 95sec
        if $status != 0 { error make {msg: 'Screen recording failed. See recording/capture.stderr.'} }
        let duration = ^ffprobe -v error -show_entries format=duration -of csv=p=0 $movie | str trim | into float
        if $duration < $elapsed { error make {msg: 'The recording ended before the scenario finished'} }
        mv $movie $published
        null
    } catch {|err| $err }
    if $scenario_error != null {
        if $recording_error != null { print --stderr $recording_error.msg }
        error make $scenario_error
    }
    if $recording_error != null { error make $recording_error }
}

def wait-for-frame [progress: path] {
    for _ in 1..150 {
        if ($progress | path exists) and ((open --raw $progress) =~ '(?m)^frame=[1-9]') { return }
        sleep 100ms
    }
    error make {msg: 'Screen recording produced no frames. See recording/capture.stderr.'}
}
