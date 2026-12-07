{ lib, inputs, ... }:
{
  perSystem =
    {
      config,
      pkgs,
      rustToolchain,
      ...
    }:
    let
      inherit (config.packages) patchbay;
      repoCheck =
        name: inputs: script:
        pkgs.runCommand name { nativeBuildInputs = [ pkgs.nushell ] ++ inputs; } ''
          cd ${./..}
          nu --no-config-file --commands ${pkgs.lib.escapeShellArg script}
          touch $out
        '';
      pickerSources = lib.fileset.toSource {
        root = ../scripts;
        fileset = lib.fileset.unions [
          ../scripts/check-picker.nu
          ../scripts/fixtures/picker
        ];
      };
    in
    {
      checks = {
        inherit (config.packages) app app-stable changelogithub;
        stable-identity =
          pkgs.runCommand "patchbay-stable-identity" { nativeBuildInputs = [ pkgs.nushell ]; }
            ''
              nu --no-config-file -c '
                use std/assert
                let plist = ^/usr/bin/plutil -convert json -o - ${config.packages.app-stable}/Contents/Info.plist | from json
                assert ("PatchbayNightlyRevision" not-in ($plist | columns))
              '
              touch "$out"
            '';
        inherit (patchbay) licences hawk;
        lint-and-test = patchbay.lintAndTest;
        e2e-assets =
          repoCheck "patchbay-e2e-assets" [ pkgs.coreutils pkgs.jq pkgs.bash pkgs.zip pkgs.unzip ]
            ''
              nu scripts/tests/e2e-state.nu
              nu scripts/tests/nightly.nu
              nu scripts/tests/publish-release.nu
              nu scripts/tests/e2e-assets.nu
              nu scripts/tests/e2e-comment.nu
              nu scripts/tests/e2e-recording.nu
              nu scripts/tests/size.nu
            '';
        docs-images = repoCheck "patchbay-docs-images" [ ] ''
          nu scripts/tests/docs-images.nu
          nu scripts/docs-images.nu check
        '';
        picker =
          pkgs.runCommandCC "patchbay-picker-fixtures"
            {
              nativeBuildInputs = [
                pkgs.nushell
                pkgs.coreutils
              ];
            }
            ''
              "$CC" -dynamiclib ${../scripts/tests/status-item-guard.m} -framework AppKit -o status-item-guard.dylib
              nu --no-config-file ${pickerSources}/check-picker.nu ${lib.getExe config.packages.patchbay-fixtures} --release ${lib.getExe patchbay} --status-item-guard "$PWD/status-item-guard.dylib"
              touch "$out"
            '';
        layer-boundaries =
          pkgs.runCommand "patchbay-layer-boundaries"
            {
              nativeBuildInputs = [
                rustToolchain
                pkgs.nushell
                pkgs.jq
              ];
            }
            ''
              export HOME=$TMPDIR CARGO_HOME=$TMPDIR/cargo
              mkdir -p $CARGO_HOME
              cp ${patchbay.vendored}/config.toml $CARGO_HOME/config.toml
              cd ${patchbay.commonArgs.src}
              nu --no-config-file ${../scripts/layer-boundaries.nu}
              touch $out
            '';
        treefmt-typos-report-only =
          pkgs.runCommand "patchbay-treefmt-typos-report-only"
            { nativeBuildInputs = [ config.treefmt.build.wrapper ]; }
            ''
              export HOME=$TMPDIR
              mkdir repo
              cd repo
              touch flake.nix
              cp ${../typos.toml} typos.toml
              text='teh behaviour' # spellchecker:disable-line
              printf '%s\n' "$text" > notes.txt
              if treefmt --no-cache notes.txt; then
                echo "treefmt accepted a typo instead of reporting it" >&2
                exit 1
              fi
              if [ "$(cat notes.txt)" != "$text" ]; then
                echo "typos rewrote notes.txt: $(cat notes.txt)" >&2
                exit 1
              fi
              touch $out
            '';
        dependency-cache-keys = import ./tests/dependency-cache-keys.nix {
          inherit pkgs rustToolchain;
          inherit (inputs) crane;
          inherit (patchbay) commonArgs vendored;
          inherit (config.packages) cargo-hawk;
        };
        renovate = repoCheck "patchbay-renovate" [ ] "nu scripts/tests/renovate.nu";
        commit-title = repoCheck "patchbay-commit-title" [ ] "nu scripts/tests/commit-title.nu";
        gitleaks = repoCheck "patchbay-gitleaks" [ pkgs.gitleaks ] ''
          ^gitleaks detect --source . --config .gitleaks.toml --no-git --redact
        '';
        nushell-ide-check = repoCheck "patchbay-nushell-ide-check" [ ] ''
          let errors = glob scripts/**/*.nu | each {|script|
            nu --no-config-file --ide-check 10 $script | complete | get stdout | lines | each { from json }
            | where severity? == "Error" | insert file $script
          } | flatten
          if ($errors | is-not-empty) {
            error make {msg: ($errors | select file message | to text)}
          }
        '';
        update-rune = repoCheck "patchbay-update-rune" [ ] "nu scripts/tests/update-rune.nu";
      };
    };
}
