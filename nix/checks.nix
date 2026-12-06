{
  perSystem =
    {
      config,
      craneLib,
      pkgs,
      ...
    }:
    let
      inherit (config.packages.device-switcher)
        commonArgs
        clippySrc
        cargoArtifacts
        dependencyArtifacts
        hardwareArgs
        layerArtifacts
        ;
      withHardware =
        check: args: cacheArgs:
        check (
          commonArgs
          // args
          // {
            cargoArtifacts = check (hardwareArgs // args // cacheArgs // { inherit cargoArtifacts; });
            doInstallCargoArtifacts = false;
          }
        );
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
          pkgs.runCommand "device-switcher-stable-identity" { nativeBuildInputs = [ pkgs.nushell ]; }
            ''
              nu --no-config-file -c '
                use std/assert
                let plist = ^/usr/bin/plutil -convert json -o - ${config.packages.app-stable}/Contents/Info.plist | from json
                assert ("DeviceSwitcherNightlyRevision" not-in ($plist | columns))
              '
              touch "$out"
            '';
        inherit (config.packages.device-switcher) licences;
        picker =
          pkgs.runCommandCC "device-switcher-picker-fixtures"
            {
              nativeBuildInputs = [
                pkgs.nushell
                pkgs.coreutils
              ];
            }
            ''
              "$CC" -dynamiclib ${../scripts/tests/status-item-guard.m} -framework AppKit -o status-item-guard.dylib
              nu --no-config-file ${pickerSources}/check-picker.nu ${pkgs.lib.getExe config.packages.device-switcher-fixtures} --release ${pkgs.lib.getExe config.packages.device-switcher} --status-item-guard "$PWD/status-item-guard.dylib"
              touch "$out"
            '';
        tests = withHardware craneLib.cargoTest {
          doCheck = true;
          cargoExtraArgs = "--locked --workspace";
        } { cargoTestExtraArgs = "--no-run"; };
        clippy =
          withHardware craneLib.cargoClippy
            {
              CLIPPY_CONF_DIR = clippySrc;
              cargoClippyExtraArgs = "--workspace --all-targets -- -D warnings";
            }
            {
              # Clippy also records the workspace manifest by absolute path for member crates.
              src = clippySrc;
              cargoExtraArgs = "--locked --manifest-path ${clippySrc}/Cargo.toml";
              preBuild = ''export CARGO_TARGET_DIR="$PWD/target"'';
            };
        dependency-cache-keys = import ./tests/dependency-cache-keys.nix {
          inherit
            craneLib
            commonArgs
            pkgs
            layerArtifacts
            dependencyArtifacts
            ;
        };
      };
    };
}
