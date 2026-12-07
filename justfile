set lazy
set positional-arguments

rust_checks := "app app-stable clippy tests hawk picker stable-identity changelogithub"
system := `nix eval --impure --raw --expr builtins.currentSystem`

default:
    @{{quote(just_executable())}} --list

build:
    nix build .#app

# Every flake check except the Rust builds, so a new quick check runs here
ci-check:
    #!/usr/bin/env bash
    set -euo pipefail
    ./scripts/tests/e2e-state.nu
    ./scripts/tests/nightly.nu
    ./scripts/tests/publish-release.nu
    ./scripts/tests/parse.nu
    checks=()
    for name in $(nix eval --raw .#checks.{{ system }} --apply 'checks: toString (builtins.attrNames checks)'); do
      case " {{ rust_checks }} " in
        *" $name "*) ;;
        *) checks+=(".#checks.{{ system }}.$name") ;;
      esac
    done
    nix build --no-link "${checks[@]}"

ci-build:
    nix build --no-link {{ prepend('.#checks.' + system + '.', rust_checks) }}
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
    nix build --no-link .#checks.{{ system }}.hawk

docs-images *args:
    ./scripts/docs-images.nu "$@"

[script("nu", "--no-config-file")]
social-preview *args:
    def --wrapped main [...args: string] { ^./scripts/social-preview.nu ...$args }

formatter:
    nix build --no-link .#formatter.{{ system }}

fmt:
    nix fmt
