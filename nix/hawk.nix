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
      inherit (config.packages.device-switcher) dependencyArtifacts;
      commonArgs = builtins.removeAttrs config.packages.device-switcher.commonArgs [ "cargoDeps" ];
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
      # Hawk fingerprints the absolute workspace root. Only its external dependencies are portable.
      hawkArtifacts = craneLib.buildDepsOnly (
        builtins.removeAttrs hawkArgs [ "src" ]
        // {
          inherit (dependencyArtifacts) version;
          dummySrc = dependencyArtifacts.src;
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
