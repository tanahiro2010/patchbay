#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

const CASKS = path self ../packaging/homebrew/Casks

export def stable-cask [template: string, feed: record, tag: string]: nothing -> string {
    let version = $tag | str replace --regex '^v' ''
    if $feed.version? != $version {
        error make {msg: $"update.json names version ($feed.version?), not ($version)"}
    }
    if ($feed.sha256? | describe) != string or ($feed.sha256 !~ '^[0-9a-f]{64}$') {
        error make {msg: "update.json has no SHA-256 checksum"}
    }
    let lines = $template | lines
    if ($lines | any {|line| $line =~ '^\s*(version|sha256)\s' }) {
        error make {
            msg: "the stable cask template must leave version and sha256 to the release"
        }
    }
    if ($lines | first) != 'cask "patchbay" do' {
        error make {msg: "the stable cask template must open with its cask block"}
    }
    [
        ($lines | first)
        $'  version "($version)"'
        $'  sha256 "($feed.sha256)"'
        ""
        ...($lines | skip 1)
    ] | str join "\n" | $in + "\n"
}

export def cask [channel: string, ref: string, feed?: record]: nothing -> record {
    match $channel {
        stable => {
            path: "Casks/patchbay.rb"
            content: ((stable-cask
                (open --raw ($CASKS | path join patchbay.rb))
                $feed
                $ref
            ))
            message: $"feat\(patchbay\): update to ($feed.version)"
        }
        nightly => {
            path: "Casks/patchbay@nightly.rb"
            content: (open --raw ($CASKS | path join patchbay@nightly.rb))
            message: $"chore\(patchbay@nightly\): sync with Patchbay ($ref | str substring 0..<7)"
        }
        _ => { error make {msg: $"unknown channel: ($channel)"} }
    }
}

def --wrapped gh-json [...args: string]: nothing -> any {
    let result = ^gh ...$args | complete
    if $result.exit_code != 0 {
        error make {msg: $"gh ($args | str join ' ') failed: ($result.stderr | str trim)"}
    }
    $result.stdout | from json
}

def published [channel: string, repo: string]: nothing -> string {
    match $channel {
        stable => (gh-json release view --repo $repo --json tagName).tagName
        nightly => (gh-json api $"repos/($repo)/commits/nightly").sha
        _ => { error make {msg: $"unknown channel: ($channel)"} }
    }
}

def publish [tap: string, cask: record] {
    let existing = gh-json api $"repos/($tap)/contents/($cask.path)"
    if ($existing.content | str replace --all "\n" "" | decode base64 | decode) == $cask.content {
        print $"($cask.path) in ($tap) is already up to date"
        return
    }
    let put = {
        message: $cask.message
        content: ($cask.content | encode base64)
        sha: $existing.sha
    } | to json | ^gh api --method PUT $"repos/($tap)/contents/($cask.path)" --input - | complete
    if $put.exit_code != 0 {
        error make {
            msg: $"Couldn't update ($cask.path) in ($tap): ($put.stderr | str trim)"
        }
    }
    print $"Updated ($cask.path) in ($tap)"
}

def main [
    channel: string
    repo: string
    ref: string
    --tap: string = "x-ryoppippi/homebrew-tap"
] {
    let latest = published $channel $repo
    if $latest != $ref {
        print $"::notice title=Homebrew tap::($ref) is no longer the published ($channel) build \(($latest) is\); leaving the tap alone"
        return
    }
    let feed = if $channel == stable {
        let download = ^gh release download $ref --repo $repo --pattern update.json --output - | complete
        if $download.exit_code != 0 {
            error make {
                msg: $"Couldn't download update.json for ($ref): ($download.stderr | str trim)"
            }
        }
        $download.stdout | from json
    }
    let tap_token = if "TAP_TOKEN" in $env { {GH_TOKEN: $env.TAP_TOKEN} } else { {} }
    with-env $tap_token { publish $tap (cask $channel $ref $feed) }
}
