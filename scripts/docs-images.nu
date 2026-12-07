#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell --command nu --no-config-file

const MANIFEST = path self docs-images.toml
const FIXTURES = path self fixtures/picker
const OUTPUT = path self ../docs/images

def main [binary?: path] {
    let app = if $binary == null {
        let package = ^nix build --no-link --print-out-paths .#patchbay-fixtures | str trim
        $package | path join bin patchbay
    } else {
        $binary | path expand
    }
    for image in (open $MANIFEST | get image) {
        let window = $image.window? | default picker
        let scene = if $image.scene? == null { [] } else { [--scene $image.scene] }
        let script = if $image.script? == null {
            []
        } else {
            [
                --script
                ($FIXTURES | path join $image.script)
            ]
        }
        for theme in [light dark] {
            let target = $OUTPUT | path join $'($image.name)-($theme).png'
            ^$app --window $window --theme $theme --accent ($image.accent? | default blue) ...$scene ...$script --at ($image.at? | default '0.20') --size ($image.size? | default 360x900) --scale 2 --crop $image.crop --snap $target
        }
    }
}
