{ inputs, self, ... }:
{
  flake.packages.x86_64-linux.rust-toolchain = import ./rust-toolchain.nix {
    rust-bin = inputs.rust-overlay.lib.mkRustBin { } inputs.nixpkgs.legacyPackages.x86_64-linux;
  };

  perSystem =
    { config, pkgs, ... }:
    let
      rustToolchain = import ./rust-toolchain.nix {
        rust-bin = inputs.rust-overlay.lib.mkRustBin { } pkgs;
      };
      mkApp = pkgs.callPackage ../package.nix {
        inherit rustToolchain;
        inherit (inputs) crane;
        inherit (config.packages) cargo-hawk;
      };
      build = self.revCount or 0;
      app = mkApp {
        inherit build;
        nightlyRev = self.shortRev or self.dirtyShortRev or "unknown";
      };
    in
    {
      _module.args = { inherit rustToolchain; };
      packages = {
        inherit app;
        default = app;
        app-stable = mkApp { inherit build; };
        patchbay = app.binary;
        patchbay-fixtures = app.binary.fixturesBinary;
        changelogithub = pkgs.callPackage ./changelogithub { };
        blacksmith = pkgs.callPackage ./blacksmith.nix { };
        rust-toolchain = rustToolchain;
      };
    };
}
