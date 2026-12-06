{
  perSystem =
    {
      config,
      craneLib,
      pkgs,
      ...
    }:
    let
      inherit (config.packages.device-switcher) commonArgs cargoArtifacts dependencyArtifacts;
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
        tests = craneLib.cargoTest (
          commonArgs
          // {
            inherit cargoArtifacts;
            doCheck = true;
            cargoTestExtraArgs = "--workspace";
          }
        );
        clippy = craneLib.cargoClippy (
          commonArgs
          // {
            inherit cargoArtifacts;
            cargoClippyExtraArgs = "--workspace --all-targets -- -D warnings";
          }
        );
        dependency-cache-keys = import ./tests/dependency-cache-keys.nix {
          inherit
            craneLib
            commonArgs
            pkgs
            cargoArtifacts
            dependencyArtifacts
            ;
        };
      };
    };
}
