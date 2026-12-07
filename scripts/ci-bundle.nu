#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

use std/assert
use ./bundle.nu [copy-bundle plist-value]

def main [app: path, directory: path] {
    assert equal (plist-value $app LSUIElement) 'true'
    assert equal (plist-value $app CFBundleDisplayName) 'Patchbay'
    let executable = $app | path join Contents MacOS (plist-value $app CFBundleExecutable)
    ^test -x $executable
    let bytes = ^/usr/bin/stat -f %z $executable | str trim
    $"### App size\n\nExecutable ($bytes) bytes\n" | save --append $env.GITHUB_STEP_SUMMARY

    let copy = $directory | path join 'Patchbay.app'
    copy-bundle $app $copy
    ^ditto -c -k --sequesterRsrc --keepParent $copy ($directory | path join Patchbay-macos-arm64.zip)
}
