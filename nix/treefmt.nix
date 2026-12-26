{ inputs, ... }:
let
  treefmt =
    { lib, pkgs, ... }:
    {
      projectRootFile = "flake.nix";

      programs = {
        deadnix.enable = true;
        nixfmt.enable = true;
        statix.enable = true;
        typos = {
          enable = true;
          configFile = "./typos.toml";
          autoFix = false;
        };
      };

      settings.global.excludes = [
        ".github/tagpr-template.md"
        "flake.lock"
        "VERSION"
        "*.png"
      ];

      settings.formatter = {
        deadnix.priority = 1;
        statix.priority = 2;
        nixfmt.priority = 3;
        oxfmt = {
          command = lib.getExe pkgs.oxfmt;
          options = [ "--no-error-on-unmatched-pattern" ];
          includes = [ "*" ];
          priority = 4;
        };
        actionlint = {
          command = lib.getExe pkgs.actionlint;
          includes = [
            ".github/workflows/*.yaml"
            ".github/workflows/*.yml"
          ];
          priority = 5;
        };
        zizmor = {
          command = lib.getExe pkgs.zizmor;
          options = [
            "--offline"
            "--min-severity"
            "high"
            "--min-confidence"
            "high"
          ];
          includes = [
            ".github/workflows/*.yaml"
            ".github/workflows/*.yml"
          ];
          priority = 6;
        };
        nufmt = {
          command = lib.getExe pkgs.nufmt;
          includes = [ "*.nu" ];
          priority = 7;
        };
        comments = {
          command = lib.getExe (
            pkgs.writeShellApplication {
              name = "patchbay-comment-lint";
              runtimeInputs = [
                pkgs.ast-grep
                pkgs.gnugrep
              ];
              text = ''
                if grep -n 'ast-grep[-]ignore' "$@"; then
                  echo 'Comments cannot be suppressed.' >&2
                  exit 1
                fi
                ast-grep scan --config ${
                  import ./comment-lint.nix { inherit lib pkgs; }
                } --custom-languages allow --report-style short "$@"
              '';
            }
          );
          includes = [
            "*.js"
            "*.mjs"
            "*.nix"
            "*.nu"
            "*.py"
            "*.toml"
            "*.yaml"
            "*.yml"
            "justfile"
          ];
          priority = 8;
        };
      };
    };
in
{
  perSystem.treefmt = treefmt;

  flake.formatter.x86_64-linux = inputs.treefmt-nix.lib.mkWrapper inputs.nixpkgs.legacyPackages.x86_64-linux treefmt;
}
