set shell := ["nu", "--no-config-file", "-c"]
set positional-arguments

check_prefix := ".#checks.aarch64-darwin."

default:
    @just --list

build:
    nix build .#app

ci-check:
    nix fmt -- --ci
    nix shell --inputs-from . nixpkgs#actionlint --command actionlint -config-file .github/actionlint.yaml
    nix shell --inputs-from . nixpkgs#zizmor --command zizmor --offline .github
    nix shell --inputs-from . nixpkgs#typos --command typos
    nu --no-config-file scripts/tests/e2e-state.nu
    nu --no-config-file scripts/tests/nightly.nu
    nu --no-config-file scripts/tests/publish-release.nu
    nu --no-config-file scripts/tests/parse.nu
    nix build --no-link {{ check_prefix }}dependency-cache-keys {{ check_prefix }}layer-boundaries {{ check_prefix }}core-portable

ci-build:
    nix build --no-link {{ check_prefix }}clippy {{ check_prefix }}tests {{ check_prefix }}hawk {{ check_prefix }}picker
    nix build --no-link {{ check_prefix }}stable-identity {{ check_prefix }}changelogithub
    nix build .#app

[script("nu", "--no-config-file")]
bundle-archive out="target/Patchbay.app.tar.gz": build
    def main [out: path] { ^nu --no-config-file scripts/bundle-archive.nu $out }

[script("nu", "--no-config-file")]
e2e app="result" *args:
    def --wrapped main [app: path, ...args: string] { ^nu --no-config-file scripts/e2e.nu run $app ...$args }

[script("nu", "--no-config-file")]
package-release channel *args:
    def --wrapped main [channel: string, ...args: string] { ^nix shell --inputs-from . nixpkgs#python3Packages.dmgbuild --command nu --no-config-file scripts/package-app.nu $channel ...$args }

[script("nu", "--no-config-file")]
pr-title-check title:
    def main [title: string] { ^nu --no-config-file scripts/commit-title.nu title $title }

[script("nu", "--no-config-file")]
ruleset *args:
    def --wrapped main [...args: string] { ^nu --no-config-file scripts/ruleset.nu ...$args }

hawk:
    nix build --no-link {{ check_prefix }}hawk

[script("nu", "--no-config-file")]
docs-images *args:
    def --wrapped main [...args: string] { ^nu --no-config-file scripts/docs-images.nu ...$args }

[script("nu", "--no-config-file")]
social-preview *args:
    def --wrapped main [...args: string] { ^./scripts/social-preview.nu ...$args }

fmt:
    nix fmt
