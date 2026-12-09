#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

use std/assert

const FIXTURES = path self fixtures/picker
const AIRPODS = 'device-Output-AirPods Pro'
const SPEAKERS = 'device-Output-MacBook Pro Speakers'
const STUDIO = 'device-Output-Studio Display'
const MIC = 'device-Input-MacBook Pro Microphone'
const USB_INPUT = 'device-Input-USB Audio Interface'
const SONY_INPUT = 'device-Input-Bluetooth:08-00-27-10-20-30'
const SONY_OUTPUT = 'device-Output-Bluetooth:08-00-27-10-20-30'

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

def a11y-element [tree: record, key: string]: nothing -> record {
    nodes $tree.accessibility | where key? == $key | first
}

def current [tree: record, key: string]: nothing -> bool {
    'checked' in ((a11y-element $tree $key).states? | default [])
}

def selected [tree: record]: nothing -> string {
    (a11y-element $tree audio-devices).activeDescendant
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

def sony-state [tree: record, state: string] {
    for key in [$SONY_INPUT $SONY_OUTPUT] {
        assert equal (a11y-element $tree $key).value $state
    }
}

def has-menu-item [tree: record, id: string]: nothing -> bool {
    ($tree.popupMenu?.items? | default []) | any {|item| $item.id? == $id }
}

def check-redesign [picker: list<string>, dir: path] {
    let graphite = (render
        $picker
        $dir
        graphite
        --scene
        graphite
        --accent
        graphite
        --size
        360x900
    )
    assert equal (selected $graphite) $SPEAKERS
    assert (not (current $graphite $SPEAKERS))
    assert equal (a11y-element $graphite $SPEAKERS).description 'Available. Press Return to switch'
    for direction in [Input Output] {
        let group = a11y-element $graphite $'list-($direction)'
        let radios = $group.children | where role == radio-button
        assert equal (
            $radios
            | where {|item| 'checked' in ($item.states? | default []) }
            | get value
        ) ['In use']
        assert equal $radios.position (seq 1 ($radios | length))
    }
    for obsolete in [
        'Patchbay'
        Current
        '↩'
        '↑↓ ←→'
        '⌘J/K'
        '⌘[ / ⌘]'
        '⌘,'
    ] {
        assert (not (text-is $graphite $obsolete))
    }

    let states = render $picker $dir states --scene states --size 360x900 --at 0.4
    sony-state $states Connecting
    assert (
        $states.elements
        | any {|item| $item.path =~ 'device-Output-Bluetooth:08-00-27-10-20-30/' and $item.loopPhase? != null }
    )
    let failure = a11y-element $states 'device-Output-Bluetooth:08-00-27-10-20-31'
    assert ($failure.value | str starts-with "Couldn't connect: ")
    assert equal $failure.description $failure.value
    assert (not (text-is $states Retry))
    let mic = a11y-element $states $MIC
    assert equal $mic.value 'Lid closed'
    assert equal $mic.description 'Lid closed. MacBook lid is closed'
    assert equal (element $states $MIC).opacity 1
    assert equal (a11y-element $states $AIRPODS).value 'In use, hidden'
    assert (text-is $states Hidden)

    let settings = (render
        $picker
        $dir
        settings
        --scene
        settings
        --theme
        dark
        --accent
        graphite
    )
    assert (current $settings settings-menu-bar-icon-output)
    let login = a11y-element $settings open-at-login
    assert equal [$login.role $login.name] [switch 'Open at login']
    assert (state-is $settings 'Open at login' unchecked)
    assert (not (has-key $settings open-login-items))
    let approval = (render
        $picker
        $dir
        open-at-login
        --scene
        settings
        --at
        1.20
        --tree-at
        '0.30,0.50'
    )
    assert (state-is (frame $dir open-at-login 0) 'Open at login' checked)
    assert (state-is (frame $dir open-at-login 1) 'Open at login' unchecked)
    assert (state-is $approval 'Open at login' unchecked)
    assert (text-is $approval 'Allow Patchbay in Login Items')
    assert (element $approval open-login-items).focused
    let login_settings = a11y-element $approval open-login-items
    assert equal [$login_settings.role $login_settings.name] [button 'Open Login Items settings']
    let auto_update = a11y-element $settings auto-update
    assert equal [$auto_update.role $auto_update.name] [switch 'Install updates automatically']
    assert (state-is $settings 'Install updates automatically' checked)
    assert (text-is $settings 'Up to date')
    let check = a11y-element $settings update-action
    assert equal [$check.role $check.name] [button 'Check for Updates']
    let updates = (render
        $picker
        $dir
        updates
        --scene
        settings
        --at
        0.60
        --tree-at
        '0.30'
    )
    let ready = frame $dir updates 0
    assert (text-is $ready 'Ready: 9.9.9')
    assert equal (a11y-element $ready update-action).name 'Restart to Update'
    assert (state-is $updates 'Install updates automatically' unchecked)
    assert (text-is $updates 'Ready: 9.9.9')
    let opacity = a11y-element $settings panel-opacity
    assert equal [$opacity.role $opacity.name $opacity.value] [slider 'Panel opacity' '66%']
    let frosted = (render
        $picker
        $dir
        panel-opacity
        --scene
        settings
        --theme
        light
        --at
        1.40
        --tree-at
        '0.30,0.50,0.70,1.00'
    )
    let focused = frame $dir panel-opacity 0
    assert (element $focused panel-opacity).focused
    assert equal (a11y-element $focused panel-opacity).value '62%'
    assert equal (a11y-element (frame $dir panel-opacity 1) panel-opacity).value '63%'
    assert equal (a11y-element (frame $dir panel-opacity 2) panel-opacity).value '30%'
    let dragging = frame $dir panel-opacity 3
    let dragged_value = (a11y-element $dragging panel-opacity).range.0
    assert ($dragged_value > 30 and $dragged_value < 93)
    assert equal (a11y-element $frosted panel-opacity).value '93%'
    assert equal (element $frosted frost).fill (element $focused frost).fill
    assert (state-is $settings 'Output device' checked)
    let fixed = render $picker $dir menu-bar-icon --scene settings --at 0.50
    assert (state-is $fixed Default checked)
    assert (state-is $fixed 'Output device' unchecked)
    assert (state-is $settings 'Microphone activity' checked)
    assert (state-is $settings 'Hardware keys control the display' unchecked)
    assert (not (has-key $settings hardware-keys-permission))
    let on_track = $settings.elements | where path =~ '/mic-popups/switch-track$' | first
    assert equal $on_track.fill '#888c94ff'

    let muted = (render
        $picker
        $dir
        hardware-keys
        --at
        2.00
        --tree-at
        '0.70,1.00,1.80'
        --size
        360x900
    )
    let permission = frame $dir hardware-keys 0
    assert (state-is $permission 'Hardware keys control the display' checked)
    assert (has-key $permission hardware-keys-permission)
    assert (text-is $permission 'Needs Accessibility access')
    let allow = a11y-element $permission hardware-keys-allow
    assert equal $allow.role button
    assert equal $allow.name 'Allow Patchbay in Accessibility settings'
    let untrusted = frame $dir hardware-keys 1
    assert (current $untrusted $STUDIO)
    assert equal (a11y-element $untrusted volume-slider-Output).value '65%'
    let trusted = frame $dir hardware-keys 2
    assert (not (has-key $trusted hardware-keys-permission))
    assert equal (a11y-element $trusted volume-slider-Output).value '69%'
    assert (state-is $muted 'Mute Output' checked)

    let native = render $picker $dir hardware-keys-native --at 2.00 --size 360x900
    assert (current $native $AIRPODS)
    assert (not (has-key $native hardware-keys-permission))
    assert equal (a11y-element $native volume-slider-Output).value '65%'
    assert (state-is $native 'Mute Output' unchecked)

    let brightened = render $picker $dir hardware-keys-brightness --at 1.70 --size 360x900
    assert equal (a11y-element $brightened brightness-studio).value '69%'

    let full = render $picker $dir full --scene full --size 360x900
    assert ((element $full audio-panel).rect.3 <= 720)
    let hidden = render $picker $dir hidden-active --at 0.70 --tree-at 0.24
    assert (has-menu-item (frame $dir hidden-active 0) hide)
    assert (current $hidden $AIRPODS)
    assert equal (a11y-element $hidden $AIRPODS).value 'In use, hidden'

    let restored = render $picker $dir external-default --at 0.90 --tree-at 0.20
    let manual = frame $dir external-default 0
    assert (current $manual $STUDIO)
    assert (current $restored $AIRPODS)
    assert equal (outputs $manual).key (outputs $restored).key
    assert equal (selected $manual) (selected $restored)

    let reopened = (render
        $picker
        $dir
        closed-lid
        --at
        1.40
        --tree-at
        '0.62,1.00'
        --size
        360x900
    )
    let open = frame $dir closed-lid 0
    let closed = frame $dir closed-lid 1
    assert (state-is $closed 'Auto-switch by priority' unchecked)
    assert (state-is $closed 'Skip built-in mic when lid is closed' checked)
    assert (current $open $MIC)
    assert equal (a11y-element $closed $MIC).value 'Lid closed'
    assert (not (current $closed $MIC))
    assert (current $closed $USB_INPUT)
    assert (current $closed $AIRPODS)
    assert (current $reopened $USB_INPUT)
    assert equal (a11y-element $reopened $MIC).value Available

    let released = (render
        $picker
        $dir
        shortcuts
        --scene
        graphite
        --size
        360x900
        --at
        1.95
        --tree-at
        '0.10,0.55,0.95,1.07,1.50,1.75'
    )
    let held = frame $dir shortcuts 2
    for hint in ['⌘J ⌘K' '⌘M' '⌘− ⌘=' '⌘[ ⌘]' '⌘,'] {
        assert (text-is $held $hint)
        assert (text-is (frame $dir shortcuts 5) $hint)
        for tree in [
            (frame $dir shortcuts 0)
            (frame $dir shortcuts 1)
            (frame $dir shortcuts 3)
            (frame $dir shortcuts 4)
            $released
        ] {
            assert (not (text-is $tree $hint))
        }
    }
    for key in [
        $SPEAKERS
        row-shortcut-slot
        controls-Output
        volume-slider-Output
        brightness-studio
        resolution-studio
        settings
        audio-panel
    ] {
        assert equal (element $held $key).rect (element $released $key).rect
    }
}

def check-device-list-focus [picker: list<string>, dir: path] {
    let switched = (render
        $picker
        $dir
        device-list-focus
        --scene
        graphite
        --size
        360x900
        --at
        3.75
        --tree-at
        '0.37,0.62,0.98,1.70,2.40,2.75,3.10'
    )
    let frames = 0..6 | each {|index| frame $dir device-list-focus $index }
    let focus_keys = [
        airpods-stereo
        mute-Output
        volume-slider-Output
        volume-slider-Output
        audio-devices
        $MIC
        $MIC
    ]
    for pair in ($frames | zip $focus_keys) {
        assert (element $pair.0 $pair.1).focused
    }
    for tree in ($frames | first 3) {
        assert (current $tree $AIRPODS)
        assert equal (selected $tree) $SPEAKERS
    }
    for tree in ($frames | skip 3) {
        assert (current $tree $STUDIO)
    }
    for tree in ($frames | skip 3 | first 2) {
        assert equal (selected $tree) $STUDIO
    }
    for tree in ($frames | last 2) {
        assert equal (selected $tree) $MIC
    }
    assert (current $switched $STUDIO)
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
    assert equal $output.3 28
    assert equal (selected $sections) $AIRPODS
    assert (
        (bottom $input) <= $input_controls.1 and (bottom $input_controls) <= $output.1 and (bottom $output) <= $output_controls.1
    )

    let airpods = render $picker $dir airpods --at 1.30 --size 360x650 --tree-at 0.40
    let toggled = frame $dir airpods 0
    assert (
        (bottom (element $toggled airpods-controls).rect) <= (element $toggled settings).rect.1
    )
    assert (text-is $toggled 'Checking AirPods…')
    assert (state-is $toggled 'Stereo HFP' checked)
    assert (current $airpods $SPEAKERS)
    assert (not (current $airpods $AIRPODS))
    assert equal (selected $airpods) $SPEAKERS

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
        assert (current $tree $MIC)
    }
    assert (current $down $AIRPODS)
    assert (current $low $SPEAKERS)
    assert equal (outputs $switched).0.key $SPEAKERS
    assert (current $switched $SPEAKERS)
    assert equal (outputs $drag).0.key $AIRPODS
    assert (current $drag $STUDIO)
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
    assert (current $keys $SPEAKERS)
    assert (not (current $keys $AIRPODS))
    assert (has-key $keys $MIC)
    assert (has-key $keys settings-options)
    assert (state-is $keys 'Microphone activity' unchecked)

    let visible = (
        render $picker $dir visibility --scene bluetooth --at 2.80 --size 360x800
        --tree-at '1.00,1.22,1.75'
    )
    let focused = frame $dir visibility 0
    let keyboard_hidden = frame $dir visibility 1
    let hidden = frame $dir visibility 2
    let sony_input = $'visible-($SONY_INPUT)'
    let sony_output = $'visible-($SONY_OUTPUT)'
    let airpods_output = $'visible-($AIRPODS)'

    let rows = (
        $focused.elements
        | where {|item| ($item.key? | default '') | str starts-with 'visibility-device-' }
        | get key
        | str replace 'visibility-device-' ''
    )
    assert equal $rows [
        'MacBook Pro Microphone'
        'Sony Headphones'
        'USB Audio Interface'
        'AirPods Pro'
        'MacBook Pro Speakers'
        'Studio Display'
    ]
    for pair in [
        [$sony_input 'Sony Headphones input']
        [$sony_output 'Sony Headphones output']
    ] {
        let control = a11y-element $focused $pair.0
        assert equal $control.role switch
        assert equal $control.name $pair.1
        assert equal $control.description $'Show ($pair.1) in the list'
        assert (current $focused $pair.0)
    }
    let input_rect = (element $focused $sony_input).rect
    let output_rect = (element $focused $sony_output).rect
    assert equal $input_rect.1 $output_rect.1
    assert ($input_rect.0 < $output_rect.0)
    assert equal (element $focused $'visible-($MIC)').rect.0 $input_rect.0
    let airpods_rect = (element $focused $airpods_output).rect
    assert equal $airpods_rect.0 $output_rect.0
    let airpods_row = element $focused 'visibility-device-AirPods Pro'
    let airpods_switches = (
        $focused.elements
        | where {|item| $item.path | str starts-with $'($airpods_row.path)/' }
        | where {|item| ($item.key? | default '') | str starts-with 'visible-' }
        | get key
    )
    assert equal $airpods_switches [$airpods_output]

    assert (element $focused $sony_output).focused
    assert (has-key $focused $SONY_OUTPUT)
    assert (not (current $keyboard_hidden $sony_output))
    assert (current $keyboard_hidden $sony_input)
    assert (not (has-key $hidden $SONY_OUTPUT))
    assert (has-key $hidden $SONY_INPUT)
    assert (not (has-key $hidden $AIRPODS))
    assert (current $hidden $SPEAKERS)
    assert (state-is $hidden 'AirPods Pro output' unchecked)
    assert (current $visible $airpods_output)
    let restored = (outputs $visible).0
    assert equal $restored.key $AIRPODS
    assert (current $visible $AIRPODS)
    assert equal ($restored.rect.3 | math round) 24
    assert (state-is $visible 'Compact rows' checked)
    assert (
        $visible.elements
        | any {|item| ($item.text? | default '') =~ '^(Version |Nightly )' }
    )

    let volume = render $picker $dir volume --at 1.30 --size 360x650 --tree-at 0.40
    let sliders = frame $dir volume 0
    for direction in [Output Input] {
        assert equal (element $sliders $'volume-slider-($direction)').role slider
    }
    assert (text-is $sliders '72%')
    assert (text-is $volume '31%')
    assert (text-is $volume Muted)
    assert equal (a11y-element $volume volume-slider-Output).value '67%'
    assert (state-is $volume 'Mute Output' checked)

    let ddc = (render
        $picker
        $dir
        unknown-ddc-volume
        --scene
        unknown-ddc-volume
        --at
        0.95
        --tree-at
        '0.15,0.45'
    )
    let unknown = frame $dir unknown-ddc-volume 0
    assert (current $unknown $STUDIO)
    assert equal (element $unknown volume-slider-Output).role slider
    assert equal (element $unknown mute-Output).role button
    assert (state-is $unknown 'Mute Output' checked)
    let unmuted = frame $dir unknown-ddc-volume 1
    assert (not (state-is $unmuted 'Mute Output' checked))
    for tree in [$unknown $unmuted] {
        let slider = a11y-element $tree volume-slider-Output
        assert equal $slider.value 'Volume unknown'
        assert equal $slider.range? null
        assert (text-is $tree '—')
    }
    let readout = (a11y-element $ddc volume-slider-Output).value
    assert ($readout =~ '^[0-9]+%$')
    assert (text-is $ddc $readout)
    assert (not (text-is $ddc '—'))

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
    assert equal (element $brightness resolution-studio).role button
    assert equal (a11y-element $brightness resolution-studio).value '3072 × 1280, 120 Hz'
    assert (text-is $brightness '3072 × 1280 — Default')
    assert (has-key $brightness resolution-desk)
    assert (text-is $brightness '69%')
    assert (text-is $brightness '31%')
    assert (not (has-key $brightness audio-devices))
    assert (has-key $displays audio-devices)
    assert (not (has-key $displays brightness-studio))
    assert (not (has-key $displays resolution-studio))

    let resolution = (render
        $picker
        $dir
        display-resolution
        --scene
        displays
        --size
        360x800
        --at
        1.35
        --tree-at
        '0.25,0.60,1.00'
    )
    let menu = frame $dir display-resolution 0
    for id in [
        3072x1280@6144x2560
        3360x1400@6720x2800
        3840x1600@7680x3200
        6144x2560@6144x2560
    ] {
        assert (has-menu-item $menu $id)
    }
    for id in [1920x1080@3840x2160 1920x1080@1920x1080 640x360@1280x720] {
        assert (not (has-menu-item $menu $id))
    }
    assert equal $menu.popupMenu.selected '3072x1280@6144x2560'
    let picked = frame $dir display-resolution 1
    assert equal (a11y-element $picked resolution-studio).value '3360 × 1400, 120 Hz'
    assert equal $picked.popupMenu? null
    assert equal (frame $dir display-resolution 2).popupMenu.selected '3360x1400@6720x2800'
    assert equal (a11y-element $resolution resolution-studio).value '3360 × 1400, 120 Hz'
    assert equal $resolution.popupMenu? null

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
        1.45
        --tree-at
        '0.72,1.02'
    )
    let disconnected = frame $dir bluetooth 0
    let connecting = frame $dir bluetooth 1
    sony-state $disconnected 'Not connected'
    assert (not (text-is $disconnected Connect))
    assert equal (a11y-element $disconnected $SONY_OUTPUT).description 'Not connected. Double-click or press Return to connect'
    sony-state $connecting Connecting
    sony-state $bluetooth Available
    for tree in [$disconnected $connecting $bluetooth] {
        assert equal (selected $tree) $SONY_OUTPUT
        assert (current $tree $AIRPODS)
    }
    assert (text-is $connecting 'Connecting…')

    let mouse = (render
        $picker
        $dir
        bluetooth-mouse
        --scene
        bluetooth
        --size
        360x900
        --at
        1.65
        --tree-at
        0.34
    )
    let mouse_pending = frame $dir bluetooth-mouse 0
    sony-state $mouse_pending Connecting
    sony-state $mouse Available
    assert (has-key $mouse_pending airpods-controls)
    assert (current $mouse_pending $AIRPODS)
    assert equal (selected $mouse_pending) $AIRPODS
    assert (current $mouse $SPEAKERS)
    assert (not (current $mouse $AIRPODS))
    assert equal (selected $mouse) $SPEAKERS

    let menu = (render
        $picker
        $dir
        bluetooth-menu
        --scene
        bluetooth
        --size
        360x900
        --at
        2.90
        --tree-at
        '0.92,2.08,2.40'
    )
    let gated = frame $dir bluetooth-menu 0
    assert (has-menu-item $gated move-up)
    assert (has-menu-item $gated move-down)
    assert (not (has-menu-item $gated disconnect))
    let enabled = frame $dir bluetooth-menu 1
    let disconnecting = frame $dir bluetooth-menu 2
    assert (has-menu-item $enabled disconnect)
    sony-state $disconnecting Disconnecting
    assert (current $disconnecting $SONY_OUTPUT)
    let fills = [$enabled $disconnecting $menu] | each {|tree|
        $tree.elements
        | where {|item| $item.key? == device-disc and ($item.path | str contains $SONY_OUTPUT) }
        | first
        | get fill
    }
    assert equal $fills.0 $fills.1
    assert ($fills.1 != $fills.2)
    sony-state $menu 'Not connected'

    check-device-list-focus $picker $dir
    check-redesign $picker $dir
    let activity = $dir | path join activity.json
    ^($picker | first) ...($picker | skip 1) --window activity --tree $activity --snap ($dir | path join activity.png)
    assert (text-is (open $activity) 'Microphone in use')
    assert (text-is (open $activity) 'USB Audio Interface')
}
