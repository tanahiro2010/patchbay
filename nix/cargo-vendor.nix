{
  craneLib,
  lib,
  runeSource,
}:
craneLib.vendorCargoDeps {
  cargoLock = ../Cargo.lock;
  overrideVendorGitCheckout =
    packages: drv:
    let
      runeText = lib.findFirst (package: package.name == "rune-text") null packages;
    in
    if runeText == null then
      drv
    else
      assert lib.hasSuffix "#${runeSource.rev}" runeText.source;
      drv.overrideAttrs {
        src = runeSource;
        preInstall = ''
          find . -name Cargo.toml.orig -delete
        '';
        postInstall = ''
          # Vendoring flattens the workspace, so rune-text needs its embedded fonts beside its own source.
          crate="$out/rune-text-${runeText.version}"
          cp -R crates/rune/assets "$crate/embedded-fonts"
          substituteInPlace "$crate/src/fonts/default_fonts.rs" \
            --replace-fail '../../../rune/assets/' '../../embedded-fonts/'
        '';
      };
}
