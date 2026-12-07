#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell nixpkgs#python3Packages.dmgbuild --command nu --no-config-file

use ./bundle.nu [copy-bundle stamp-version]

const SETTINGS = path self ../packaging/dmg/settings.py
const ENTITLEMENTS = path self ../packaging/Entitlements.plist

def main [
    channel: string
    --app: path
    --out: path = 'dist'
    --identity: string = '-'
    --build: int
    --notarize
    --notary-keychain: path
] {
    if $notary_keychain != null and $notarize {
        error make {msg: '--notary-keychain and --notarize are mutually exclusive'}
    }
    let package = match $channel {
        nightly => 'app'
        stable => 'app-stable'
        _ => { error make {msg: $'Unknown release channel ($channel)'} }
    }
    let built = if $app == null {
        ^nix build $'.#($package)' --no-link --print-out-paths | str trim
    } else {
        $app | path expand
    }
    let credentials = if $notary_keychain != null {
        [--keychain-profile patchbay --keychain $notary_keychain]
    } else if $notarize {
        [
            --key
            $env.NOTARY_KEY_PATH
            --key-id
            $env.NOTARY_KEY_ID
            --issuer
            $env.NOTARY_ISSUER
        ]
    } else {
        []
    }
    let plist = ^/usr/bin/plutil -convert json -o - ($built | path join Contents Info.plist) | from json
    let revision = $plist.PatchbayNightlyRevision? | default ''
    if ($channel == nightly) != ($revision != '') {
        error make {msg: $'The app bundle does not match the ($channel) channel'}
    }
    let build = if $build == null {
        ^git rev-list --count HEAD | str trim | into int
    } else {
        $build
    }
    let version = open --raw VERSION | str trim
    let out = $out | path expand
    mkdir $out
    let scratch = mktemp --directory
    let bundle = $scratch | path join 'Patchbay.app'
    let zip = $scratch | path join Patchbay-macos-arm64.zip
    let dmg = $scratch | path join Patchbay-macos-arm64.dmg
    let failure = try {
        copy-bundle $built $bundle
        stamp-version ($bundle | path join Contents Info.plist) $version $build $revision
        let signing = if $identity == '-' { [] } else { [--timestamp --options runtime] }
        ^/usr/bin/codesign --force ...$signing --sign $identity ($bundle | path join Contents Helpers m1ddc)
        ^/usr/bin/codesign --force ...$signing --entitlements $ENTITLEMENTS --sign $identity $bundle
        ^/usr/bin/codesign --verify --deep --strict $bundle
        if ($credentials | is-not-empty) {
            ^/usr/bin/ditto -c -k --sequesterRsrc --keepParent $bundle $zip
            notarize $zip $credentials
            ^/usr/bin/xcrun stapler staple $bundle
            ^/usr/sbin/spctl --assess --type execute $bundle
            rm $zip
        }
        ^/usr/bin/ditto -c -k --sequesterRsrc --keepParent $bundle $zip
        ^dmgbuild -s $SETTINGS -D $'app=($bundle)' 'Patchbay' $dmg
        let timestamp = if $identity == '-' { [] } else { [--timestamp] }
        ^/usr/bin/codesign --force ...$timestamp --sign $identity $dmg
        ^/usr/bin/codesign --verify --strict $dmg
        if ($credentials | is-not-empty) {
            notarize $dmg $credentials
            ^/usr/bin/xcrun stapler staple $dmg
            ^/usr/sbin/spctl --assess --type open --context context:primary-signature $dmg
        }
        mv --force $zip $dmg $out
        null
    } catch {|err| $err }
    rm --recursive $scratch
    if $failure != null { error make $failure }
}

def notarize [file: path, credentials: list<string>] {
    ^/usr/bin/xcrun notarytool submit $file ...$credentials --wait
}
