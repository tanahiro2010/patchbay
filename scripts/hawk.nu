#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

def main [] {
    ^cargo-hawk check --manifest-path Cargo.toml -D warnings
}
