#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

export const MANIFEST = path self docs-images.toml
const FIXTURES = path self fixtures/picker
const ROOT = path self ..
const THEMES = [light dark]

def main [binary?: path, --only: string]: nothing -> table {
    cd $ROOT
    let manifest = open $MANIFEST
    let images = $manifest.image | where {|image| $only == null or ($image.name | str contains $only) }
    if ($images | is-empty) {
        error make {msg: $"nothing in ($MANIFEST | path basename) matches ($only)"}
    }
    let app = if $binary == null {
        let package = ^nix build --no-link --print-out-paths .#patchbay-fixtures | str trim
        $package | path join bin patchbay
    } else {
        $binary | path expand
    }
    let rendered = $images | each {|image| render $image $app }
    let pngs = $rendered | get files | flatten
    ^oxipng --quiet --opt 4 --strip safe ...$pngs
    if $only == null {
        let expected = $manifest.image | each {|image| image-paths $image } | flatten | path expand
        glob docs/images/**/*.png
        | where {|file| $file not-in $expected }
        | each {|file| rm $file }
    }
    $rendered | update files {|row| $row.files | each { ls $in | get size.0 } | math sum } | rename image bytes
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

def render [image: record, app: path]: nothing -> record {
    print --stderr $"rendering ($image.name)"
    let window = $image.window? | default picker
    let scene = if $image.scene? == null { [] } else { [--scene $image.scene] }
    let script = if $image.script? == null {
        []
    } else {
        [
            --script
            ($FIXTURES | path join $image.script)
        ]
    }
    let files = image-paths $image | zip $THEMES | each {|pair|
        ^$app --window $window --theme $pair.1 --accent ($image.accent? | default blue) ...$scene ...$script --at ($image.at? | default '0.20') --size ($image.size? | default 360x900) --scale 2 --crop $image.crop --snap $pair.0
        $pair.0
    }
    {image: $image.name, files: $files}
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
            $images
            | where {|image| $image.script? != null and not (do $exists $"scripts/fixtures/picker/($image.script)") }
            | each {|image| $"($image.name) renders from scripts/fixtures/picker/($image.script), which does not exist" }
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
