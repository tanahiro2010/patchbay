{
  pkgs,
  rustToolchain,
  crane,
  commonArgs,
  vendored,
  cargo-hawk,
}:
let
  artifacts =
    version:
    import ../cargo-artifacts.nix {
      inherit
        pkgs
        rustToolchain
        crane
        vendored
        cargo-hawk
        ;
      commonArgs = commonArgs // {
        inherit version;
      };
    };
  dependencyOutputs = patchbay: {
    release = patchbay.releaseArtifacts.outPath;
    debug = patchbay.debugArtifacts.outPath;
    hawk = patchbay.hawkArtifacts.outPath;
    fixtures = patchbay.fixturesBinary.cargoArtifacts.outPath;
  };
  current = dependencyOutputs (artifacts commonArgs.version);
  bumped = dependencyOutputs (artifacts "999.0.0");
in
assert current == bumped;
pkgs.runCommand "patchbay-dependency-cache-keys" { } "touch $out"
