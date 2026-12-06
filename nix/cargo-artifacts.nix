{
  craneLib,
  commonArgs,
  lib,
  runCommand,
}:
let
  dependencyArgs = builtins.removeAttrs commonArgs [ "src" ] // {
    version = "0.0.0";
    dummySrc = craneLib.mkDummySrc { inherit (commonArgs) src; };
  };
  dependencyArtifacts = craneLib.buildDepsOnly dependencyArgs;
  hardwareSource = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../crates/audio/src
      ../crates/display/src
    ];
  };
  hardwareWorkspace = runCommand "device-switcher-hardware-source" { } ''
    cp -R ${dependencyArgs.dummySrc} "$out"
    chmod -R u+w "$out"
    cp -R ${hardwareSource}/crates/audio/src/. "$out/crates/audio/src/"
    cp -R ${hardwareSource}/crates/display/src/. "$out/crates/display/src/"
  '';
  cargoArtifacts = craneLib.mkCargoDerivation (
    (builtins.removeAttrs dependencyArgs [ "dummySrc" ])
    // {
      pname = "device-switcher-hardware";
      src = hardwareWorkspace;
      cargoArtifacts = dependencyArtifacts;
      buildPhaseCargoCommand = ''
        touch crates/display/src/lib.rs crates/audio/src/lib.rs
        cargoWithProfile build --offline --locked --package device-switcher-audio
      '';
      doInstallCargoArtifacts = true;
    }
  );
in
{
  inherit cargoArtifacts dependencyArtifacts;
}
