#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

def main [out: path = "result"] {
    ^./scripts/swift.nu build -c release
    let inputs = ^nix build --no-link --print-out-paths .#bundle-inputs | str trim
    let contents = $out | path join Contents
    let executable = $contents | path join MacOS patchbay
    let helper_path = $contents | path join Helpers m1ddc
    let resources = $contents | path join Resources

    rm --recursive --force $out
    mkdir ($executable | path dirname) ($helper_path | path dirname) $resources
    ^install -m 755 .build/release/patchbay $executable
    ^/usr/bin/strip -x $executable
    ^install -m 755 ($inputs | path join m1ddc) $helper_path
    for name in [m1ddc-LICENSE patchbay.icns patchbay-nightly.icns] {
        ^install -m 644 ($inputs | path join $name) ($resources | path join $name)
    }
    let licence = open --raw ($resources | path join m1ddc-LICENSE)
    $"Third-party notices for Patchbay\n\nm1ddc\n\n($licence)" | save ($resources | path join Third-Party-Notices.txt)
    let version = open VERSION | str trim
    open --raw packaging/Info.plist | str replace --all "@version@" $version | save ($contents | path join Info.plist)

    for file in [$executable $helper_path] {
        let linkage = ^/usr/bin/otool -L $file | complete
        let lines = $linkage.stdout | lines
        let header = $lines | get 0? | default ''
        if $linkage.exit_code != 0 or not ($header | str ends-with ':') {
            let diagnostic = [$linkage.stderr $linkage.stdout] | str join | str trim
            error make {msg: $'Could not inspect linkage for ($file): ($diagnostic)'}
        }
        let libraries = $lines | where {|line| $line | str starts-with (char tab) }
        if ($libraries | any {|line| $line | str contains '/nix/store/' }) {
            error make {msg: $'($file) links to the Nix store'}
        }
    }
    ^/usr/bin/codesign --force --sign - $helper_path
    ^/usr/bin/codesign --force --sign - $out
    ^/usr/bin/codesign --verify --deep --strict $out
}
