#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

use std/assert

const FIXTURES = path self fixtures/picker
const AIRPODS = 'device-Output-AirPods Pro'
const SPEAKERS = 'device-Output-MacBook Pro Speakers'
const STUDIO = 'device-Output-Studio Display'
const MIC = 'device-Input-MacBook Pro Microphone'

def main [binary?: path, --release: path, --status-item-guard: path] {
    let picker = if $binary == null {
        [cargo run --locked --]
    } else {
        [
            timeout
            30s
            ($binary | path expand)
        ]
    }
    let scratch = mktemp --directory
    let failure = try {
        if $status_item_guard != null {
            let tree = $scratch | path join guarded.json
            let guarded = (
                ^timeout 30s env $"DYLD_INSERT_LIBRARIES=($status_item_guard)" $binary --window picker --tree $tree
                | complete
            )
            assert equal $guarded.exit_code 0
            assert (
                $guarded.stderr
                | str contains 'Observing NSStatusBar status item creation'
            )
            assert (has-key (open $tree) $AIRPODS)
        }
        if $release != null {
            check-release $release $scratch
        }
        check-picker $picker $scratch
        null
    } catch {|err| $err }
    rm --recursive $scratch
    if $failure != null { error make $failure }
}

def check-release [binary: path, dir: path] {
    let output = $dir | path join result
    for args in [
        [--window picker --tree $output]
        [--fixture-audio]
        [--snap $output]
        [--html $output]
        [
            --script
            ($FIXTURES | path join keys.json)
        ]
        [--trace $output]
        [--frames 2]
        [--duration 2]
        [--out $output]
        [--video $output]
        [--strip $output]
        [--list-scenes]
        [--first-pixels]
        [--list-windows]
        [--desktop $output]
    ] {
        let result = ^timeout 10s $binary ...$args | complete
        assert equal $result.exit_code 1 $'Expected ($args) to fail without Rune tooling'
        assert ($result.stderr | str contains 'this build has no agent tooling') $result.stderr
    }
}

def --wrapped render [
    picker: list<string>
    dir: path
    name: string
    ...args: string
]: nothing -> record {
    let output = $dir | path join $'($name).json'
    let fixture = $FIXTURES | path join $'($name).json'
    let script = if ($fixture | path exists) { [--script $fixture] } else { [] }
    ^($picker | first) ...($picker | skip 1) --window picker ...$script --tree $output ...$args
    open $output
}

def frame [dir: path, name: string, index: int]: nothing -> record {
    open ($dir | path join $'($name).($index).json')
}

def element [tree: record, key: string]: nothing -> record {
    $tree.elements | where {|item| $item.key? == $key } | first
}

def has-key [tree: record, key: string]: nothing -> bool {
    $tree.elements | any {|item| $item.key? == $key }
}

def bottom [rect: list<number>]: nothing -> number { $rect.1 + $rect.3 }

def outputs [tree: record]: nothing -> table {
    $tree.elements | where {|item| ($item.key? | default '') | str starts-with 'device-Output-' }
}

def current [item: record]: nothing -> bool {
    $item.label | str ends-with ', current'
}

def text-is [tree: record, text: string]: nothing -> bool {
    $tree.elements | any {|item| $item.text? == $text }
}

def nodes [value]: nothing -> list<record> {
    let type = $value | describe
    if ($type | str starts-with record) {
        [
            $value
            ...(
                $value
                | values
                | each {|child| nodes $child }
                | flatten
            )
        ]
    } else if ($type | str starts-with list) or ($type | str starts-with table) {
        $value | each {|child| nodes $child } | flatten
    } else {
        []
    }
}

def state-is [tree: record, name: string, state: string]: nothing -> bool {
    nodes $tree.accessibility | any {|node| $node.name? == $name and $state in ($node.states? | default []) }
}

def sony-rows [tree: record, disconnected: bool]: nothing -> int {
    $tree.elements | where {|item|
        let label = $item.label? | default ''
        ($label | str starts-with 'Sony Headphones') and (($label | str ends-with 'disconnected') == $disconnected)
    } | length
}

def sony-connect-buttons [tree: record]: nothing -> int {
    $tree.elements | where {|item|
        let key = $item.key? | default ''
        ($key | str starts-with 'connect-device-') and ($key | str ends-with '08-00-27-10-20-30')
    } | length
}

def check-picker [picker: list<string>, dir: path] {
    let fixture = ^($picker | first) ...($picker | skip 1) --fixture-audio | from json
    assert (has-key $fixture $AIRPODS)
    let sections = render $picker $dir sections
    let output = (element $sections $AIRPODS).rect
    let input = (element $sections $MIC).rect
    let input_controls = (element $sections controls-Input).rect
    let output_controls = (element $sections controls-Output).rect
    assert equal [$output.0 $output.2] [$input.0 $input.2]
    assert equal $output.3 32
    assert (
        (bottom $input) <= $input_controls.1 and (bottom $input_controls) <= $output.1 and (bottom $output) <= $output_controls.1
    )

    let airpods = render $picker $dir airpods --at 1.05 --size 360x650 --tree-at 0.40
    let toggled = frame $dir airpods 0
    assert (
        (bottom (element $toggled airpods-controls).rect) <= (element $toggled settings).rect.1
    )
    assert (text-is $toggled 'Checking AirPods…')
    assert (state-is $toggled 'Stereo HFP' checked)
    assert (not (has-key $airpods airpods-controls))

    let drag = (render
        $picker
        $dir
        drag
        --at
        2.40
        --size
        360x600
        --tree-at
        0.50,1.15,1.35,1.90
    )
    let down = frame $dir drag 0
    let low = frame $dir drag 1
    let switched = frame $dir drag 2
    let up = frame $dir drag 3
    for tree in [$down $low] {
        let rows = outputs $tree
        assert equal $rows.key [$SPEAKERS $STUDIO $AIRPODS]
        assert (current $rows.2)
        assert (current (element $tree $MIC))
    }
    assert equal (outputs $switched).0.key $SPEAKERS
    assert (current (outputs $switched).0)
    assert equal (outputs $drag).0.key $AIRPODS
    assert (current (outputs $drag).0)
    let positions = [$sections $down $low $up $drag] | each {|tree| (element $tree $AIRPODS).rect.1 }
    assert ($positions.0 < $positions.1 and $positions.1 < $positions.2)
    assert ($positions.4 < $positions.3 and $positions.3 < $positions.2)
    assert equal $positions.0 $positions.4

    let keys = (render
        $picker
        $dir
        keys
        --at
        2.45
        --size
        360x550
        --tree-at
        1.00,1.20
        --snap
        ($dir | path join picker.png)
    )
    assert equal (outputs (frame $dir keys 0)).key [$SPEAKERS $AIRPODS $STUDIO]
    assert equal (outputs (frame $dir keys 1)).key [$AIRPODS $SPEAKERS $STUDIO]
    let rows = outputs $keys
    assert equal $rows.key [$SPEAKERS $AIRPODS $STUDIO]
    assert (current $rows.0)
    assert (not (current $rows.1))
    assert (has-key $keys $MIC)
    assert (has-key $keys settings-options)
    assert (state-is $keys 'Microphone activity' unchecked)

    let visible = render $picker $dir visibility --at 2.55 --size 360x800 --tree-at 1.45
    let hidden = frame $dir visibility 0
    assert (not (has-key $hidden $AIRPODS))
    assert (current (element $hidden $SPEAKERS))
    assert (state-is $hidden 'AirPods Pro (Output)' unchecked)
    let restored = (outputs $visible).0
    assert equal $restored.key $AIRPODS
    assert (current $restored)
    assert equal ($restored.rect.3 | math round) 26
    assert (state-is $visible 'Compact rows' checked)
    assert (state-is $visible '11 point device text' checked)
    assert (
        $visible.elements
        | any {|item| ($item.text? | default '') =~ '^(Version |Nightly )' }
    )

    let volume = render $picker $dir volume --at 1.30 --size 360x650 --tree-at 0.40
    let sliders = frame $dir volume 0
    for direction in [Output Input] {
        assert equal (element $sliders $'volume-slider-($direction)').role slider
    }
    assert (text-is $sliders '74%')
    assert (text-is $volume '69%')
    assert (text-is $volume '29%')
    assert equal (element $volume mute-Output).label 'Unmute Output'

    let displays = (render
        $picker
        $dir
        displays
        --scene
        displays
        --size
        360x800
        --at
        1.50
        --tree-at
        0.28
    )
    let brightness = frame $dir displays 0
    assert equal (element $brightness brightness-studio).role slider
    assert (text-is $brightness '69%')
    assert (text-is $brightness '31%')
    assert (not (has-key $brightness audio-devices))
    assert (has-key $displays audio-devices)
    assert (not (has-key $displays brightness-studio))
    let display_keys = (render
        $picker
        $dir
        display-keys
        --scene
        displays
        --size
        360x800
        --at
        1.30
    )
    assert (text-is $display_keys '69%')
    assert (text-is $display_keys '26%')

    let bluetooth = (render
        $picker
        $dir
        bluetooth
        --scene
        bluetooth
        --size
        360x900
        --at
        0.85
        --tree-at
        0.40
    )
    assert equal (sony-rows (frame $dir bluetooth 0) true) 2
    assert equal (sony-rows $bluetooth false) 2
    let mouse = (render
        $picker
        $dir
        bluetooth-mouse
        --scene
        bluetooth
        --size
        360x900
        --at
        1.30
        --tree-at
        0.70
    )
    let mouse_pending = frame $dir bluetooth-mouse 0
    assert equal (sony-rows $mouse_pending false) 2
    assert equal (sony-rows $mouse false) 2
    assert (has-key $mouse_pending airpods-controls)
    assert (current (element $mouse_pending $AIRPODS))

    let menu = (render
        $picker
        $dir
        bluetooth-menu
        --scene
        bluetooth
        --size
        360x900
        --at
        2.00
        --tree-at
        0.60
    )
    assert equal (sony-connect-buttons (frame $dir bluetooth-menu 0)) 0
    assert equal (sony-connect-buttons $menu) 2

    let activity = $dir | path join activity.json
    ^($picker | first) ...($picker | skip 1) --window activity --tree $activity --snap ($dir | path join activity.png)
    assert (text-is (open $activity) 'MICROPHONE IN USE')
    assert (text-is (open $activity) 'USB Audio Interface')
}
