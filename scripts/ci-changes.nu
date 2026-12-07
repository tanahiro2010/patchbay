#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

const COMPARE_FILE_LIMIT = 300

def prose []: string -> bool {
    let path = $in
    let prose_dir = ['docs/'] | any {|dir| $path | str starts-with $dir }
    let top_markdown = ($path | str ends-with '.md') and not ($path | str contains '/')
    $prose_dir or $top_markdown
}

def main [] {
    let full = $env.EVENT == 'pull_request' and (
        gh api $"repos/($env.GITHUB_REPOSITORY)/pulls/($env.PR)" --jq '.labels[].name'
        | lines | any {|label| $label == 'ci:full' }
    )
    let paths = if $env.EVENT == 'pull_request' and not $full {
        (gh api --paginate $"repos/($env.GITHUB_REPOSITORY)/pulls/($env.PR)/files"
            --jq '.[] | .filename, (.previous_filename // empty)')
        | lines
    } else if $env.EVENT == 'merge_group' {
        let compare = gh api $"repos/($env.GITHUB_REPOSITORY)/compare/($env.QUEUE_BASE)...($env.QUEUE_HEAD)" | from json
        if ($compare.files | length) < $COMPARE_FILE_LIMIT {
            $compare.files | each {|file| [$file.filename ($file.previous_filename? | default null)] } | flatten | compact
        }
    }
    let app = $paths == null or ($paths | any {|path| not ($path | prose) })
    $"app=($app)\n" | save --append $env.GITHUB_OUTPUT
}
