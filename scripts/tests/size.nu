#!/usr/bin/env nix
#! nix shell --inputs-from ../.. nixpkgs#nushell --command nu --no-config-file

use std/assert
use ../size.nu [checked change human parts render]

def sizes [binary: int]: nothing -> record {
    {
        sizes: {
            zip: 1000
            app: ($binary + 900)
            binary: $binary
            helper: 500
            notices: 300
            icons: 90
            other: 10
        }
        commit: ("a" | fill --character a --width 40)
    }
}

def main [] {
    let app = mktemp --directory | path join Patchbay.app
    let resources = $app | path join Contents/Resources
    mkdir ($app | path join Contents/MacOS) ($app | path join Contents/Helpers) ($resources | path join .hidden)
    "12345678" | save ($app | path join Contents/MacOS/patchbay)
    "m1ddc" | save ($app | path join Contents/Helpers/m1ddc)
    "plist" | save ($app | path join Contents/Info.plist)
    "abc" | save ($resources | path join Third-Party-Notices.txt)
    "ab" | save ($resources | path join m1ddc-LICENSE)
    "icon" | save ($resources | path join patchbay.icns)
    "x" | save ($resources | path join .hidden/file)
    let measured = parts $app
    rm --recursive ($app | path dirname)
    assert equal $measured.sizes {
        binary: 8
        helper: 5
        notices: 3
        icons: 4
        other: 8
        app: 28
    }

    assert equal (change 1000 1010) {text: "+10 B (+1.00%)", notable: false}
    assert equal (change 1000 1011) {text: "+11 B (+1.10%)", notable: true}
    assert equal (change 20000000 20102400) {text: "+102,400 B (+0.51%)", notable: false}
    assert equal (change 20000000 20102401) {text: "+102,401 B (+0.51%)", notable: true}
    assert equal (change 2000 1000) {text: "-1,000 B (-50.00%)", notable: false}
    assert equal (change 5 5) {text: "0 B", notable: false}
    assert equal (change null 5) {text: "–", notable: false}
    assert equal (human 1023) "1023 B"
    assert equal (human 20879056) "19.91 MiB"

    assert equal (sizes 100 | checked) (sizes 100)
    assert error { sizes 100 | update sizes.binary "100" | checked }
    assert error { sizes 100 | update sizes.binary (-1) | checked }
    assert error { sizes 100 | reject sizes.zip | checked }
    assert error { sizes 100 | update commit "main; rm -rf /" | checked }

    let base = sizes 20000000
    let head = sizes 20200000
    let compared = render $head {
        measured: $base
        commit: ("b" | fill --character b --width 40)
        url: "https://example.com/run"
        merge_base: true
        base: ("b" | fill --character b --width 40)
    } {commit: ("c" | fill --character c --width 40), run_url: "https://example.com/pr"}
    let lines = $compared | lines
    assert equal $lines.0 "<!-- patchbay-size -->"
    assert equal $lines.1 "### App size on ccccccc"
    assert (
        $compared
        | str contains "Against main at [bbbbbbb](https://example.com/run), which this build merged onto."
    )
    assert (
        "| `Contents/MacOS/patchbay` | 19.07 MiB | 19.26 MiB | +200,000 B (+1.00%) :warning: |" in $lines
    )
    assert (
        "| Patchbay-macos-arm64.zip, before Developer ID signing | 1000 B | 1000 B | 0 B |" in $lines
    )

    let alone = render (sizes 100) null {commit: "", run_url: null} | lines
    assert equal $alone.1 "### App size"
    assert (
        "No main build has measured the app yet, so there is nothing to compare with." in $alone
    )
    assert ("| `Contents/MacOS/patchbay` | – | 100 B | – |" in $alone)
}
