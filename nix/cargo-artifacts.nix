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
  audioSource = lib.fileset.toSource {
    root = ../.;
    fileset = ../crates/audio/src;
  };
  audioWorkspace = runCommand "device-switcher-audio-source" { } ''
    cp -R ${dependencyArgs.dummySrc} "$out"
    chmod -R u+w "$out"
    cp -R ${audioSource}/crates/audio/src/. "$out/crates/audio/src/"
  '';
  cargoArtifacts = craneLib.mkCargoDerivation (
    (builtins.removeAttrs dependencyArgs [ "dummySrc" ])
    // {
      pname = "device-switcher-audio";
      src = audioWorkspace;
      cargoArtifacts = dependencyArtifacts;
      buildPhaseCargoCommand = "cargoWithProfile build --offline --locked --package device-switcher-audio";
      doInstallCargoArtifacts = true;
    }
  );
in
{
  inherit cargoArtifacts dependencyArtifacts;
}
