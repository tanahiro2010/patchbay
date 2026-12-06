def main [channel: string, ref: string] {
    if $channel == stable and $ref != $'v(open --raw VERSION | str trim)' {
        error make {msg: 'The stable tag must match VERSION'}
    }
    let key = $env.RUNNER_TEMP | path join notary.p8
    $env.NOTARY_KEY | save $key
    let failure = try {
        let build = ^git rev-list --count HEAD | str trim | into int
        with-env {NOTARY_KEY_PATH: $key} {
            ^just package-release $channel --identity 'Developer ID Application' --notarize --build $build
        }
        null
    } catch {|err| $err }
    rm $key
    if $failure != null { error make $failure }
}
