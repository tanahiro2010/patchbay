#!/usr/bin/env nix
#! nix shell --inputs-from ../.. nixpkgs#nushell --command nu --no-config-file

use std/assert
use ../docs-images.nu [embedded image-paths problems]

const SOURCES = [scripts/fixtures/picker/shortcuts.json]

def picture [doc_folder: string, name: string]: nothing -> string {
    let media = '(prefers-color-scheme: dark)'
    $'<picture><source media="($media)" srcset="($doc_folder)images/($name)-dark.png"><img alt="x" src="($doc_folder)images/($name)-light.png"></picture>'
}

def main [] {
    let picker = {name: picker, crop: audio-panel}
    let shortcuts = {name: shortcuts, script: shortcuts.json, crop: audio-panel}
    let manifest = {
        image: [$picker $shortcuts]
    }
    let files = [$picker $shortcuts] | each {|image| image-paths $image } | flatten
    let docs = [
        {
            path: docs/guide.md
            text: (picture "" picker)
        }
        {
            path: README.md
            text: (picture "./docs/" shortcuts)
        }
    ]
    let exists = {|path| $path in ($files | append $SOURCES) }

    assert equal (image-paths $picker) [
        docs/images/picker-light.png
        docs/images/picker-dark.png
    ]
    assert equal (embedded README.md (picture "./docs/" shortcuts)) [
        docs/images/shortcuts-dark.png
        docs/images/shortcuts-light.png
    ]
    assert equal (
        embedded docs/guide.md '<img src="https://example.com/a.png"> ![a](images/x.png)'
    ) []
    assert equal (
        embedded docs/guide.md "```html\n<img src=\"images/x.png\" />\n```\n<img src=\"images/y.png\" />"
    ) [docs/images/y.png]
    assert equal (problems $manifest $files $docs $exists) []

    let missing = problems $manifest ($files | skip 1) $docs $exists
    assert ($missing | any { str contains "docs/images/picker-light.png is missing" })

    let stray = problems $manifest ($files | append docs/images/gone-dark.png) $docs $exists
    assert ($stray | any { str contains "docs/images/gone-dark.png is not in" })

    let unembedded = problems $manifest $files ($docs | first 1) $exists
    assert equal ($unembedded | length) 2
    assert (
        $unembedded
        | all { str starts-with "no document embeds docs/images/shortcuts-" }
    )

    let dangling = problems $manifest $files ($docs | append {path: docs/displays.md, text: (picture "" gone)}) $exists
    assert (
        $dangling
        | any { str contains "docs/displays.md embeds docs/images/gone-light.png, which does not exist" }
    )

    let unsourced = problems {image: [($shortcuts | update script gone.json)]} ($files | skip 2) ($docs | skip 1) $exists
    assert (
        $unsourced
        | any { str contains "renders from scripts/fixtures/picker/gone.json, which does not exist" }
    )

    let twice = problems {image: [$picker $picker]} ($files | first 2) ($docs | first 1) $exists
    assert ($twice | any { str contains "lists picker more than once" })
}
