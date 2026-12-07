#!/usr/bin/env nix
#! nix shell --inputs-from ../.. nixpkgs#nushell --command nu --no-config-file

use std/assert
use ../e2e-state.nu [has-match has-text]

def main [] {
    let static_text = {
        ok: true
        data: {
            match: {name: null, value: 'Nightly a1b2c3d', ref_id: null}
        }
    }
    let named_text = {
        ok: true
        data: {
            match: {name: 'Nightly a1b2c3d', ref_id: null}
        }
    }
    assert (has-match $static_text)
    assert (has-text $static_text 'Nightly a1b2c3d')
    assert (has-text $named_text 'Nightly a1b2c3d')
    assert (not (has-text $static_text 'Nightly d4e5f6a'))
    assert (not (has-match {ok: true, data: {match: null}}))
    assert (not (has-text {ok: false} 'Nightly a1b2c3d'))
}
