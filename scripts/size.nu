#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

use bundle.nu copy-bundle
use main-build.nu find-main-artifact

def main []: nothing -> nothing {
    help main
}

export const METRICS = [
    [key, label];
    [zip, "Patchbay-macos-arm64.zip, as distributed"]
    [app, "Patchbay.app"]
    [binary, "`Contents/MacOS/patchbay`"]
    [helper, "`Contents/Helpers/m1ddc`"]
    [notices, "`Third-Party-Notices.txt`"]
    [icons, "Icons"]
    [other, "Everything else"]
]

export const NOTABLE_PERCENT = 1
export const NOTABLE_BYTES = 102400
const MARKER = "<!-- patchbay-size -->"

# Measure a built bundle and write its sizes, in bytes, as JSON.
def "main measure" [
    app: path # A Patchbay.app, such as result
    --commit: string = "" # The commit it was built from
    --out: path # Where to write the JSON; printed when absent
]: nothing -> nothing {
    let measured = parts $app
    | update sizes { insert zip (zip-size $app) }
    | insert commit $commit
    if $out == null {
        print ($measured | to json)
    } else {
        mkdir ($out | path dirname)
        $measured | to json | save --force $out
    }
}

# Render the sizes in `head` against main's as Markdown. With `--repo`, main's are those of the
# CI run on the main commit `head` merged onto, or else the latest main run that measured any.
def "main report" [
    head: path # `measure`'s JSON
    --repo: string # The GitHub repository whose main build to compare with
    --branch: string = "main"
    --commit: string # The pull request's head, to name in the heading
    --run-url: string # The CI run that measured `head`
]: nothing -> string {
    let measured = open $head | checked
    let baseline = if $repo == null { null } else {
        find-baseline $repo $measured.commit $branch
    }
    render $measured $baseline {
        commit: ($commit | default $measured.commit)
        run_url: $run_url
    }
}

export def parts [app: path]: nothing -> record {
    let files = do {
        cd $app
        ls --all ("**/*" | into glob)
        | where type != dir
        | each {|file| {path: ($file.name | path split | str join "/"), bytes: ($file.size | into int)} }
    }
    let total = {|rows|
        $rows | get bytes | reduce --fold 0 {|bytes, sum| $sum + $bytes }
    }
    let classified = $files | insert part {|file| part-of $file.path }
    let sizes = $METRICS.key
    | where $it not-in [zip app]
    | reduce --fold {} {|part, sizes|
        $sizes | insert $part (do $total ($classified | where part == $part))
    }
    {
        sizes: ($sizes | insert app (do $total $files))
    }
}

def part-of [path: string]: nothing -> string {
    let resources = "Contents/Resources/"
    if $path == "Contents/MacOS/patchbay" {
        "binary"
    } else if $path == "Contents/Helpers/m1ddc" {
        "helper"
    } else if $path == $"($resources)Third-Party-Notices.txt" {
        "notices"
    } else if ($path | str starts-with $resources) and ($path | str ends-with ".icns") {
        "icons"
    } else {
        "other"
    }
}

def zip-size [app: path]: nothing -> int {
    let directory = mktemp --directory
    let bundle = $directory | path join Patchbay.app
    let zip = $directory | path join Patchbay-macos-arm64.zip
    copy-bundle $app $bundle
    ^/usr/bin/ditto -c -k --sequesterRsrc --keepParent $bundle $zip
    let bytes = ls $zip | get 0.size | into int
    rm --recursive $directory
    $bytes
}

export def checked []: any -> record {
    let measured = $in
    let commit = $measured | get --optional commit | default ""
    if ($commit | describe) != string or not ($commit =~ '^([0-9a-f]{40})?$') {
        error make {msg: "the measured commit is not a full SHA"}
    }
    let bytes = {|value, what|
        if ($value | describe) != int or $value < 0 {
            error make {msg: $"($what) is not a size in bytes"}
        }
        $value
    }
    let sizes = $METRICS.key | reduce --fold {} {|key, sizes|
        $sizes | insert $key (do $bytes ($measured | get --optional sizes | get --optional $key) $key)
    }
    {commit: $commit, sizes: $sizes}
}

export def find-baseline [repo: string, commit: string, branch: string]: nothing -> any {
    find-main-artifact $repo $commit $branch size size.json {|file| open $file | checked }
    | if $in == null { null } else { rename --column {data: measured} }
}

export def render [measured: record, baseline, context: record]: nothing -> string {
    let short = {|commit|
        $commit | str substring 0..6
    }
    let base = $baseline | get --optional measured
    let against = if $baseline == null {
        "No main build has measured the app yet, so there is nothing to compare with."
    } else if $baseline.merge_base {
        $"Against main at [(do $short $baseline.commit)]\(($baseline.url)\), which this build merged onto."
    } else if $baseline.base != "" {
        $"Against main at [(do $short $baseline.commit)]\(($baseline.url)\), the latest main build measured; main at (do $short $baseline.base), which this build merged onto, has no measurement."
    } else {
        $"Against main at [(do $short $baseline.commit)]\(($baseline.url)\), the latest main build measured."
    }
    let rows = $METRICS | each {|metric|
        row $metric.label ($base | get --optional sizes | get --optional $metric.key) ($measured.sizes | get $metric.key)
    }
    let header = "| | main | this pull request | change |\n| :-- | --: | --: | --: |"
    let heading = if ($context.commit | default "") == "" { "### App size" } else {
        $"### App size on (do $short $context.commit)"
    }
    let run = if ($context.run_url? | default "") == "" { "" } else { $" [Run]\(($context.run_url)\)." }
    [
        $"($MARKER)\n($heading)"
        $against
        $"($header)\n($rows | str join "\n")"
        $":warning: marks growth over ($NOTABLE_PERCENT)% or ($NOTABLE_BYTES / 1024 | into int) KiB. Size is informational: it never fails CI. Measured from the `nix build .#app` bundle CI builds, the release profile \(fat LTO, one codegen unit, stripped\) that releases sign; they add a Developer ID signature and a notarization ticket.($run)"
    ]
    | str join "\n\n"
    | $"($in)\n"
}

def row [label: string, was, now]: nothing -> string {
    let cell = {|bytes|
        if $bytes == null { "–" } else { human $bytes }
    }
    let change = change $was $now
    let mark = if $change.notable { " :warning:" } else { "" }
    $"| ($label) | (do $cell $was) | (do $cell $now) | ($change.text)($mark) |"
}

export def change [was, now]: nothing -> record {
    if $was == null or $now == null {
        return {text: "–", notable: false}
    }
    let delta = $now - $was
    if $delta == 0 {
        return {text: "0 B", notable: false}
    }
    let sign = if $delta > 0 { "+" } else { "-" }
    let bytes = $"($sign)(grouped ($delta | math abs)) B"
    if $was == 0 {
        return {
            text: $bytes
            notable: ($delta > $NOTABLE_BYTES)
        }
    }
    let percent = $delta * 100.0 / $was
    {
        text: $"($bytes) \(($sign)($percent | math abs | into string --decimals 2)%\)"
        notable: ($delta > $NOTABLE_BYTES or $percent > $NOTABLE_PERCENT)
    }
}

export def human [bytes: int]: nothing -> string {
    if $bytes < 1024 {
        $"($bytes) B"
    } else if $bytes < 1048576 {
        $"($bytes / 1024 | into string --decimals 1) KiB"
    } else {
        $"($bytes / 1048576 | into string --decimals 2) MiB"
    }
}

def grouped [n: int]: nothing -> string {
    $n
    | into string
    | split chars
    | reverse
    | chunks 3
    | each { reverse | str join }
    | reverse
    | str join ","
}
