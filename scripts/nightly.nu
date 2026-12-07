#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

def main [repo: string, head: string, --force] {
    let result = if $force {
        {build: true, message: 'Manual nightly requested'}
    } else {
        scheduled $repo $head
    }
    print $'::notice title=Nightly::($result.message)'
    $"sha=($head)\nbuild=($result.build)\n" | save --append $env.GITHUB_OUTPUT
}

def scheduled [repo: string, head: string]: nothing -> record {
    let published = check-published $repo $head
    if $published.build and not (ci-passed $repo $head) {
        {
            build: false
            message: $'Skipping ($head) until its main push CI succeeds'
        }
    } else {
        $published
    }
}

def ci-passed [repo: string, head: string]: nothing -> bool {
    let query = {
        branch: main
        event: push
        head_sha: $head
        per_page: 1
    } | url build-query
    let runs = ^gh api $'repos/($repo)/actions/workflows/ci.yml/runs?($query)' | from json
    let run = $runs.workflow_runs | get 0?
    $run != null and $run.status == completed and $run.conclusion == success
}

def check-published [repo: string, head: string]: nothing -> record {
    let result = ^gh api $'repos/($repo)/git/ref/tags/nightly' | complete
    if $result.exit_code != 0 {
        if ($result.stderr | str contains 'HTTP 404') {
            return {build: true, message: 'No nightly tag exists yet'}
        }
        error make {msg: $result.stderr}
    }
    let published = ($result.stdout | from json).object.sha
    if $published == $head {
        {
            build: false
            message: $'Nightly is already up to date at ($head)'
        }
    } else {
        {
            build: true
            message: $'Nightly moved from ($published) to ($head)'
        }
    }
}
