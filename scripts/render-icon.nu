def main [svg: path, fonts: path, output: path] {
    let scratch = mktemp --directory
    let failure = try {
        for size in [16 32 128 256 512] {
            for scale in [1 2] {
                let pixels = $size * $scale
                let suffix = if $scale == 2 { '@2x' } else { '' }
                let stem = $scratch | path join $'icon_($size)x($size)($suffix)'
                let png = $'($stem).png'
                ^resvg --skip-system-fonts --use-fonts-dir $fonts --width $pixels --height $pixels $svg $png
                # macOS iconutil misdecodes PNG entries for these two non-Retina sizes.
                if $scale == 1 and $size in [16 32] {
                    ^icnsutil convert $'($stem).argb' $png
                    rm $png
                }
            }
        }
        let pngs = glob ($scratch | path join '*.png') | sort
        let argbs = glob ($scratch | path join '*.argb') | sort
        ^oxipng -o 4 --nx ...$pngs
        ^icnsutil compose --toc $output ...$argbs ...$pngs
        ^icnsutil test $output
        null
    } catch {|err| $err }
    rm --recursive $scratch
    if $failure != null { error make $failure }
}
