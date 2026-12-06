use ./driver.nu [ad poll evidence]
use ../e2e-state.nu [has-match has-text]

const RADIO = 'radiobutton'
const MIC = 'MacBook Pro Microphone Input'
const AIRPODS = 'AirPods Pro Output'
const SPEAKERS = 'MacBook Pro Speakers Output'
const STUDIO = 'Studio Display Output'
const SONY = 'Sony Headphones Output'

export def audio [context: record] {
    route $context initial-mic $MIC true
    route $context initial-airpods $AIRPODS true
    route $context initial-studio $STUDIO false

    click $context airpods-stereo switch 'Stereo HFP'
    poll $context.out stereo-enabled {|reply| has-match $reply } find --app $context.bundle_id --role switch --name 'Stereo HFP' --exact --state checked --first | ignore
    evidence $context airpods-controls

    click $context select-speakers $RADIO $SPEAKERS
    poll $context.out selected-speakers {|reply| has-match $reply } find --app $context.bundle_id --role $RADIO --name $SPEAKERS --state focused --state 'checked=false' --exact --first | ignore
    route $context airpods-after-selection $AIRPODS true
    target $context stereo-after-selection switch 'Stereo HFP' | ignore
    evidence $context selected-speakers

    press $context manual-switch return
    route $context speakers-after-return $SPEAKERS true
    press $context manual-external-switch f8
    route $context studio-external-default $STUDIO true
    press $context automatic-on cmd+t
    press $context priority-external-switch f8
    route $context restored-priority $AIRPODS true
    route $context studio-after-priority $STUDIO false
    evidence $context restored-priority
    press $context automatic-off cmd+t

    press $context closed-lid f9
    present $context lid-status 'Lid closed'
    evidence $context lid-closed
    press $context open-lid f9
}

export def bluetooth [context: record] {
    let sony = target $context sony-disconnected $RADIO $SONY
    action $context connect-double-click --headed double-click $sony
    present $context pending-double-click 'Connecting…'
    evidence $context connecting-double-click
    absent $context connected-double-click 'Connecting…'
    route $context airpods-after-double-click $AIRPODS true
    poll $context.out selection-after-double-click {|reply| has-match $reply } find --app $context.bundle_id --role $RADIO --name $SPEAKERS --state focused --exact --first | ignore
    evidence $context connected-double-click

    let sony = target $context sony-connected $RADIO $SONY
    action $context open-gated-menu --headed right-click $sony
    menu-item $context gated-menu-open 'Move Up' | ignore
    poll $context.out disconnect-hidden {|reply| $reply.ok and (not (has-match $reply)) } find --app $context.bundle_id --surface menu --name Disconnect --exact --first | ignore
    action $context close-gated-menu --headed press escape

    click $context open-bluetooth-settings button Settings
    click $context enable-disconnection switch 'Bluetooth disconnection'
    click $context close-bluetooth-settings button Settings
    let sony = target $context sony-disconnectable $RADIO $SONY
    action $context open-disconnect-menu --headed right-click $sony
    let disconnect = menu-item $context disconnect-visible Disconnect
    action $context disconnect click $disconnect
    present $context pending-disconnection 'Disconnecting…'
    absent $context disconnected 'Disconnecting…'
    evidence $context disconnected

    click $context select-disconnected-sony $RADIO $SONY
    press $context connect-return return
    present $context pending-return 'Connecting…'
    evidence $context connecting-return
    absent $context connected-return 'Connecting…'
    route $context airpods-after-return $AIRPODS true
    poll $context.out selection-after-return {|reply| has-match $reply } find --app $context.bundle_id --role $RADIO --name $SONY --state focused --state 'checked=false' --exact --first | ignore
    press $context select-connected-sony return
    route $context sony-after-switch $SONY true
    evidence $context connected-return
}

export def shortcuts [context: record] {
    poll $context.out title-removed {|reply| $reply.ok and (not (has-match $reply)) } find --app $context.bundle_id --role statictext --name 'Device Switcher' --exact --first | ignore
    absent $context footer-removed '⌘J/K'
    absent $context hints-initially-hidden '⌘− ⌘='
    # The fixture sends modifier changes through Rune's hook without holding a global key.
    press $context hold-command f10
    present $context volume-shortcuts '⌘− ⌘='
    evidence $context shortcuts-held
    press $context release-command f19
    absent $context hints-hidden-after-release '⌘− ⌘='
}

export def settings [context: record] {
    click $context open-settings button Settings
    target $context automatic-switch-option switch 'Auto-switch by priority' | ignore
    present $context version-label $context.version_label
    click $context open-shortcut-reference button 'Keyboard Shortcuts'
    present $context reorder-reference '⌘J ⌘K'
    evidence $context settings-version
}

def route [
    context: record
    step: string
    name: string
    checked: bool
] {
    poll $context.out $step {|reply| has-match $reply } find --app $context.bundle_id --role $RADIO --name $name --state $'checked=($checked)' --exact --first | ignore
}

def present [context: record, step: string, text: string] {
    poll $context.out $step {|reply| has-text $reply $text } find --app $context.bundle_id --role statictext --name $text --exact --first | ignore
}

def absent [context: record, step: string, text: string] {
    poll $context.out $step {|reply| $reply.ok and (not (has-match $reply)) } find --app $context.bundle_id --role statictext --name $text --exact --first | ignore
}

def menu-item [context: record, step: string, name: string]: nothing -> string {
    let result = poll $context.out $step {|reply| $reply.ok and $reply.data?.match?.ref_id? != null } find --app $context.bundle_id --surface menu --name $name --exact --first
    $result.data.match.ref_id
}

def target [
    context: record
    step: string
    role: string
    name: string
]: nothing -> string {
    let result = poll $context.out $step {|reply| $reply.ok and $reply.data?.match?.ref_id? != null } find --app $context.bundle_id --role $role --name $name --exact --first
    $result.data.match.ref_id
}

def click [
    context: record
    step: string
    role: string
    name: string
] {
    let ref = target $context $'($step)-target' $role $name
    action $context $step click $ref
}

def press [context: record, step: string, key: string] {
    (action
        $context
        $step
        --headed
        press
        --window-id
        (picker-window $context $step)
        $key
    )
}

# Rune keeps a second, hidden window for the same app, so a headed key press must name the picker's window.
def picker-window [context: record, step: string]: nothing -> string {
    let windows = ad $context.out $'($step)-windows' list-windows --app $context.bundle_id
    if not $windows.ok {
        error make {
            msg: $'Could not list windows for ($step): ($windows.error? | to json --raw)'
        }
    }
    let picker = $windows.data | where {|window|
        let found = ad $context.out $'($step)-window-($window.id)' find --window-id $window.id --role $RADIO --first
        has-match $found
    }
    if ($picker | length) != 1 {
        error make {
            msg: $'Expected one picker window for ($step), found ($picker | length)'
        }
    }
    $picker.0.id
}

def --wrapped action [context: record, step: string, ...args: string] {
    let reply = ad $context.out $step ...$args
    if not $reply.ok { error make {msg: $'Action ($step) failed: ($reply.error? | to json --raw)'} }
}
