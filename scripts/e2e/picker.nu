use ./driver.nu [ad poll evidence]
use ../e2e-state.nu [has-match has-text]

export def audio [context: record] {
    let out = $context.out
    let app = $context.bundle_id
    for device in [
        'MacBook Pro Microphone Input, current'
        'USB Audio Interface Input'
        'AirPods Pro Output, current'
        'Studio Display Output'
    ] {
        poll $out $device {|reply| has-match $reply } find --app $app --role button --name $device --exact --first | ignore
    }

    click $context airpods-stereo switch 'Stereo HFP'
    poll $out stereo-enabled {|reply| has-match $reply } find --app $app --role switch --name 'Stereo HFP' --exact --state checked --first | ignore
    evidence $context airpods-controls

    click $context select-speakers button 'MacBook Pro Speakers Output'
    poll $out selected-speakers {|reply| $reply.ok and $reply.data?.match? == null } find --app $app --role switch --name 'Stereo HFP' --exact --first | ignore
    poll $out current-airpods-after-selection {|reply| has-match $reply } find --app $app --role button --name 'AirPods Pro Output, current' --exact --first | ignore
    evidence $context selected-speakers
}

export def settings [context: record] {
    click $context open-settings button Settings
    poll $context.out automatic-switch-option {|reply| has-match $reply } find --app $context.bundle_id --role switch --name 'Auto-switch by priority' --exact --first | ignore
    poll $context.out version-label {|reply| has-text $reply $context.version_label } find --app $context.bundle_id --role statictext --name $context.version_label --exact --first | ignore
    evidence $context settings-version
}

def click [
    context: record
    action: string
    role: string
    name: string
] {
    let target = poll $context.out $'($action)-target' {|reply| $reply.ok and $reply.data?.match?.ref_id? != null } find --app $context.bundle_id --role $role --name $name --exact --first
    let clicked = ad $context.out $action click $target.data.match.ref_id
    if not $clicked.ok { error make {msg: $'Could not click ($name): ($clicked.error? | to json --raw)'} }
}
