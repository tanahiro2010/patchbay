#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

use ./bundle.nu plist-value
use ./e2e/driver.nu run-suite
use ./e2e/picker.nu

def main [] { help main }

def 'main run' [app: path, --out: path = 'target/e2e', --record] {
    let version_label = $'Nightly (plist-value $app PatchbayNightlyRevision)'
    if ($version_label | str trim) == Nightly {
        error make {msg: 'Native E2E requires a nightly bundle from nix build .#app'}
    }
    run-suite $app $out --record=$record {|context|
        let context = $context | insert version_label $version_label
        picker audio $context
        picker bluetooth $context
        picker displays $context
        picker shortcuts $context
        picker settings $context
    }
    print 'Native picker and Settings scenarios passed'
}
