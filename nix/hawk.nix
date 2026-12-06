{ inputs, ... }:
{
  perSystem =
    {
      config,
      craneLib,
      pkgs,
      ...
    }:
    let
      cargoHawk = (pkgs.extend inputs.rust-overlay.overlays.default).callPackage ./cargo-hawk.nix { };
      commonArgs = builtins.removeAttrs config.packages.device-switcher.passthru.commonArgs [
        "cargoDeps"
      ];
      hawkArgs = commonArgs // {
        pname = "device-switcher-hawk";
        nativeBuildInputs = (commonArgs.nativeBuildInputs or [ ]) ++ [ cargoHawk ];
        doCheck = false;
      };
      productionConfig = pkgs.writeText "device-switcher-hawk.toml" ''
        [[production]]
        package = "device-switcher"
        bin = "device-switcher"
        reason = "the distributed menu bar application"
      '';
      hawkArtifacts = craneLib.buildDepsOnly (
        hawkArgs
        // {
          buildPhaseCargoCommand = "cargo-hawk check --manifest-path Cargo.toml --config ${productionConfig}";
        }
      );
      hawkCheck = craneLib.mkCargoDerivation (
        hawkArgs
        // {
          cargoArtifacts = hawkArtifacts;
          buildPhaseCargoCommand = "cargo-hawk check --manifest-path Cargo.toml --config ${../hawk.toml} -D warnings";
          doInstallCargoArtifacts = false;
          installPhaseCommand = "touch $out";
        }
      );
    in
    {
      packages.cargo-hawk = cargoHawk;
      checks.hawk = hawkCheck;
    };
}
