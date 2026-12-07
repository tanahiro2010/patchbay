#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

def main [channel: string, ref: string] {
    let package = match $channel {
        nightly => '.#app'
        stable => {
            if $ref != $'v(open --raw VERSION | str trim)' {
                error make {msg: 'The stable tag must match VERSION'}
            }
            '.#app-stable'
        }
        _ => { error make {msg: $'Unknown release channel ($channel)'} }
    }
    let app = ^nix build $package --no-link --print-out-paths | str trim
    ^$nu.current-exe --no-config-file scripts/bundle-archive.nu ($env.RUNNER_TEMP | path join Patchbay.app.tar.gz) --app $app
}
