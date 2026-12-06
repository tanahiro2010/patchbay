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
  sourceFor =
    files:
    let
      realSource = lib.fileset.toSource {
        root = ../.;
        fileset = lib.fileset.intersection (lib.fileset.fromSource commonArgs.src) (
          lib.fileset.unions files
        );
      };
    in
    runCommand "source" { } ''
      cp -R ${layerDummySrc} "$out"
      chmod -R u+w "$out"
      cp -R ${realSource}/. "$out"
    '';
  hardwareCrates = [
    ../crates/audio
    ../crates/display
  ];
  hardwareArgs = artifactArgs // {
    pname = "device-switcher-hardware";
    src = sourceFor hardwareCrates;
    cargoArtifacts = dependencyArtifacts;
    doInstallCargoArtifacts = true;
  };
  cargoArtifacts = craneLib.mkCargoDerivation (
    hardwareArgs
    // {
      # Building the app target unifies dependency features exactly as in the final binary.
      buildPhaseCargoCommand = appBuild;
    }
  );
in
{
  clippySrc = sourceFor (hardwareCrates ++ [ ../clippy.toml ]);
  inherit
    cargoArtifacts
    cargoExtraArgs
    dependencyArtifacts
    hardwareArgs
    ;
}
