use std/assert

const PUBLISH = path self ../publish-release.nu
const STUBS = path self bin

def main [] {
    let previous = [
        Device-Switcher-macos-arm64.zip
        Device-Switcher-macos-arm64.dmg
        obsolete.txt
    ]
    let assets = mktemp --suffix .json
    $env.PATH = [
        $STUBS
        ($nu.current-exe | path dirname)
    ]
    $env.TEST_ASSETS = $assets
    $previous | save --force $assets

    $env.FAIL_UPLOAD = 'yes'
    let failed = ^$nu.current-exe --no-config-file $PUBLISH nightly revision fixture/repo | complete
    assert ($failed.exit_code != 0)
    assert equal (open $assets) $previous

    $env.FAIL_UPLOAD = 'no'
    ^$nu.current-exe --no-config-file $PUBLISH nightly revision fixture/repo
    let published = open $assets | sort
    rm $assets
    assert equal $published [Patchbay-macos-arm64.dmg Patchbay-macos-arm64.zip]
}
