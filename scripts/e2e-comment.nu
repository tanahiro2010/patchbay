#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

const MARKER = '<!-- patchbay-e2e -->'

def main [] {
    let repo = $env.GITHUB_REPOSITORY
    let run = (open --raw $env.GITHUB_EVENT_PATH | from json).workflow_run
    let root = $'repos/($repo)/actions/runs/($run.id)'
    let artifacts = pages $'($root)/artifacts' | get artifacts | flatten | where expired == false
    let media = (artifact-link
        $artifacts
        e2e-media
        'Screenshots and recording'
        $run.html_url
    )
    let logs = (artifact-link
        $artifacts
        e2e
        'Accessibility snapshots and recording logs'
        $run.html_url
    )
    if $media == null and $logs == null { return }

    let job = pages $'($root)/attempts/($run.run_attempt)/jobs' | get jobs | flatten | where name == e2e | get 0?
    if $job == null or $job.conclusion == skipped { return }
    let head = $'($run.head_repository.owner.login):($run.head_branch)' | url encode --all
    let pulls = pages $'repos/($repo)/pulls?state=open&head=($head)'
    | flatten
    | where {|pr| $pr.head.sha == $run.head_sha and $pr.head.repo.full_name == $run.head_repository.full_name }
    let pr = $pulls | first 1 | get 0?
    if $pr == null { return }

    let sha = $run.head_sha | str substring 0..<7
    let body = [
        $MARKER
        $'### Native E2E ($job.conclusion | default "did not finish") on ($sha)'
        ''
        $media
        $logs
        $"- [CI run]\(($run.html_url)\)"
    ] | compact | str join "\n"
    let list = $'repos/($repo)/issues/($pr.number)/comments'
    let existing = pages $list
    | flatten
    | where {|comment| $comment.user.login == 'github-actions[bot]' and ($comment.body | str starts-with $MARKER) }
    let comment = $existing | first 1 | get 0?

    let latest = ^gh api $'repos/($repo)/pulls/($pr.number)' | from json
    if $latest.head.sha != $run.head_sha { return }
    if $comment == null {
        {body: $body} | to json | ^gh api --method POST $list --input - o> /dev/null
    } else {
        {body: $body} | to json | ^gh api --method PATCH $'repos/($repo)/issues/comments/($comment.id)' --input - o> /dev/null
    }
}

def pages [endpoint: string]: nothing -> list<any> {
    ^gh api --paginate --slurp $endpoint | from json
}

def artifact-link [
    artifacts: list<record>
    name: string
    label: string
    url: string
] {
    let artifact = $artifacts | where name == $name | sort-by id | last 1 | get 0?
    if $artifact == null { return null }
    $"- [($label)]\(($url)/artifacts/($artifact.id)\)"
}
