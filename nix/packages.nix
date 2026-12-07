{ inputs, ... }:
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
      app = pkgs.callPackage ../package.nix {
        inherit rustToolchain;
        inherit (inputs) crane;
        inherit (config.packages) cargo-hawk;
      };
      dmg-background =
        pkgs.runCommand "patchbay-dmg-background"
          {
            nativeBuildInputs = [ pkgs.resvg ];
          }
          ''
            mkdir $out
            for scale in 1 2; do
              name=background; [ $scale = 2 ] && name=background@2x
              resvg --skip-system-fonts --use-fonts-dir ${pkgs.inter}/share/fonts \
                -w $((660 * scale)) -h $((400 * scale)) ${../packaging/dmg/background.svg} $out/$name.png
            done
          '';
    in
    {
      _module.args = { inherit rustToolchain; };
      packages = {
        inherit app dmg-background;
        default = app;
        patchbay = app.binary;
        patchbay-fixtures = app.binary.fixturesBinary;
        changelogithub = pkgs.callPackage ./changelogithub { };
        blacksmith = pkgs.callPackage ./blacksmith.nix { };
        rust-toolchain = rustToolchain;
      };
    };
}
