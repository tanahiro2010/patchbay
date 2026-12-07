#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

def main [channel: string, ref: string, repo: string] {
    let assets = [
        dist/Patchbay-macos-arm64.zip
        dist/Patchbay-macos-arm64.dmg
    ]
    match $channel {
        stable => {
            let release = release-state $repo $ref
            if $release != null and not $release.isDraft {
                let missing = $assets | where {|asset| ($asset | path basename) not-in $release.assets.name }
                if ($missing | is-not-empty) {
                    ^gh release upload $ref ...$missing --repo $repo
                }
                return
            }
            if $release == null {
                ^nix run .#changelogithub -- --to $ref --github $repo --draft
            }
            ^gh release upload $ref ...$assets --clobber --repo $repo
            ^gh release edit $ref --repo $repo --draft=false
        }
        nightly => {
            let release = release-state $repo nightly
            if $release == null {
                ^gh release create nightly --repo $repo --draft --prerelease --title Nightly --notes ''
            }
            ^gh release upload nightly ...$assets --clobber --repo $repo
            let current_names = $assets | path basename
            let published = ^gh release view nightly --repo $repo --json assets | from json
            for asset in ($published.assets | where name not-in $current_names) {
                ^gh release delete-asset nightly --repo $repo --yes -- $asset.name
            }
            if $release == null or $release.isDraft {
                ^gh release edit nightly --repo $repo --draft=false --target $ref
            } else {
                ^gh api --method PATCH $'repos/($repo)/git/refs/tags/nightly' -f $'sha=($ref)' -F force=true o> /dev/null
            }
            ^gh release edit nightly --repo $repo --prerelease --notes $'Built from ($ref).'
        }
        _ => { error make {msg: $'Unknown release channel ($channel)'} }
    }
}

def release-state [repo: string, ref: string] {
    let result = ^gh release view $ref --repo $repo --json isDraft,assets | complete
    if $result.exit_code == 0 { return ($result.stdout | from json) }
    if ($result.stderr | str trim) == 'release not found' { return null }
    error make {msg: $result.stderr}
}
