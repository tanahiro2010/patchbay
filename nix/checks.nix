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
    in
    {
      checks = {
        inherit (config.packages) app;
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
