set positional-arguments

check_prefix := ".#checks.aarch64-darwin."

default:
    @{{quote(just_executable())}} --list

build:
    nix build .#app

ci-check:
    nix fmt -- --ci
    nix shell --inputs-from . nixpkgs#actionlint --command actionlint -config-file .github/actionlint.yaml
    nix shell --inputs-from . nixpkgs#zizmor --command zizmor --offline .github
    nix shell --inputs-from . nixpkgs#typos --command typos
    ./scripts/tests/e2e-state.nu
    ./scripts/tests/nightly.nu
    ./scripts/tests/publish-release.nu
    ./scripts/tests/parse.nu
    nix build --no-link {{ check_prefix }}dependency-cache-keys {{ check_prefix }}layer-boundaries {{ check_prefix }}core-portable {{ check_prefix }}e2e-assets {{ check_prefix }}docs-images

ci-build:
    nix build --no-link {{ check_prefix }}clippy {{ check_prefix }}tests {{ check_prefix }}hawk {{ check_prefix }}picker
    nix build --no-link {{ check_prefix }}stable-identity {{ check_prefix }}changelogithub
    nix build .#app

bundle-archive out="target/Patchbay.app.tar.gz": build
    ./scripts/bundle-archive.nu "$@"

size-measure *args:
    ./scripts/size.nu measure result "$@"

size-report *args:
    ./scripts/size.nu report "$@"

warm-tests:
    cargo test --workspace --no-run --locked

e2e app="result" *args:
    ./scripts/e2e.nu run "$@"

package-release channel *args:
    ./scripts/package-app.nu "$@"

pr-title-check title:
    ./scripts/commit-title.nu title "$@"

repo-rules-apply *args:
    ./scripts/repo-rules.nu apply "$@"

repo-rules-diff *args:
    ./scripts/repo-rules.nu diff "$@"

hawk:
    nix build --no-link {{ check_prefix }}hawk

docs-images *args:
    ./scripts/docs-images.nu "$@"

[script("nu", "--no-config-file")]
social-preview *args:
    def --wrapped main [...args: string] { ^./scripts/social-preview.nu ...$args }

fmt:
    nix fmt
