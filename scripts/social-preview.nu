#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#nushell nixpkgs#resvg --command nu --no-config-file

# Render the GitHub social preview. Upload the PNG under Settings → General → Social preview.
def main [output: path = 'packaging/social-preview.png'] {
    let fonts = ^nix build --no-link --print-out-paths --inputs-from . nixpkgs#inter | str trim | path join share fonts
    mkdir ($output | path dirname)
    ^resvg --skip-system-fonts --use-fonts-dir $fonts --resources-dir packaging --width 1280 packaging/social-preview.svg $output
    print $'Wrote ($output)'
}
