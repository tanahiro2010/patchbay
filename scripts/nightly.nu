def main [repo: string, head: string, --force] {
    let result = if $force { {build: true, message: 'Manual nightly requested'} } else { check-published $repo $head }
    print $'::notice title=Nightly::($result.message)'
    $"sha=($head)\nbuild=($result.build)\n" | save --append $env.GITHUB_OUTPUT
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
