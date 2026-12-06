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
        inherit (config.packages) app;
        inherit (config.packages.device-switcher) licences;
        picker =
          pkgs.runCommand "device-switcher-picker-fixtures" { nativeBuildInputs = [ pkgs.nushell ]; }
            ''
              nu --no-config-file ${pickerSources}/check-picker.nu ${pkgs.lib.getExe config.packages.device-switcher-fixtures}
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
