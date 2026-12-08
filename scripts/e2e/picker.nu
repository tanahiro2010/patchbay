use ./driver.nu [ad poll evidence]
use ../e2e-state.nu [has-match has-text]

const RADIO = 'radiobutton'
const MIC = 'MacBook Pro Microphone Input'
const USB_INPUT = 'USB Audio Interface Input'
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
    route $context closed-lid-mic $MIC false
    route $context closed-lid-usb-input $USB_INPUT true
    evidence $context lid-closed
    press $context open-lid f9
    route $context reopened-lid-usb-input $USB_INPUT true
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

    secondary-click $context open-gated-menu $RADIO $SONY
    menu-item $context gated-menu-open 'Move Up' | ignore
    poll $context.out disconnect-hidden {|reply| $reply.ok and (not (has-match $reply)) } find --app $context.bundle_id --surface menu --name Disconnect --exact --first | ignore
    action $context close-gated-menu --headed press escape

    click $context open-bluetooth-settings button Settings
    click $context enable-disconnection switch 'Bluetooth disconnection'
    click $context close-bluetooth-settings button Settings
    secondary-click $context open-disconnect-menu $RADIO $SONY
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
    poll $context.out title-removed {|reply| $reply.ok and (not (has-match $reply)) } find --app $context.bundle_id --role statictext --name 'Patchbay' --exact --first | ignore
    absent $context footer-removed '⌘J/K'
    absent $context hints-initially-hidden '⌘− ⌘='
    press $context hold-command f10
    present $context volume-shortcuts '⌘− ⌘='
    evidence $context shortcuts-held
    press $context release-command f10
    absent $context hints-hidden-after-release '⌘− ⌘='
}

export def tray [context: record] {
    target $context tray-initially-open button Displays | ignore
    press $context tray-click-closes f1
    poll $context.out tray-panel-closed {|reply| $reply.ok and (not (has-match $reply)) } find --app $context.bundle_id --role button --name Displays --exact --first | ignore
    press $context tray-click-reopens f1
    target $context tray-panel-reopened button Displays | ignore
}

export def displays [context: record] {
    click $context open-displays button Displays
    let name = 'Editing Monitor resolution'
    click $context open-resolutions button $name
    let item = menu-item $context scaled-resolution '3360 × 1400'
    action $context select-resolution click $item
    poll $context.out resolution-applied {|reply| has-text $reply '3360 × 1400, 120 Hz' } find --app $context.bundle_id --role button --name $name --exact --first | ignore
    target $context displays-after-selection button Displays | ignore
    evidence $context display-resolution
    click $context close-displays button Displays
}

export def settings [context: record] {
    click $context open-settings button Settings
    target $context automatic-switch-option switch 'Auto-switch by priority' | ignore
    (click
        $context
        enable-hardware-keys
        switch
        'Hardware keys control the display'
    )
    let allow = 'Allow Patchbay in Accessibility settings'
    click $context allow-hardware-keys button $allow
    poll $context.out hardware-keys-allowed {|reply| $reply.ok and (not (has-match $reply)) } find --app $context.bundle_id --role button --name $allow --exact --first | ignore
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

def secondary-click [
    context: record
    step: string
    role: string
    name: string
] {
    let ref = target $context $'($step)-target' $role $name
    let reply = ad $context.out $'($step)-bounds' get $ref --property bounds
    let data = $reply.data?
    let bounds = [$data.bounds? $data.value? $data] | compact | where {|candidate|
        ($candidate | describe | str starts-with record) and (['x' 'y' 'width' 'height'] | all {|field| $field in ($candidate | columns) })
    } | get --optional 0
    if not $reply.ok or $bounds == null {
        error make {msg: $'Could not read bounds for ($step): ($reply | to json --raw)'}
    }
    let x = $bounds.x + $bounds.width / 2 | math round
    let y = $bounds.y + $bounds.height / 2 | math round
    (action
        $context
        $step
        mouse-click
        --headed
        --button
        right
        $'--xy=($x),($y)'
    )
}

def press [context: record, step: string, key: string] {
    action $context $step press --app $context.bundle_id $key
}

def --wrapped action [context: record, step: string, ...args: string] {
    let reply = ad $context.out $step ...$args
    if not $reply.ok { error make {msg: $'Action ($step) failed: ($reply.error? | to json --raw)'} }
}
