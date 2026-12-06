check_prefix := ".#checks.aarch64-darwin."

default:
    @just --list

build:
    nix build .#app

ci-check:
    nix fmt -- --ci
    nix shell --inputs-from . nixpkgs#actionlint --command actionlint -config-file .github/actionlint.yaml
    nix build --no-link {{ check_prefix }}dependency-cache-keys

ci-build:
    nix build --no-link {{ check_prefix }}clippy {{ check_prefix }}tests {{ check_prefix }}hawk
    nix build .#app

bundle-archive out="target/Device-Switcher.app.tar.gz": build
    #!/usr/bin/env bash
    set -euo pipefail
    scratch="$(mktemp -d)"
    trap 'rm -rf "$scratch"' EXIT
    mkdir -p "$(dirname {{ quote(out) }})"
    cp -RL "$(realpath result)" "$scratch/Device Switcher.app"
    tar -czf {{ quote(out) }} -C "$scratch" "Device Switcher.app"

e2e app:
    nu --no-config-file scripts/e2e.nu {{ quote(app) }}

hawk:
    nix build --no-link {{ check_prefix }}hawk

fmt:
    nix fmt
