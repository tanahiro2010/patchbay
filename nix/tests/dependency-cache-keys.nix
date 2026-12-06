{
  craneLib,
  commonArgs,
  pkgs,
  cargoArtifacts,
  dependencyArtifacts,
}:
let
  inherit (pkgs) lib;
  artifactsWith =
    overrides:
    import ../cargo-artifacts.nix {
      inherit craneLib;
      inherit (pkgs) lib runCommand;
      commonArgs = commonArgs // overrides;
    };
  without =
    file:
    artifactsWith {
      src = lib.fileset.toSource {
        root = ../..;
        fileset = lib.fileset.difference (lib.fileset.fromSource commonArgs.src) file;
      };
    };
  versionBump = artifactsWith { version = "999.0.0"; };
  viewChange = without ../../src/view.rs;
  displayChange = without ../../crates/display/src/modes.rs;
in
assert dependencyArtifacts.drvPath == versionBump.dependencyArtifacts.drvPath;
assert cargoArtifacts.drvPath == versionBump.cargoArtifacts.drvPath;
assert dependencyArtifacts.drvPath == viewChange.dependencyArtifacts.drvPath;
assert cargoArtifacts.drvPath == viewChange.cargoArtifacts.drvPath;
assert dependencyArtifacts.drvPath == displayChange.dependencyArtifacts.drvPath;
assert cargoArtifacts.drvPath != displayChange.cargoArtifacts.drvPath;
pkgs.runCommand "device-switcher-dependency-cache-keys" { } "touch $out"
