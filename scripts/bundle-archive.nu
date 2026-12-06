#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

use ./bundle.nu copy-bundle

def main [out: path, --app: path = 'result'] {
    let out = $out | path expand
    mkdir ($out | path dirname)
    let scratch = mktemp --directory
    let failure = try {
        copy-bundle $app ($scratch | path join 'Device Switcher.app')
        ^tar -czf $out -C $scratch 'Device Switcher.app'
        null
    } catch {|err| $err }
    rm --recursive $scratch
    if $failure != null { error make $failure }
}
