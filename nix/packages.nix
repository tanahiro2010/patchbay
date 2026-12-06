{ inputs, ... }:
{
  perSystem =
    { pkgs, ... }:
    let
      rustToolchain = import ./rust-toolchain.nix {
        rust-bin = inputs.rust-overlay.lib.mkRustBin { } pkgs;
      };
      craneLib = (inputs.crane.mkLib pkgs).overrideToolchain rustToolchain;
      app = pkgs.callPackage ../package.nix {
        inherit craneLib;
        runeSource = inputs.rune-source;
      };
    in
    {
      _module.args = { inherit craneLib rustToolchain; };
      packages = {
        inherit app;
        default = app;
        device-switcher = app.binary;
        rust-toolchain = rustToolchain;
      };
    };
}
