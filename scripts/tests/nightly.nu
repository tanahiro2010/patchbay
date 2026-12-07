#!/usr/bin/env nix
#! nix shell --inputs-from ../.. nixpkgs#nushell --command nu --no-config-file

use std/assert

const NIGHTLY = path self ../nightly.nu
const STUBS = path self bin

def main [] {
    $env.PATH = [
        $STUBS
        ($nu.current-exe | path dirname)
    ]
    $env.GITHUB_OUTPUT = mktemp
    $env.TEST_NIGHTLY_SHA = 'previous'
    for case in [
        {
            runs: []
            build: false
        }
        {
            runs: [
                {status: queued, conclusion: null}
            ]
            build: false
        }
        {
            runs: [
                {status: in_progress, conclusion: null}
            ]
            build: false
        }
        {
            runs: [
                {status: completed, conclusion: failure}
            ]
            build: false
        }
        {
            runs: [
                {status: completed, conclusion: cancelled}
            ]
            build: false
        }
        {
            runs: [
                {status: completed, conclusion: success}
            ]
            build: true
        }
    ] {
        $env.TEST_CI_RESPONSE = {workflow_runs: $case.runs} | to json --raw
        let skip = 'Skipping candidate until its main push CI succeeds'
        check $case.build (
            if $case.build { 'Nightly moved from previous to candidate' } else { $skip }
        )
        check $case.build (if $case.build { 'Manual nightly requested' } else { $skip }) --force
    }

    hide-env TEST_NIGHTLY_SHA
    check true 'No nightly tag exists yet'
    $env.TEST_NIGHTLY_SHA = 'candidate'
    check false 'Nightly is already up to date at candidate'
    check true 'Manual nightly requested' --force
    $env.TEST_CI_RESPONSE = 'api-error'
    '' | save --force $env.GITHUB_OUTPUT
    let failed = ^$nu.current-exe --no-config-file $NIGHTLY fixture/repo candidate --force | complete
    assert ($failed.exit_code != 0)
    assert equal (open --raw $env.GITHUB_OUTPUT) ''
    rm $env.GITHUB_OUTPUT
}

def check [build: bool, message: string, --force] {
    '' | save --force $env.GITHUB_OUTPUT
    let flags = if $force { [--force] } else { [] }
    let notice = ^$nu.current-exe --no-config-file $NIGHTLY fixture/repo candidate ...$flags
    assert equal ($notice | lines) [$'::notice title=Nightly::($message)']
    assert equal (open --raw $env.GITHUB_OUTPUT | lines) [sha=candidate $'build=($build)']
}
