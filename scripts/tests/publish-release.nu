#!/usr/bin/env nix
#! nix shell --inputs-from ../.. nixpkgs#nushell --command nu --no-config-file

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
    assert equal $published [Patchbay-macos-arm64.dmg Patchbay-macos-arm64.zip]

    $env.GITHUB_TOKEN = 'fixture'
    $env.TEST_COMMANDS = mktemp
    let view = [
        gh
        release
        view
        v1.2.3
        --repo
        fixture/repo
        --json
        'isDraft,assets'
    ]
    let changelog = [
        nix
        run
        .#changelogithub
        --
        --to
        v1.2.3
        --github
        fixture/repo
        --draft
    ]
    let upload = [
        gh
        release
        upload
        v1.2.3
        dist/Patchbay-macos-arm64.zip
        dist/Patchbay-macos-arm64.dmg
        --clobber
        --repo
        fixture/repo
    ]
    let publish = [
        gh
        release
        edit
        v1.2.3
        --repo
        fixture/repo
        --draft=false
    ]

    $env.FAIL_CHANGELOG = 'yes'
    $env.TEST_RELEASE_STATE = 'error'
    check-stable [$view] --fails
    $env.TEST_RELEASE_STATE = 'missing'
    check-stable [$view $changelog] --fails

    $env.FAIL_CHANGELOG = 'no'
    $env.FAIL_UPLOAD = 'yes'
    check-stable [$view $changelog $upload] --fails
    $env.FAIL_UPLOAD = 'no'
    check-stable [$view $changelog $upload $publish]
    $env.TEST_RELEASE_STATE = 'draft'
    check-stable [$view $upload $publish]
    $env.TEST_RELEASE_STATE = 'published'
    check-stable [$view]
    [Patchbay-macos-arm64.zip] | save --force $assets
    check-stable [
        $view
        [
            gh
            release
            upload
            v1.2.3
            dist/Patchbay-macos-arm64.dmg
            --repo
            fixture/repo
        ]
    ]
    check-stable [$view]
    rm $assets $env.TEST_COMMANDS
}

def check-stable [expected: list<any>, --fails] {
    '' | save --force $env.TEST_COMMANDS
    let result = ^$nu.current-exe --no-config-file $PUBLISH stable v1.2.3 fixture/repo | complete
    assert equal ($result.exit_code != 0) $fails
    assert equal (open --raw $env.TEST_COMMANDS | lines | each { from json }) $expected
}
