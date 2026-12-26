export def zip-bundle [bundle: path, zip: path] {
    ^/usr/bin/ditto -c -k --keepParent $bundle $zip
}

export def copy-bundle [source: path, destination: path] {
    ^/usr/bin/ditto ($source | path expand) $destination
    ^chmod -R u+w $destination
}

export def plist-value [app: path, key: string]: nothing -> string {
    ^/usr/bin/plutil -extract $key raw -o - ($app | path join Contents Info.plist) | str trim
}
