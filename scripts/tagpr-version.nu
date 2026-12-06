#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

def main [] {
    if $env.TAGPR_CURRENT_VERSION == 'v0.0.0' {
        "1.0.0\n" | save --force VERSION
    }
}
