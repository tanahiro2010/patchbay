{ ... }:
{
  perSystem =
    { pkgs, rustToolchain, ... }:
    {
      treefmt = {
        projectRootFile = "flake.nix";

        programs = {
          nixfmt.enable = true;
          rustfmt = {
            enable = true;
            package = rustToolchain;
            edition = "2024";
          };
        };

        settings.formatter.nufmt = {
          command = pkgs.lib.getExe pkgs.nufmt;
          includes = [ "*.nu" ];
        };
      };
    };
}
