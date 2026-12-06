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
        inherit (config.repo-hooks) shellHook;
      };
    };
}
