{
  perSystem =
    {
      config,
      pkgs,
      rustToolchain,
      ...
    }:
    {
      devShells.default = pkgs.mkShell {
        packages = [
          rustToolchain
          pkgs.actionlint
          pkgs.just
          pkgs.nushell
          pkgs.nufmt
          pkgs.oxipng
          config.packages.blacksmith
          config.packages.cargo-hawk
          config.treefmt.build.wrapper
          config.repo-hooks.runner
        ];
        PATCHBAY_M1DDC = pkgs.lib.getExe pkgs.m1ddc;
        inherit (config.repo-hooks) shellHook;
      };
    };
}
