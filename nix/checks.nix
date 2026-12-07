{
  perSystem =
    {
      config,
      craneLib,
      pkgs,
      ...
    }:
    let
      inherit (config.packages.patchbay)
        commonArgs
        clippySrc
        dependencyArtifacts
        stableLayerArgs
        layerArtifacts
        ;
      withStableLayers =
        check: args: cacheArgs:
        check (
          commonArgs
          // args
          // {
            cargoArtifacts = check (stableLayerArgs // args // cacheArgs);
            doInstallCargoArtifacts = false;
          }
        );
      workspaceCheck =
        name: args:
        craneLib.mkCargoDerivation (
          commonArgs
          // {
            pname = "patchbay-${name}";
            cargoArtifacts = null;
            doInstallCargoArtifacts = false;
            installPhaseCommand = "touch $out";
          }
          // args
        );
      repoCheck =
        name: inputs: script:
        pkgs.runCommand name { nativeBuildInputs = [ pkgs.nushell ] ++ inputs; } ''
          cd ${./..}
          nu --no-config-file --commands ${pkgs.lib.escapeShellArg script}
          touch $out
        '';
      pickerSources = pkgs.lib.fileset.toSource {
        root = ../scripts;
        fileset = pkgs.lib.fileset.unions [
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
        inherit (config.packages.patchbay) licences;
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
              nu --no-config-file ${pickerSources}/check-picker.nu ${pkgs.lib.getExe config.packages.patchbay-fixtures} --release ${pkgs.lib.getExe config.packages.patchbay} --status-item-guard "$PWD/status-item-guard.dylib"
              touch "$out"
            '';
        layer-boundaries = workspaceCheck "layer-boundaries" {
          nativeBuildInputs = [
            pkgs.nushell
            pkgs.jq
          ];
          buildPhaseCargoCommand = "nu --no-config-file ${../scripts/layer-boundaries.nu}";
        };
        core-portable = workspaceCheck "core-portable" {
          buildPhaseCargoCommand = "cargo check --offline --locked --tests -p patchbay-core -p patchbay-types --target x86_64-unknown-linux-gnu";
        };
        tests = withStableLayers craneLib.cargoTest {
          doCheck = true;
          cargoExtraArgs = "--locked --workspace";
        } { cargoTestExtraArgs = "--no-run"; };
        clippy =
          withStableLayers craneLib.cargoClippy
            {
              cargoClippyExtraArgs = "--workspace --all-targets -- -D warnings";
            }
            {
              src = clippySrc;
              cargoExtraArgs = "--locked --manifest-path ${clippySrc}/Cargo.toml";
              preBuild = ''export CARGO_TARGET_DIR="$PWD/target"'';
            };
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
          inherit
            craneLib
            commonArgs
            pkgs
            layerArtifacts
            dependencyArtifacts
            ;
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
      };
    };
}
