def main [channel: string, ref: string, repo: string] {
    let assets = [
        dist/Patchbay-macos-arm64.zip
        dist/Patchbay-macos-arm64.dmg
    ]
    match $channel {
        stable => {
            let release = release-state $repo $ref
            if $release == null {
                ^nix run .#changelogithub -- --to $ref --github $repo --output dist/release-notes.md
                ^gh release create $ref --verify-tag --repo $repo --draft --title $ref --notes-file dist/release-notes.md
            }
            ^gh release upload $ref ...$assets --clobber --repo $repo
            if $release == null or $release.isDraft {
                ^gh release edit $ref --repo $repo --draft=false
            }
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
    let result = ^gh release view $ref --repo $repo --json isDraft | complete
    if $result.exit_code == 0 { return ($result.stdout | from json) }
    if ($result.stderr | str trim) == 'release not found' { return null }
    error make {msg: $result.stderr}
}
