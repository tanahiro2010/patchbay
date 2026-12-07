#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

const GITHUB = path self ../.github

const KINDS = [
    {
        dir: rulesets
        endpoint: rulesets
        list: 'rulesets?includes_parents=false'
        fields: [
            name
            target
            enforcement
            conditions
            rules
            bypass_actors
        ]
        admin_field: bypass_actors
    }
    {
        dir: actions-policies
        endpoint: actions/policies
        list: 'actions/policies?has_parents=false'
        fields: [name enforcement conditions rules]
        admin_field: null
    }
]

def main []: nothing -> nothing {
    help main
}

# Create or update each file's rule, printing what changes, and leave those that already
# match alone.
def "main apply" [
    --repo: string = '{owner}/{repo}' # owner/name; gh fills the default from the git remote
]: nothing -> nothing {
    for rule in (rules $repo) {
        match $rule.id {
            null => {
                (gh-send
                    POST
                    $"repos/($repo)/($rule.endpoint)"
                    $rule.path
                )
                print $"created ($rule.label)"
            }
            $id if $rule.live == $rule.want => {
                print $"($rule.label) is up to date"
            }
            $id => {
                show-diff $rule | ignore
                (gh-send
                    PUT
                    $"repos/($repo)/($rule.endpoint)/($id)"
                    $rule.path
                )
                print $"updated ($rule.label)"
            }
        }
    }
}

# Show how each live rule differs from its file, failing when any does.
def "main diff" [
    --repo: string = '{owner}/{repo}' # owner/name; gh fills the default from the git remote
]: nothing -> nothing {
    let results = rules $repo | each {|rule| show-diff $rule }
    if ($results | any {|it| $it }) {
        exit 1
    }
}

def show-diff [rule: record]: nothing -> bool {
    let live = mktemp --tmpdir
    let want = mktemp --tmpdir
    $rule.live | to json --indent 2 | save --force $live
    $rule.want | to json --indent 2 | save --force $want
    let result = ^diff -u --label $"live ($rule.label)" --label $rule.file $live $want
    | complete
    rm $live $want
    match $result.exit_code {
        0 => { print $"($rule.label) matches ($rule.file)" }
        1 => { print --no-newline $result.stdout }
        _ => { error make {msg: $result.stderr} }
    }
    $result.exit_code != 0
}

def rules [repo: string]: nothing -> table {
    $KINDS | each {|kind| kind-rules $repo $kind } | flatten
}

def kind-rules [repo: string, kind: record]: nothing -> list<record> {
    let files = glob ($GITHUB | path join $kind.dir '*.json')
    if ($files | is-empty) {
        return []
    }
    let live = gh-get $"repos/($repo)/($kind.list)" | each {|page| page-items $page } | flatten
    $files
    | sort
    | each {|file|
        let want = open $file | comparable $kind.fields
        let label = $"($kind.dir)/($want.name)"
        let matches = $live | where name == $want.name
        let id = match ($matches | length) {
            0 => null
            1 => $matches.0.id
            _ => { error make {msg: $"($repo) has more than one of ($label)"} }
        }
        {
            label: $label
            endpoint: $kind.endpoint
            path: $file
            file: ($file | path relative-to ($GITHUB | path dirname))
            id: $id
            want: $want
            live: (if $id == null { null } else { live-rule $repo $kind $id $label })
        }
    }
}

def page-items [page]: nothing -> list<any> {
    match ($page | describe --detailed).type {
        list => $page
        record => $page.policies
        _ => { error make {msg: $"unexpected page from GitHub: ($page | to json --raw)"} }
    }
}

def live-rule [
    repo: string
    kind: record
    id: int
    label: string
]: nothing -> record {
    let rule = gh-get $"repos/($repo)/($kind.endpoint)/($id)" | first
    if $kind.admin_field != null and $kind.admin_field not-in ($rule | columns) {
        error make {
            msg: $"reading ($label)'s ($kind.admin_field) needs admin access to ($repo)"
        }
    }
    $rule | comparable $kind.fields
}

export def comparable [fields: list<string>]: record -> record {
    select ...$fields | sort-keys
}

def sort-keys []: any -> any {
    let value = $in
    match ($value | describe --detailed).type {
        record => {
            $value
            | columns
            | sort
            | reduce --fold {} {|key, sorted| $sorted | insert $key ($value | get $key | sort-keys) }
        }
        list => {
            $value | each { sort-keys }
        }
        _ => $value
    }
}

def gh-get [endpoint: string]: nothing -> list<any> {
    gh-api [--paginate --slurp $endpoint] | from json
}

def gh-send [method: string, endpoint: string, body: path]: nothing -> nothing {
    gh-api [--method $method $endpoint --input $body] | ignore
}

def gh-api [args: list<string>]: nothing -> string {
    let result = ^gh api ...$args | complete
    if $result.exit_code != 0 {
        error make {msg: $"gh api ($args | str join ' '): ($result.stderr | str trim)"}
    }
    $result.stdout
}
