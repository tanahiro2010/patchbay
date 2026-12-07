#!/usr/bin/env nix
#! nix shell --inputs-from ../.. nixpkgs#nushell --command nu --no-config-file

use std/assert
use ../homebrew-tap.nu [cask stable-cask]

const NIGHTLY = path self ../../packaging/homebrew/Casks/patchbay@nightly.rb
const SHA = "5f327d066a481807aa537871dec4a401e834281d88ee585dcca4cc4040264826"

def feed [version, sha256]: nothing -> record {
    {
        version: $version
        build: 203
        url: $"https://github.com/x-ryoppippi/patchbay/releases/download/v($version)/Patchbay-macos-arm64.zip"
        sha256: $sha256
    }
}

def main [] {
    let template = "cask \"patchbay\" do\n  url \"https://example.invalid\"\nend\n"
    assert equal (stable-cask $template (feed "1.1.1" $SHA) "v1.1.1") ([
        'cask "patchbay" do'
        '  version "1.1.1"'
        $'  sha256 "($SHA)"'
        ""
        '  url "https://example.invalid"'
        "end"
        ""
    ] | str join "\n")

    assert error { stable-cask $template (feed "1.1.0" $SHA) "v1.1.1" }
    assert error { stable-cask $template (feed "1.1.1" null) "v1.1.1" }
    assert error { stable-cask $template (feed "1.1.1" "00") "v1.1.1" }
    assert error { stable-cask $template ({sha256: $SHA}) "v1.1.1" }
    assert error { stable-cask "cask \"patchbay\" do\n  version \"1.1.0\"\nend\n" (feed "1.1.1" $SHA) "v1.1.1" }
    assert error { stable-cask "cask \"patchbay\" do\n  sha256 :no_check\nend\n" (feed "1.1.1" $SHA) "v1.1.1" }
    assert error { stable-cask "cask \"other\" do\nend\n" (feed "1.1.1" $SHA) "v1.1.1" }

    let stable = cask stable "v1.1.1" (feed "1.1.1" $SHA)
    assert equal $stable.path "Casks/patchbay.rb"
    assert (
        $stable.content
        | str contains $'  version "1.1.1"(char newline)  sha256 "($SHA)"'
    )
    assert ($stable.content | str contains "auto_updates true")
    assert equal $stable.message "feat(patchbay): update to 1.1.1"

    let nightly = cask nightly "912be04539fb0590f9feaa7fa2a4ee0af5ebfafd"
    assert equal $nightly.path "Casks/patchbay@nightly.rb"
    assert equal $nightly.content (open --raw $NIGHTLY)
    assert equal $nightly.message "chore(patchbay@nightly): sync with Patchbay 912be04"

    assert error { cask beta "v1.1.1" (feed "1.1.1" $SHA) }
}
