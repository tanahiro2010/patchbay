#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

use ./bundle.nu plist-value
use ./e2e/driver.nu run-suite
use ./e2e/picker.nu

def main [] { help main }

def 'main run' [app: path, --out: path = 'target/e2e', --record] {
    let version_label = version-label (plist-value $app CFBundleShortVersionString)
    run-suite $app $out --record=$record {|context|
        let context = $context | insert version_label $version_label
        picker audio $context
        picker bluetooth $context
        picker displays $context
        picker shortcuts $context
        picker settings $context
        picker tray $context
    }
    print 'Native picker and Settings scenarios passed'
}

def version-label [version: string]: nothing -> string {
    let nightly = $version | parse --regex '-nightly\.\d+\+(?<revision>[0-9a-f]+)$' | get revision?.0?
    if $nightly == null { $'Version ($version)' } else { $'Nightly ($nightly)' }
}
