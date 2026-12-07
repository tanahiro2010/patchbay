{ craneLib, lib }:
let
  outputHashes = {
    "git+https://github.com/anomalyco/rune?rev=9d01cca8194c3d052bb04d4c7ef629382870223d#9d01cca8194c3d052bb04d4c7ef629382870223d" =
      "sha256-293I40fUTkSUe/ct+ntw3JyuDWuY17OOF3OSv7mYzR0=";
  };
  lockedGitSources = builtins.filter (source: builtins.substring 0 4 source == "git+") (
    map (package: package.source or "") (builtins.fromTOML (builtins.readFile ../Cargo.lock)).package
  );
  unhashed = builtins.filter (source: !(outputHashes ? ${source})) lockedGitSources;
in
assert
  unhashed == [ ]
  || throw ''
    nix/cargo-vendor.nix has no hash for ${builtins.head unhashed}.
    For Rune, run `./scripts/update-rune.nu`; for another Git source, add it to outputHashes
    with the hash "" and build .#patchbay, and Nix prints the hash to use.
  '';
craneLib.vendorCargoDeps {
  cargoLock = ../Cargo.lock;
  inherit outputHashes;
  overrideVendorGitCheckout =
    packages: drv:
    let
      runeText = lib.findFirst (package: package.name == "rune-text") null packages;
    in
    drv.overrideAttrs (old: {
      preInstall = (old.preInstall or "") + ''
        find . -name Cargo.toml.orig -delete
      '';
      postInstall =
        (old.postInstall or "")
        + lib.optionalString (runeText != null) ''
          crate="$out/rune-text-${runeText.version}"
          cp -R crates/rune/assets "$crate/embedded-fonts"
          substituteInPlace "$crate/src/fonts/default_fonts.rs" \
            --replace-fail '../../../rune/assets/' '../../embedded-fonts/'
        '';
    });
}
