#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

def --wrapped main [...args: string] {
    let xcode = "/Applications/Xcode.app/Contents/Developer"
    let sdk = $"($xcode)/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk"
    if ($sdk | path exists) {
        with-env {
            DEVELOPER_DIR: $xcode
            SDKROOT: $sdk
        } {
            ^/usr/bin/swift ...$args
        }
    } else {
        ^/usr/bin/swift ...$args
    }
}
