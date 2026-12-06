#!/usr/bin/env nix
#! nix shell --inputs-from .. nixpkgs#bash nixpkgs#coreutils --command bash
set -euo pipefail

out="${1:?Pass the output archive path}"
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT
mkdir -p "$(dirname "$out")"
cp -RL "$(realpath result)" "$scratch/Device Switcher.app"
chmod -R u+w "$scratch/Device Switcher.app"
tar -czf "$out" -C "$scratch" "Device Switcher.app"
