{
  craneLib,
  commonArgs,
  pkgs,
  layerArtifacts,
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
  displayChange = without ../../crates/display/src/lib.rs;
  typesChange = without ../../crates/types/src/modes.rs;
  allLayers =
    predicate:
    lib.all (name: predicate name layerArtifacts.${name}) (builtins.attrNames layerArtifacts);
in
assert dependencyArtifacts.drvPath == versionBump.dependencyArtifacts.drvPath;
assert allLayers (name: layer: layer.drvPath == versionBump.layerArtifacts.${name}.drvPath);
assert dependencyArtifacts.drvPath == viewChange.dependencyArtifacts.drvPath;
assert allLayers (name: layer: layer.drvPath == viewChange.layerArtifacts.${name}.drvPath);
assert dependencyArtifacts.drvPath == displayChange.dependencyArtifacts.drvPath;
assert allLayers (name: layer: layer.drvPath != displayChange.layerArtifacts.${name}.drvPath);
assert dependencyArtifacts.drvPath == typesChange.dependencyArtifacts.drvPath;
assert allLayers (name: layer: layer.drvPath != typesChange.layerArtifacts.${name}.drvPath);
pkgs.runCommand "device-switcher-dependency-cache-keys" { } "touch $out"
