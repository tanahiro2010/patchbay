#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#bash nixpkgs#jq --command bash
set -euo pipefail

picker=(cargo run --locked --)
if [[ $# -gt 0 ]]; then
  picker=("$1")
fi

scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT

"${picker[@]}" --window picker --tree "$scratch/sections.json"
jq -e '
  (.elements[] | select(.key == "device-Output-AirPods Pro").rect) as $output |
  (.elements[] | select(.key == "device-Input-MacBook Pro Microphone").rect) as $input |
  (.elements[] | select(.key == "controls-Input").rect) as $input_controls |
  (.elements[] | select(.key == "controls-Output").rect) as $output_controls |
  $output[0] == $input[0] and
  $output[2] == $input[2] and
  $input[1] + $input[3] <= $input_controls[1] and
  $input_controls[1] + $input_controls[3] <= $output[1] and
  $output[1] + $output[3] <= $output_controls[1]
' "$scratch/sections.json"

cat > "$scratch/airpods.json" <<'JSON'
{"events": [
  {"t": 0.10, "type": "tap", "key": "airpods-stereo"},
  {"t": 0.55, "type": "tap", "key": "device-Output-MacBook Pro Speakers"}
]}
JSON

"${picker[@]}" --window picker --script "$scratch/airpods.json" --at 1.05 --size 360x650 \
  --tree "$scratch/airpods-result.json" --tree-at 0.40

jq -e '
  (.elements[] | select(.key == "airpods-controls").rect) as $airpods |
  (.elements[] | select(.key == "settings").rect) as $settings |
  $airpods[1] + $airpods[3] <= $settings[1] and
  any(.elements[]; .text == "Checking AirPods…") and
  any(.accessibility | .. | objects; .name == "Stereo HFP" and (.states | index("checked") != null))
' "$scratch/airpods-result.0.json"
jq -e 'all(.elements[]; .key != "airpods-controls")' "$scratch/airpods-result.json"

cat > "$scratch/drag.json" <<'JSON'
{"events": [
  {"t": 0.10, "type": "drag", "key": "device-Output-AirPods Pro", "to": "device-Output-Studio Display", "dur": 0.30},
  {"t": 0.60, "type": "drag", "key": "device-Output-MacBook Pro Speakers", "to": "device-Input-USB Audio Interface", "dur": 0.30},
  {"t": 1.00, "type": "tap", "key": "device-Output-MacBook Pro Speakers"},
  {"t": 1.20, "type": "key", "name": "t", "cmd": true},
  {"t": 1.50, "type": "drag", "key": "device-Output-AirPods Pro", "to": "device-Output-MacBook Pro Speakers", "dur": 0.30},
  {"t": 2.15, "type": "tap", "key": "device-Output-Studio Display"},
  {"t": 2.25, "type": "key", "name": "Enter"}
]}
JSON

"${picker[@]}" --window picker --script "$scratch/drag.json" --at 2.40 --size 360x600 \
  --tree "$scratch/drag-result.json" --tree-at 0.50,1.15,1.35,1.90

jq -e '
  [.elements[] | select(.key != null and (.key | startswith("device-Output-")))] as $outputs |
  ($outputs | map(.key)) == ["device-Output-MacBook Pro Speakers", "device-Output-Studio Display", "device-Output-AirPods Pro"] and
  ($outputs[2].label | endswith(", current")) and
  any(.elements[]; .key == "device-Input-MacBook Pro Microphone" and (.label | endswith(", current")))
' "$scratch/drag-result.0.json" "$scratch/drag-result.1.json"

jq -e -s '
  map([.elements[] | select(.key != null and (.key | startswith("device-Output-")))]) as $outputs |
  ($outputs[0][0].key == "device-Output-MacBook Pro Speakers") and
  ($outputs[0][0].label | endswith(", current")) and
  ($outputs[1][0].key == "device-Output-AirPods Pro") and
  ($outputs[1][0].label | endswith(", current"))
' "$scratch/drag-result.2.json" "$scratch/drag-result.json"

jq -e -s '
  map(.elements[] | select(.key == "device-Output-AirPods Pro").rect[1]) as [$start, $down, $bottom, $up, $top] |
  $start < $down and $down < $bottom and
  $top < $up and $up < $bottom and
  $start == $top
' "$scratch/sections.json" "$scratch/drag-result.0.json" "$scratch/drag-result.1.json" \
  "$scratch/drag-result.3.json" "$scratch/drag-result.json"

cat > "$scratch/keys.json" <<'JSON'
{"events": [
  {"t": 0.70, "type": "key", "name": "ArrowDown"},
  {"t": 0.90, "type": "key", "name": "k", "cmd": true},
  {"t": 1.10, "type": "key", "name": "j", "cmd": true},
  {"t": 1.30, "type": "key", "name": "ArrowUp", "cmd": true},
  {"t": 1.50, "type": "key", "name": "Enter"},
  {"t": 1.70, "type": "key", "name": ",", "cmd": true},
  {"t": 1.90, "type": "key", "name": "i", "cmd": true}
]}
JSON

"${picker[@]}" --window picker --script "$scratch/keys.json" --at 2.45 --size 360x550 \
  --tree "$scratch/picker.json" --tree-at 1.00,1.20 --snap "$scratch/picker.png"

jq -e -s '
  map([.elements[] | select(.key != null and (.key | startswith("device-Output-"))) | .key]) ==
  [
    ["device-Output-MacBook Pro Speakers", "device-Output-AirPods Pro", "device-Output-Studio Display"],
    ["device-Output-AirPods Pro", "device-Output-MacBook Pro Speakers", "device-Output-Studio Display"]
  ]
' "$scratch/picker.0.json" "$scratch/picker.1.json"

jq -e '
  [.elements[] | select(.key != null and (.key | startswith("device-Output-")))] as $outputs |
  ($outputs | map(.key)) == ["device-Output-MacBook Pro Speakers", "device-Output-AirPods Pro", "device-Output-Studio Display"] and
  ($outputs[0].label | endswith(", current")) and
  ($outputs[1].label | endswith(", current") | not) and
  any(.elements[]; .key == "device-Input-MacBook Pro Microphone") and
  any(.elements[]; .key == "settings-options") and
  any(.accessibility | .. | objects; .name == "Microphone activity" and (.states | index("unchecked") != null))
' "$scratch/picker.json"

cat > "$scratch/visibility.json" <<'JSON'
{"events": [
  {"t": 0.10, "type": "key", "name": "t", "cmd": true},
  {"t": 0.25, "type": "key", "name": ",", "cmd": true},
  {"t": 0.60, "type": "tap", "key": "visible-devices"},
  {"t": 0.95, "type": "tap", "key": "visible-device-Output-AirPods Pro"},
  {"t": 1.55, "type": "tap", "key": "visible-device-Output-AirPods Pro"},
  {"t": 2.05, "type": "tap", "key": "compact-rows"}
]}
JSON

"${picker[@]}" --window picker --script "$scratch/visibility.json" --at 2.55 --size 360x800 \
  --tree "$scratch/visibility-result.json" --tree-at 1.45

jq -e '
  all(.elements[]; .key != "device-Output-AirPods Pro") and
  any(.elements[]; .key == "device-Output-MacBook Pro Speakers" and (.label | endswith(", current"))) and
  any(.accessibility | .. | objects; .name == "AirPods Pro (Output)" and (.states | index("unchecked") != null))
' "$scratch/visibility-result.0.json"

jq -e '
  [.elements[] | select(.key != null and (.key | startswith("device-Output-")))] as $outputs |
  ($outputs[0].key == "device-Output-AirPods Pro") and
  ($outputs[0].label | endswith(", current")) and
  ($outputs[0].rect[3] < 35) and
  any(.accessibility | .. | objects; .name == "Compact rows" and (.states | index("checked") != null)) and
  any(.elements[]; .text != null and (.text | startswith("Version ")))
' "$scratch/visibility-result.json"

cat > "$scratch/volume.json" <<'JSON'
{"events": [
  {"t": 0.10, "type": "drag", "key": "volume-slider-Output", "dx": 46, "dur": 0.20},
  {"t": 0.50, "type": "key", "name": "ArrowLeft"},
  {"t": 0.70, "type": "key", "name": "m", "cmd": true},
  {"t": 0.95, "type": "drag", "key": "volume-slider-Input", "dx": -40, "dur": 0.20}
]}
JSON

"${picker[@]}" --window picker --script "$scratch/volume.json" --at 1.30 --size 360x650 \
  --tree "$scratch/volume-result.json" --tree-at 0.40

jq -e 'any(.elements[]; .key == "volume-slider-Output" and .role == "slider") and
       any(.elements[]; .key == "volume-slider-Input" and .role == "slider") and
       any(.elements[]; .text == "74%")' "$scratch/volume-result.0.json"
jq -e 'any(.elements[]; .text == "69%") and
       any(.elements[]; .text == "29%") and
       any(.elements[]; .key == "mute-Output" and .label == "Unmute Output")' "$scratch/volume-result.json"

cat > "$scratch/displays.json" <<'JSON'
{"events": [
  {"t": 0.10, "type": "key", "name": "]", "cmd": true},
  {"t": 0.35, "type": "tap", "key": "audio-header"},
  {"t": 1.10, "type": "tap", "key": "displays-header"}
]}
JSON

"${picker[@]}" --window picker --scene displays --size 360x800 --script "$scratch/displays.json" \
  --at 1.50 --tree "$scratch/displays-result.json" --tree-at 0.28
jq -e '
  any(.elements[]; .key == "brightness-studio" and .role == "slider") and
  any(.elements[]; .text == "69%") and
  any(.elements[]; .text == "31%") and
  all(.elements[]; .key != "devices-scroll")
' "$scratch/displays-result.0.json"
jq -e '
  any(.elements[]; .key == "devices-scroll") and
  all(.elements[]; .key != "brightness-studio")
' "$scratch/displays-result.json"

cat > "$scratch/bluetooth.json" <<'JSON'
{"events": [
  {"t": 0.10, "type": "tap", "key": "device-Input-Bluetooth:08-00-27-10-20-30:Input"},
  {"t": 0.55, "type": "key", "name": "Enter"}
]}
JSON

"${picker[@]}" --window picker --scene bluetooth --size 360x900 --script "$scratch/bluetooth.json" \
  --at 0.85 --tree "$scratch/bluetooth-result.json" --tree-at 0.40
jq -e '[.elements[] | select(.label != null and (.label | startswith("Sony Headphones") and endswith("disconnected")))] | length == 2' \
  "$scratch/bluetooth-result.0.json"
jq -e '[.elements[] | select(.label != null and (.label | startswith("Sony Headphones") and (endswith("disconnected") | not)))] | length == 2' \
  "$scratch/bluetooth-result.json"

cat > "$scratch/bluetooth-mouse.json" <<'JSON'
{"events": [
  {"t": 0.20, "type": "tap", "key": "device-Input-Bluetooth:08-00-27-10-20-30:Input"},
  {"t": 0.35, "type": "tap", "key": "device-Input-Bluetooth:08-00-27-10-20-30:Input"},
  {"t": 0.91, "type": "tap", "key": "device-Input-Bluetooth:08-00-27-10-20-30:Input"},
  {"t": 1.05, "type": "tap", "key": "device-Input-Bluetooth:08-00-27-10-20-30:Input"}
]}
JSON

"${picker[@]}" --window picker --scene bluetooth --size 360x900 --script "$scratch/bluetooth-mouse.json" \
  --at 1.30 --tree "$scratch/bluetooth-mouse-result.json" --tree-at 0.70
jq -e '[.elements[] | select(.label != null and (.label | startswith("Sony Headphones") and (endswith("disconnected") | not)))] | length == 2' \
  "$scratch/bluetooth-mouse-result.0.json" "$scratch/bluetooth-mouse-result.json"

"${picker[@]}" --window activity --tree "$scratch/activity.json" --snap "$scratch/activity.png"
jq -e '
  [.elements[].text] | (index("MICROPHONE IN USE") != null) and (index("USB Audio Interface") != null)
' "$scratch/activity.json"
