{ lib, ... }:
{
  perSystem =
    { config, pkgs, ... }:
    let
      treefmt = lib.getExe config.treefmt.build.wrapper;
      gitleaks = lib.getExe pkgs.gitleaks;
      shellQuoted = var: "'{{${var} | replace(from=\"'\", to=`'\"'\"'`)}}'";
    in
    {
      repo-hooks = {
        check.enable = false;
        settings.hooks = {
          pre-commit = {
            fix = true;
            stash = "git";
            steps = {
              treefmt = {
                glob = "**/*";
                check = "${treefmt} --fail-on-change --no-cache {{files}}";
                fix = "${treefmt} {{files}}";
              };
              gitleaks = {
                depends = [ "treefmt" ];
                check = "${gitleaks} protect --staged --config .gitleaks.toml";
              };
            };
          };

          commit-msg.steps.commit-title.check = "${lib.getExe pkgs.nushell} --no-config-file ${../scripts/commit-title.nu} message ${shellQuoted "commit_msg_file"}";

          pre-push.steps = {
            treefmt = {
              glob = "**/*";
              check = "${treefmt} --fail-on-change";
            };
            gitleaks.check = "${gitleaks} detect --config .gitleaks.toml";
          };
        };
      };
    };
}
