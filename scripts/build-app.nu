#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

def main [out: path = "result"] {
    let xcode = "/Applications/Xcode.app/Contents/Developer"
    let sdk = $"($xcode)/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk"
    if ($sdk | path exists) {
        with-env {
            DEVELOPER_DIR: $xcode
            SDKROOT: $sdk
        } {
            ^/usr/bin/swift build -c release
        }
    } else {
        ^/usr/bin/swift build -c release
    }

    let binary = ".build/release/patchbay"
    let stripped = $env.TMPDIR? | default "/tmp" | path join "patchbay-release-bin"
    cp $binary $stripped
    ^/usr/bin/strip -x $stripped

    let contents = $out | path join Contents
    let macos = $contents | path join MacOS
    let helpers = $contents | path join Helpers
    let resources = $contents | path join Resources
    rm -rf $out
    mkdir $macos $helpers $resources
    ^install -m 755 $stripped ($macos | path join patchbay)
    rm -f $stripped

    let m1ddc = $env.PATCHBAY_M1DDC? | default (which m1ddc | get 0?.path? | default "")
    if ($m1ddc | is-not-empty) and ($m1ddc | path exists) {
        let helper_dst = $helpers | path join m1ddc
        ^install -m 755 $m1ddc $helper_dst
        ^/usr/bin/codesign --force --sign - $helper_dst
    }

    let version = open VERSION | str trim
    open packaging/Info.plist | str replace --all "@version@" $version | save -f ($contents | path join Info.plist)
    ^/usr/bin/codesign --force --sign - $out
    ^/usr/bin/codesign --verify --deep --strict $out
}
