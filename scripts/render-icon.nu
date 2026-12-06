def main [svg: path, output: path] {
    let scratch = mktemp --directory
    let iconset = $scratch | path join nightly.iconset
    mkdir $iconset
    for size in [16 32 128 256 512] {
        for scale in [1 2] {
            let pixels = $size * $scale
            let suffix = if $scale == 2 { '@2x' } else { '' }
            let image = $iconset | path join $'icon_($size)x($size)($suffix).png'
            ^rsvg-convert --width $pixels --height $pixels --output $image $svg
        }
    }
    ^/usr/bin/iconutil -c icns -o $output $iconset
    rm --recursive $scratch
}
