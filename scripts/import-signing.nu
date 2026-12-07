#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

def main [] {
    let keychain = $env.RUNNER_TEMP | path join signing.keychain-db
    let password = random uuid
    let certificate = $env.RUNNER_TEMP | path join developer-id.p12

    ^/usr/bin/security create-keychain -p $password $keychain
    ^/usr/bin/security set-keychain-settings -lut 21600 $keychain
    ^/usr/bin/security unlock-keychain -p $password $keychain
    $env.P12 | str replace --all --regex '\s+' '' | decode base64 | save $certificate
    let imported = ^/usr/bin/security import $certificate -k $keychain -P $env.P12_PASSWORD -T /usr/bin/codesign | complete
    rm $certificate
    if $imported.exit_code != 0 { error make {msg: 'Could not import the Developer ID certificate'} }
    ^/usr/bin/security set-key-partition-list -S apple-tool:,apple: -s -k $password $keychain o> /dev/null
    ^/usr/bin/security list-keychains -d user -s $keychain
}
