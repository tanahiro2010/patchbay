{
  perSystem =
    {
      config,
      pkgs,
      ...
    }:
    let
      repoCheck =
        name: inputs: script:
        pkgs.runCommand name { nativeBuildInputs = [ pkgs.nushell ] ++ inputs; } ''
          cd ${./..}
          nu --no-config-file --commands ${pkgs.lib.escapeShellArg script}
          touch $out
        '';
    in
    {
      checks = {
        inherit (config.packages) changelogithub;
        e2e-assets =
          repoCheck "patchbay-e2e-assets" [ pkgs.coreutils pkgs.jq pkgs.bash pkgs.zip pkgs.unzip ]
            ''
              nu scripts/tests/e2e-state.nu
              nu scripts/tests/nightly.nu
              nu scripts/tests/package-app.nu
              nu scripts/tests/e2e-assets.nu
              nu scripts/tests/e2e-comment.nu
              nu scripts/tests/e2e-recording.nu
              nu scripts/tests/size.nu
            '';
        docs-images = repoCheck "patchbay-docs-images" [ ] ''
          nu scripts/tests/docs-images.nu
          nu scripts/docs-images.nu check
        '';
        homebrew-tap = repoCheck "patchbay-homebrew-tap" [ ] "nu scripts/tests/homebrew-tap.nu";
        renovate = repoCheck "patchbay-renovate" [ ] "nu scripts/tests/renovate.nu";
        commit-title = repoCheck "patchbay-commit-title" [ ] "nu scripts/tests/commit-title.nu";
        gitleaks = repoCheck "patchbay-gitleaks" [ pkgs.gitleaks ] ''
          ^gitleaks detect --source . --config .gitleaks.toml --no-git --redact
        '';
        nushell-ide-check = repoCheck "patchbay-nushell-ide-check" [ ] ''
          let errors = glob scripts/**/*.nu | each {|script|
            nu --no-config-file --ide-check 10 $script | complete | get stdout | lines | each { from json }
            | where severity? == "Error" | insert file $script
          } | flatten
          if ($errors | is-not-empty) {
            error make {msg: ($errors | select file message | to text)}
          }
        '';
      };
    };
}
