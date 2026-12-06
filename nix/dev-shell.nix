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
          pkgs.jq
          pkgs.just
          pkgs.nushell
          pkgs.nufmt
          config.packages.cargo-hawk
          config.treefmt.build.wrapper
          config.repo-hooks.runner
        ];
        DEVICE_SWITCHER_M1DDC = pkgs.lib.getExe pkgs.m1ddc;
        inherit (config.repo-hooks) shellHook;
      };
    };
}
