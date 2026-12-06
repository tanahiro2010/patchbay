def main [
    binary: path
    helper: path
    licence: path
    notices: path
    plist: path
    app: path
    icon?: path
] {
    let contents = $app | path join Contents
    let executable = $contents | path join MacOS device-switcher
    let helper_path = $contents | path join Helpers m1ddc
    let resources = $contents | path join Resources

    mkdir ($executable | path dirname) ($helper_path | path dirname) $resources
    ^install -m 755 $binary $executable
    ^install -m 755 $helper $helper_path
    ^install -m 644 $licence ($resources | path join m1ddc-LICENSE)
    ^install -m 644 $notices ($resources | path join Third-Party-Notices.txt)
    ^install -m 644 $plist ($contents | path join Info.plist)
    if $icon != null {
        ^install -m 644 $icon ($resources | path join nightly.icns)
        ^/usr/bin/plutil -insert CFBundleIconFile -string nightly ($contents | path join Info.plist)
    }

    for file in [$executable $helper_path] {
        let linkage = ^/usr/bin/otool -L $file | complete
        if $linkage.exit_code != 0 {
            error make {
                msg: $'Could not inspect linkage for ($file): ($linkage.stderr | str trim)'
            }
        }
        if ($linkage.stdout | lines | skip 1 | any {|line| $line | str contains '/nix/store/' }) {
            error make {msg: $'($file) links to the Nix store'}
        }
    }
    ^/usr/bin/codesign --force --sign - $helper_path
    ^/usr/bin/codesign --force --sign - $app
    ^/usr/bin/codesign --verify --deep --strict $app
}
