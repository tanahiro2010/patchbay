#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell nixpkgs#oxipng --command nu --no-config-file

export const MANIFEST = path self docs-images.toml
const ROOT = path self ..
const THEMES = [light dark]

def main [binary?: path, --only: string, --out: path = "docs/images"]: nothing -> table {
    cd $ROOT
    let manifest = open $MANIFEST
    let images = $manifest.image | where {|image| $only == null or ($image.name | str contains $only) }
    if ($images | is-empty) {
        error make {msg: $"nothing in ($MANIFEST | path basename) matches ($only)"}
    }
    let app = if $binary == null {
        ^./scripts/swift.nu build
        ".build/debug/patchbay"
    } else {
        $binary | path expand
    }
    let scratch = mktemp --directory
    let failure = try {
        ^$app --render $scratch
        let names = $images | each {|image| image-paths $image | path basename } | flatten
        let pngs = $names | each {|name| $scratch | path join $name }
        ^oxipng --quiet --opt 4 --strip safe ...$pngs
        mkdir $out
        for name in $names {
            cp ($scratch | path join $name) ($out | path join $name)
        }
        if $only == null and $out == "docs/images" {
            let expected = $images | each {|image| image-paths $image } | flatten | path expand
            glob docs/images/**/*.png | where {|file| $file not-in $expected } | each {|file| rm $file }
        }
        null
    } catch {|err| $err }
    rm --recursive $scratch
    if $failure != null { error make $failure }
    $images | each {|image|
        let files = image-paths $image | path basename | each {|name| $out | path join $name }
        {image: $image.name, bytes: ($files | each { ls $in | get size.0 } | math sum)}
    }
}

def "main check" []: nothing -> nothing {
    cd $ROOT
    let problems = (
        problems (open $MANIFEST)
        (glob docs/images/**/* --no-dir | each { path relative-to $ROOT })
        (glob docs/**/*.md | append (glob README.md) | each {|doc|
            {path: ($doc | path relative-to $ROOT), text: (open --raw $doc)}
        })
        {|path| $path | path exists }
    )
    if ($problems | is-not-empty) {
        error make {
            msg: ($problems | str join "\n")
        }
    }
}

export def image-paths [image: record]: nothing -> list<string> {
    $THEMES | each {|theme| $"docs/images/($image.name)-($theme).png" }
}

export def embedded [doc: string, text: string]: nothing -> list<string> {
    let folder = $doc | path dirname
    $text
    | str replace --all --regex '(?s)```.*?```' ''
    | parse --regex '(?:src|srcset)="(?P<url>[^"/][^"]*\.png)"'
    | get url
    | where {|url| not ($url =~ '^[a-z]+:') }
    | each {|url| resolve-dots ($folder | path join $url) }
}

def resolve-dots [path: string]: nothing -> string {
    $path | split row / | reduce --fold [] {|part, kept|
        match $part {
            "." => $kept
            ".." => ($kept | drop)
            _ => ($kept | append $part)
        }
    } | str join /
}

export def problems [
    manifest: record
    files: list<string>
    docs: list<record>
    exists: closure
]: nothing -> list<string> {
    let images = $manifest.image? | default []
    let expected = $images | each {|image| image-paths $image } | flatten
    let embeds = $docs | each {|doc| embedded $doc.path $doc.text | each {|file| {doc: $doc.path, file: $file} } } | flatten
    let embedded = $embeds | get file? | default []
    let duplicates = $images | get name | uniq --repeated
    [
        (
            $duplicates
            | each {|name| $"($MANIFEST | path basename) lists ($name) more than once" }
        )
        (
            $expected
            | where {|file| $file not-in $files }
            | each {|file| $"($file) is missing; run `just docs-images`" }
        )
        (
            $files
            | where {|file| $file not-in $expected }
            | each {|file| $"($file) is not in ($MANIFEST | path basename)" }
        )
        (
            $expected
            | where {|file| $file not-in $embedded }
            | each {|file| $"no document embeds ($file)" }
        )
        (
            $embeds
            | where {|embed| not (do $exists $embed.file) }
            | each {|embed| $"($embed.doc) embeds ($embed.file), which does not exist" }
        )
    ] | flatten
}
