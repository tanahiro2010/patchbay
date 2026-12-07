{ inputs, self, ... }:
{
  flake.packages.x86_64-linux.rust-toolchain = import ./rust-toolchain.nix {
    rust-bin = inputs.rust-overlay.lib.mkRustBin { } inputs.nixpkgs.legacyPackages.x86_64-linux;
  };

  perSystem =
    { pkgs, ... }:
    let
      rustToolchain = import ./rust-toolchain.nix {
        rust-bin = inputs.rust-overlay.lib.mkRustBin { } pkgs;
      };
      craneLib = (inputs.crane.mkLib pkgs).overrideToolchain rustToolchain;
      mkApp = pkgs.callPackage ../package.nix {
        inherit craneLib rustToolchain;
        runeSource = inputs.rune-source;
      };
      build = self.revCount or 0;
      app = mkApp {
        inherit build;
        nightlyRev = self.shortRev or self.dirtyShortRev or "unknown";
      };
    in
    {
      _module.args = { inherit craneLib rustToolchain; };
      packages = {
        inherit app;
        default = app;
        app-stable = mkApp { inherit build; };
        patchbay = app.binary;
        patchbay-fixtures = (mkApp { tooling = true; }).binary;
        changelogithub = pkgs.callPackage ./changelogithub { };
        blacksmith = pkgs.callPackage ./blacksmith.nix { };
        rust-toolchain = rustToolchain;
      };
    };
}
