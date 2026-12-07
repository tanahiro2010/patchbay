#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

def main [
    --channel: string
    --identity: string = "Developer ID Application"
    --notarize
    --app: path
    --out: path = "dist"
]: nothing -> record {
    let root = $env.FILE_PWD | path dirname
    cd $root
    let repo = "x-ryoppippi/patchbay"
    let base = cat VERSION | str trim
    let build = ^git rev-list --count HEAD | str trim
    let release = match $channel {
        stable => {
            version: $base
            feed: $"https://github.com/($repo)/releases/latest/download/update.json"
            download: $"https://github.com/($repo)/releases/download/v($base)/Patchbay-macos-arm64.zip"
        }
        nightly => {
            version: $"($base)-nightly.($build)+(^git rev-parse --short HEAD | str trim)"
            feed: $"https://github.com/($repo)/releases/download/nightly/update.json"
            download: $"https://github.com/($repo)/releases/download/nightly/Patchbay-macos-arm64.zip"
        }
        _ => { error make {msg: $"unknown channel: ($channel)"} }
    }

    let built = if $app != null { $app } else {
        ^nix build .#app --no-link --print-out-paths | str trim
    }
    rm --recursive --force $out
    mkdir $out
    let bundle = $out | path join Patchbay.app
    ^/usr/bin/ditto $built $bundle
    ^chmod -R u+w $bundle

    let plist = $bundle | path join Contents/Info.plist
    ^/usr/bin/plutil -replace CFBundleShortVersionString -string $release.version $plist
    ^/usr/bin/plutil -replace CFBundleVersion -string $build $plist
    ^/usr/bin/plutil -insert PatchbayUpdateFeed -string $release.feed $plist
    if $channel == nightly {
        ^/usr/bin/plutil -replace CFBundleIconFile -string patchbay-nightly $plist
    }

    ^/usr/bin/codesign --force --options runtime --timestamp --sign $identity ($bundle | path join Contents/Helpers/m1ddc)
    ^/usr/bin/codesign --force --options runtime --timestamp --entitlements packaging/Entitlements.plist --sign $identity $bundle
    ^/usr/bin/codesign --verify --deep --strict --verbose=2 $bundle

    let zip = $out | path join Patchbay-macos-arm64.zip
    let key = if $notarize { notary-key } else { null }
    if $key != null {
        ^/usr/bin/ditto -c -k --keepParent $bundle $zip
        notarize $zip $key
        ^/usr/bin/xcrun stapler staple $bundle
        ^/usr/sbin/spctl --assess --type execute --verbose=2 $bundle
        rm $zip
    }
    ^/usr/bin/ditto -c -k --keepParent $bundle $zip

    let dmg = $out | path join Patchbay-macos-arm64.dmg
    ^nix shell --inputs-from $root nixpkgs#python3Packages.dmgbuild --command dmgbuild -s packaging/dmg/settings.py -D $"app=($bundle)" -D $"background=(dmg-background)" Patchbay $dmg
    ^/usr/bin/codesign --force --timestamp --sign $identity $dmg
    if $key != null {
        notarize $dmg $key
        ^/usr/bin/xcrun stapler staple $dmg
        ^/usr/sbin/spctl --assess --type open --context context:primary-signature --verbose=2 $dmg
    }

    let feed = {
        version: $release.version
        build: ($build | into int)
        url: $release.download
        sha256: (open --raw $zip | hash sha256)
    }
    $feed | to json | save ($out | path join update.json)
    $feed
}

def dmg-background []: nothing -> string {
    let rendered = ^nix build --no-link --print-out-paths .#dmg-background | str trim
    let tiff = mktemp --suffix .tiff
    ^/usr/bin/tiffutil -cathidpicheck ($rendered | path join background.png) ($rendered | path join background@2x.png) -out $tiff
    $tiff
}

def notary-key []: nothing -> record {
    let key = {
        path: ($env.NOTARY_KEY_PATH? | default "")
        id: ($env.NOTARY_KEY_ID? | default "")
        issuer: ($env.NOTARY_ISSUER? | default "")
    }
    if ($key | values | any { is-empty }) {
        error make {
            msg: "notarising needs NOTARY_KEY_PATH, NOTARY_KEY_ID and NOTARY_ISSUER"
        }
    }
    $key
}

def notarize [file: path, key: record]: nothing -> nothing {
    ^/usr/bin/xcrun notarytool submit $file --key $key.path --key-id $key.id --issuer $key.issuer --wait
}
