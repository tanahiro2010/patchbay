{
  craneLib,
  cargo-about,
  cargo-deny,
  inter,
  lib,
  linkFarm,
  m1ddc,
  nushell,
  oxipng,
  python3Packages,
  resvg,
  runCommand,
  runeSource,
  rustToolchain,
  stdenvNoCC,
}:
{
  build ? 0,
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
      ./crates/ui/Cargo.toml
      ./crates/ui/src
      ./crates/core/Cargo.toml
      ./crates/core/src
      ./crates/types/Cargo.toml
      ./crates/types/src
      ./crates/callback/Cargo.toml
      ./crates/callback/src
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
      tooling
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
      inherit (artifacts) cargoArtifacts cargoExtraArgs;
      env.NIX_LDFLAGS = "-dead_strip_dylibs";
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
    nativeBuildInputs = [ nushell ];
    dontUnpack = true;
    installPhase = ''
      install -m 644 ${./packaging/Info.plist} "$out"
      nu --no-config-file -c '
        use ${./scripts/bundle.nu} stamp-version
        stamp-version $env.out "${version}" ${toString build} "${
          if nightlyRev == null then "" else nightlyRev
        }"
      '
    ''
    + lib.optionalString (nightlyRev != null) ''
      /usr/bin/plutil -insert DeviceSwitcherNightlyRevision -string "${nightlyRev}" "$out"
    '';
  };
  iconSources = lib.fileset.toSource {
    root = ./packaging;
    fileset = lib.fileset.unions [
      ./packaging/icon.svg
      ./packaging/nightly-icon.svg
    ];
  };
  iconSvg = if nightlyRev == null then ./packaging/icon.svg else "${iconSources}/nightly-icon.svg";
  appIcon =
    runCommand "device-switcher.icns"
      {
        nativeBuildInputs = [
          nushell
          oxipng
          python3Packages.icnsutil
          resvg
        ];
      }
      ''
        nu --no-config-file ${./scripts/render-icon.nu} ${iconSvg} ${inter}/share/fonts "$out"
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
      ${licences} ${plist} "$out" ${appIcon}
    runHook postInstall
  '';

  passthru = { inherit binary; };
  meta = metadata;
}
