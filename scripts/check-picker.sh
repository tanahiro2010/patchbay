#!/usr/bin/env bash
set -euo pipefail

scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT

cargo run --locked -- --window picker --tree "$scratch/sections.json"
jq -e '
  (.elements[] | select(.key == "device-Output-AirPods Pro").rect) as $output |
  (.elements[] | select(.key == "device-Input-MacBook Pro Microphone").rect) as $input |
  $output[0] == $input[0] and
  $output[2] == $input[2] and
  $output[1] + $output[3] <= $input[1]
' "$scratch/sections.json"

cat > "$scratch/keys.json" <<'JSON'
{"events": [
  {"t": 0.35, "type": "type", "text": "pro output"},
  {"t": 0.70, "type": "key", "name": "ArrowDown"},
  {"t": 0.90, "type": "key", "name": "k", "cmd": true},
  {"t": 1.10, "type": "key", "name": "j", "cmd": true},
  {"t": 1.30, "type": "key", "name": "ArrowUp", "cmd": true},
  {"t": 1.50, "type": "key", "name": "Enter"},
  {"t": 1.70, "type": "key", "name": ",", "cmd": true},
  {"t": 1.90, "type": "key", "name": "i", "cmd": true}
]}
JSON

cargo run --locked -- --window picker --script "$scratch/keys.json" --at 2.45 --size 360x550 \
  --tree "$scratch/picker.json" --tree-at 1.00,1.20 --snap "$scratch/picker.png"

jq -e -s '
  map([.elements[] | select(.key != null and (.key | startswith("device-Output-"))) | .key]) ==
  [
    ["device-Output-MacBook Pro Speakers", "device-Output-AirPods Pro"],
    ["device-Output-AirPods Pro", "device-Output-MacBook Pro Speakers"]
  ]
' "$scratch/picker.0.json" "$scratch/picker.1.json"

jq -e '
  [.elements[] | select(.key != null and (.key | startswith("device-Output-")))] as $outputs |
  ($outputs | map(.key)) == ["device-Output-MacBook Pro Speakers", "device-Output-AirPods Pro"] and
  ($outputs[0].label | endswith(", current")) and
  ($outputs[1].label | endswith(", current") | not) and
  ([.elements[] | select(.key != null and (.key | startswith("device-Input-")))] | length == 0) and
  any(.elements[]; .key == "settings-options") and
  any(.accessibility | .. | objects; .name == "Microphone activity" and (.states | index("unchecked") != null))
' "$scratch/picker.json"

cargo run --locked -- --window activity --tree "$scratch/activity.json" --snap "$scratch/activity.png"
jq -e '
  [.elements[].text] | (index("MICROPHONE IN USE") != null) and (index("USB Audio Interface") != null)
' "$scratch/activity.json"
