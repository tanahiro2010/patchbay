{
  perSystem =
    { pkgs, ... }:
    let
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
      packages = {
        bundle-inputs =
          pkgs.runCommand "patchbay-bundle-inputs"
            {
              nativeBuildInputs = with pkgs; [
                nushell
                oxipng
                python3Packages.icnsutil
                resvg
              ];
            }
            ''
              mkdir -p "$out"
              ln -s ${pkgs.lib.getExe pkgs.m1ddc} "$out/m1ddc"
              cp ${pkgs.m1ddc.src}/LICENSE "$out/m1ddc-LICENSE"
              nu --no-config-file ${../scripts/render-icon.nu} ${../packaging/icon.svg} ${pkgs.inter}/share/fonts "$out/patchbay.icns"
              nu --no-config-file ${../scripts/render-icon.nu} ${../packaging/nightly-icon.svg} ${pkgs.inter}/share/fonts "$out/patchbay-nightly.icns"
            '';
        inherit dmg-background;
        inherit (pkgs) m1ddc;
        changelogithub = pkgs.callPackage ./changelogithub { };
        blacksmith = pkgs.callPackage ./blacksmith.nix { };
      };
    };
}
