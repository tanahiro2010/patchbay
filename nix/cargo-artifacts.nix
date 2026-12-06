{
  craneLib,
  commonArgs,
  lib,
  runCommand,
  tooling ? false,
}:
let
  artifactArgs = builtins.removeAttrs commonArgs [ "src" ] // {
    version = "0.0.0";
  };
  dummySrc = craneLib.mkDummySrc { inherit (commonArgs) src; };
  baseDeps = craneLib.buildDepsOnly (artifactArgs // { inherit dummySrc; });
  cargoExtraArgs =
    "--locked --package device-switcher" + lib.optionalString tooling " --features rune/tooling";
  appBuild = "cargoWithProfile build ${cargoExtraArgs}";
  dependencyArtifacts =
    if tooling then
      craneLib.mkCargoDerivation (
        artifactArgs
        // {
          pname = "device-switcher-tooling-deps";
          src = dummySrc;
          cargoArtifacts = baseDeps;
          buildPhaseCargoCommand = appBuild;
        }
      )
    else
      baseDeps;

  layerDummySrc = craneLib.mkDummySrc {
    inherit (commonArgs) src;
    cleanCargoTomlFilter =
      path:
      lib.take 2 path == [
        "workspace"
        "lints"
      ]
      || craneLib.filters.cargoTomlDefault path;
  };
  stableLayers = [
    {
      name = "hardware";
      crates = [
        "types"
        "callback"
        "audio"
        "display"
      ];
    }
    {
      name = "core";
      crates = [ "core" ];
    }
  ];
  sourceFor =
    crates: extraFiles:
    let
      realSource = lib.fileset.toSource {
        root = ../.;
        fileset = lib.fileset.intersection (lib.fileset.fromSource commonArgs.src) (
          lib.fileset.unions ((map (name: ../crates/${name}) crates) ++ extraFiles)
        );
      };
    in
    runCommand "source" { } ''
      cp -R ${layerDummySrc} "$out"
      chmod -R u+w "$out"
      ${lib.concatMapStringsSep "\n" (name: ''rm -rf "$out/crates/${name}"'') crates}
      cp -R ${realSource}/. "$out"
    '';
  buildLayer =
    previous: layer:
    let
      crates = previous.crates ++ layer.crates;
      args = artifactArgs // {
        pname = "device-switcher-${layer.name}";
        src = sourceFor crates [ ];
        cargoArtifacts = previous.cargoArtifacts;
        doInstallCargoArtifacts = true;
      };
      cargoArtifacts = craneLib.mkCargoDerivation (
        args
        // {
          # Building the app target unifies dependency features exactly as in the final binary.
          buildPhaseCargoCommand = appBuild;
        }
      );
    in
    {
      inherit args cargoArtifacts crates;
      layerArtifacts = previous.layerArtifacts // {
        ${layer.name} = cargoArtifacts;
      };
    };
  stable = lib.foldl' buildLayer {
    crates = [ ];
    cargoArtifacts = dependencyArtifacts;
    layerArtifacts = { };
  } stableLayers;
  chain = buildLayer stable {
    name = "ui";
    crates = [ "ui" ];
  };
in
{
  clippySrc = sourceFor stable.crates [ ../clippy.toml ];
  stableLayerArgs = stable.args // {
    inherit (stable) cargoArtifacts;
  };
  inherit (chain) cargoArtifacts layerArtifacts;
  inherit cargoExtraArgs dependencyArtifacts;
}
