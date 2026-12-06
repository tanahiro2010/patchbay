def main [channel: string, ref: string, repo: string] {
    let assets = [
        dist/Device-Switcher-macos-arm64.zip
        dist/Device-Switcher-macos-arm64.dmg
    ]
    match $channel {
        stable => {
            let release = release-state $repo $ref
            if $release == null {
                ^nix run .#changelogithub -- --to $ref --github $repo --output dist/release-notes.md
                ^gh release create $ref --verify-tag --repo $repo --draft --notes-file dist/release-notes.md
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
            if $release == null or $release.isDraft {
                ^gh release edit nightly --repo $repo --draft=false --prerelease --target $ref --notes $'Built from ($ref).'
            } else {
                ^gh release edit nightly --repo $repo --prerelease --notes $'Built from ($ref).'
                ^gh api --method PATCH $'repos/($repo)/git/refs/tags/nightly' -f $'sha=($ref)' -F force=true | ignore
            }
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
