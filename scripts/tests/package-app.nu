use std/assert
use ../package-app.nu check-output

check-output result dist
check-output result result-nightly
assert error { check-output result ./result }
assert error { check-output result RESULT }
assert error { check-output result result/dist }
assert error { check-output dist/Patchbay.app dist }
assert error { check-output result . }

let tmp = mktemp --directory
let bundle = $tmp | path join Patchbay.app
let alias_path = $tmp | path join alias
mkdir $bundle
^ln -s $bundle $alias_path
check-output $bundle ($tmp | path join unrelated)
assert error { check-output $bundle ($alias_path | path join new dist) }
rm --recursive $tmp
