export def copy-bundle [source: path, destination: path] {
    ^/usr/bin/ditto ($source | path expand) $destination
    ^chmod -R u+w $destination
}

export def plist-value [app: path, key: string]: nothing -> string {
    ^/usr/bin/plutil -extract $key raw -o - ($app | path join Contents Info.plist) | str trim
}

export def stamp-version [
    plist: path
    version: string
    build: int
    revision: string
] {
    let short_version = if $revision == '' { $version } else { $'($version)-nightly.($build)+($revision)' }
    ^/usr/bin/plutil -replace CFBundleShortVersionString -string $short_version $plist
    ^/usr/bin/plutil -replace CFBundleVersion -string ($build | into string) $plist
}
