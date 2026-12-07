#!/usr/bin/env nix
#! nix shell --inputs-from ../.. nixpkgs#nushell --command nu --no-config-file

const SCRIPTS = path self ../

def main [] {
    let failures = glob ($SCRIPTS | path join '**/*.nu') | each {|file|
        let errors = ^$nu.current-exe --no-config-file --ide-check 100 $file
        | lines
        | each { from json }
        | where {|diagnostic| $diagnostic.type? == diagnostic and $diagnostic.severity? == Error }
        if ($errors | is-not-empty) {
            {file: ($file | path relative-to $SCRIPTS) messages: $errors.message}
        }
    } | compact
    if ($failures | is-not-empty) {
        error make {msg: $"Nushell scripts failed to parse:\n($failures | to yaml)"}
    }
}
