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

        settings.formatter = {
          nixfmt.priority = 1;
          nufmt = {
            command = pkgs.lib.getExe pkgs.nufmt;
            includes = [ "*.nu" ];
            priority = 2;
          };
          rustfmt.priority = 3;
          comments = {
            command = pkgs.lib.getExe (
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
                    import ./comment-lint.nix {
                      inherit pkgs;
                      inherit (pkgs) lib;
                    }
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
              "*.rs"
              "*.toml"
              "*.yaml"
              "*.yml"
              "justfile"
            ];
            priority = 4;
          };
        };
      };
    };
}
