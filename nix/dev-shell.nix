{
  perSystem =
    {
      config,
      pkgs,
      rustToolchain,
      ...
    }:
    let
      rustWithEditorSupport = rustToolchain.override (old: {
        extensions = old.extensions ++ [
          "rust-src"
          "rust-analyzer"
        ];
      });
      formatters = with pkgs; [
        nufmt
        config.treefmt.build.wrapper
        typos
        oxfmt
        actionlint
        zizmor
        gitleaks
      ];
    in
    {
      devShells.default = pkgs.mkShell {
        inputsFrom = [ config.packages.patchbay ];
        packages =
          with pkgs;
          [
            rustWithEditorSupport
            nushell
            just
            oxipng
            config.packages.blacksmith
            config.packages.cargo-hawk
          ]
          ++ formatters
          ++ [ config.repo-hooks.runner ];
        PATCHBAY_M1DDC = pkgs.lib.getExe pkgs.m1ddc;
        inherit (config.repo-hooks) shellHook;
      };
    };
}
