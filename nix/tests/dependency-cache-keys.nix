{
  craneLib,
  commonArgs,
  pkgs,
  cargoArtifacts,
  dependencyArtifacts,
}:
let
  versionBump = import ../cargo-artifacts.nix {
    inherit craneLib;
    inherit (pkgs) lib runCommand;
    commonArgs = commonArgs // {
      version = "999.0.0";
    };
  };
in
assert dependencyArtifacts.drvPath == versionBump.dependencyArtifacts.drvPath;
assert cargoArtifacts.drvPath == versionBump.cargoArtifacts.drvPath;
pkgs.runCommand "device-switcher-dependency-cache-keys" { } "touch $out"
