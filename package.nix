{
  craneLib,
  cargo-about,
  cargo-deny,
  lib,
  librsvg,
  linkFarm,
  m1ddc,
  nushell,
  runCommand,
  runeSource,
  rustToolchain,
  stdenvNoCC,
}:
{
  nightlyRev ? null,
  tooling ? false,
}:
let
  version = lib.fileContents ./VERSION;
  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [
      ./Cargo.toml
      ./Cargo.lock
      ./clippy.toml
      ./VERSION
      ./src
      ./crates/audio/Cargo.toml
      ./crates/audio/src
      ./crates/display/Cargo.toml
      ./crates/display/src
    ];
  };
  commonArgs = {
    pname = "device-switcher";
    inherit src version;
    cargoVendorDir = import ./nix/cargo-vendor.nix { inherit craneLib lib runeSource; };
    strictDeps = true;
    doCheck = false;
  };
  noticeTexts = linkFarm "device-switcher-notice-texts" {
    "Inter-LICENSE.txt" = "${runeSource}/crates/rune/assets/Inter-LICENSE.txt";
    "dpi-LIBM-MIT.txt" = ./packaging/licences/dpi-LIBM-MIT.txt;
    "m1ddc-LICENSE" = "${m1ddc.src}/LICENSE";
  };
  artifacts = import ./nix/cargo-artifacts.nix {
    inherit
      craneLib
      commonArgs
      lib
      runCommand
      ;
  };
  metadata = {
    description = "Keyboard-first macOS device switcher";
    license = lib.licenses.mit;
    maintainers = [ lib.maintainers.ryoppippi ];
    platforms = [ "aarch64-darwin" ];
  };
  binary = craneLib.buildPackage (
    commonArgs
    // {
      inherit (artifacts) cargoArtifacts;
      cargoExtraArgs =
        "--locked --package device-switcher" + lib.optionalString tooling " --features rune/tooling";
      env = {
        NIX_LDFLAGS = "-dead_strip_dylibs";
      }
      // lib.optionalAttrs (nightlyRev != null) {
        DEVICE_SWITCHER_NIGHTLY_REV = nightlyRev;
      };
      passthru = artifacts // {
        inherit commonArgs licences;
      };
      meta = metadata // {
        mainProgram = "device-switcher";
      };
    }
  );
  licences =
    runCommand "device-switcher-licences"
      {
        nativeBuildInputs = [
          rustToolchain
          cargo-about
          cargo-deny
          nushell
        ];
      }
      ''
        nu --no-config-file ${./packaging/notices.nu} "$out" ${src} \
          ${commonArgs.cargoVendorDir}/config.toml ${./deny.toml} ${./packaging/third-party.toml} ${noticeTexts}
      '';
  plist = stdenvNoCC.mkDerivation {
    name = "device-switcher-Info.plist";
    dontUnpack = true;
    installPhase = ''
      substitute ${./packaging/Info.plist} "$out" \
        --subst-var-by version "${version}" \
        --subst-var-by nightlyRev "${if nightlyRev == null then "" else nightlyRev}"
    '';
  };
  nightlyIcon =
    runCommand "device-switcher-nightly.icns"
      {
        nativeBuildInputs = [
          librsvg
          nushell
        ];
      }
      ''
        nu --no-config-file ${./scripts/render-icon.nu} ${./packaging/nightly-icon.svg} "$out"
      '';
in
stdenvNoCC.mkDerivation {
  pname = "device-switcher-app";
  name = "Device-Switcher.app";
  inherit version;
  dontUnpack = true;
  dontFixup = true;

  installPhase = ''
    runHook preInstall
    ${lib.getExe nushell} --no-config-file ${./scripts/install-app.nu} \
      ${binary}/bin/device-switcher ${m1ddc}/bin/m1ddc ${m1ddc.src}/LICENSE \
      ${licences} ${plist} "$out" ${lib.optionalString (nightlyRev != null) (toString nightlyIcon)}
    runHook postInstall
  '';

  passthru = { inherit binary; };
  meta = metadata;
}
