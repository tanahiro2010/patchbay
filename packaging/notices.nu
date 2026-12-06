const PLACEHOLDER = '^\s*Copyright.*<[a-z ]+>'

def main [
    output: path
    source: path
    vendor: path
    policy_file: path
    manifest: path
    texts: path
] {
    $env.HOME = $env.TMPDIR
    $env.CARGO_HOME = $env.TMPDIR | path join cargo
    mkdir $env.CARGO_HOME
    cp $vendor ($env.CARGO_HOME | path join config.toml)
    cd $source

    ^cargo-deny --config $policy_file --offline --locked check licenses
    let policy = open --raw $policy_file | from toml
    let third_party = open --raw $manifest | from toml
    let config = mktemp --suffix .toml
    {
        accepted: $policy.licenses.allow
        targets: $policy.graph.targets
        ignore-dev-dependencies: $policy.graph.exclude-dev
        private: {ignore: $policy.licenses.private.ignore}
    } | to toml | save --force $config
    let report = (
        ^cargo-about generate --format json --frozen --fail --config $config --threshold $policy.licenses.confidence-threshold
        | from json
    )
    rm $config

    let holders = $third_party.crate | each {|entry|
        $entry.names | each {|name| {name: $name, copyright: $entry.copyright} }
    } | flatten

    let notices = $report.licenses | each {|licence|
        let crates = $licence.used_by | get crate | uniq-by name version
        let lines = $licence.text | lines
        let templated = $licence.source_path == null and ($lines | any {|line| $line =~ $PLACEHOLDER })
        let copyright = if $templated {
            $crates | each {|crate|
                let entries = $holders | where name == $crate.name
                if ($entries | is-empty) {
                    error make {msg: $'Record the upstream copyright holder for ($crate.name) in packaging/third-party.toml'}
                }
                $entries.0.copyright | each {|line| $'($crate.name): ($line)' }
            } | flatten
        } else { [] }
        let names = $crates | each {|crate| $'($crate.name) ($crate.version)' } | str join ', '
        let text = if $templated { $lines | where {|line| $line !~ $PLACEHOLDER } | str join "\n" } else { $licence.text }
        [$licence.name $'Used by ($names)' '' ...$copyright '' ($text | str trim)] | str join "\n"
    }
    let materials = $third_party.material | each {|entry|
        [$entry.name (open --raw ($texts | path join $entry.file) | str trim)] | str join "\n\n"
    }
    [
        'Third-party notices for Device Switcher'
        ...$notices
        ...$materials
    ] | str join "\n\n" | $in + "\n" | save --force $output
}
