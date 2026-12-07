{
  pkgs,
  crane,
  cargo-about,
  cargo-hawk,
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
  rustToolchain,
  stdenvNoCC,
}:
let
  version = lib.fileContents ./VERSION;
  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [
      ./Cargo.toml
      ./Cargo.lock
      ./rustfmt.toml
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
    pname = "patchbay";
    inherit src version;
  };
  vendored = import ./nix/cargo-vendor.nix {
    craneLib = (crane.mkLib pkgs).overrideToolchain rustToolchain;
    inherit lib;
  };
  interLicence = runCommand "Inter-LICENSE.txt" { } ''
    cp ${vendored}/*/rune-text-*/embedded-fonts/Inter-LICENSE.txt "$out"
  '';
  noticeTexts = linkFarm "patchbay-notice-texts" {
    "Inter-LICENSE.txt" = interLicence;
    "dpi-LIBM-MIT.txt" = ./packaging/licences/dpi-LIBM-MIT.txt;
    "m1ddc-LICENSE" = "${m1ddc.src}/LICENSE";
  };
  artifacts = import ./nix/cargo-artifacts.nix {
    inherit
      pkgs
      rustToolchain
      crane
      commonArgs
      vendored
      cargo-hawk
      ;
  };
  metadata = {
    description = "Patchbay keyboard-first audio and display controls for macOS";
    license = lib.licenses.mit;
    maintainers = [ lib.maintainers.ryoppippi ];
    platforms = [ "aarch64-darwin" ];
  };
  binary = artifacts.cargoBinary.overrideAttrs {
    passthru = artifacts // {
      inherit commonArgs licences;
      inherit vendored;
    };
    meta = metadata // {
      mainProgram = "patchbay";
    };
  };
  licences =
    runCommand "patchbay-licences"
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
          ${vendored}/config.toml ${./deny.toml} ${./packaging/third-party.toml} ${noticeTexts}
      '';
  plist = runCommand "patchbay-Info.plist" { } ''
    substitute ${./packaging/Info.plist} "$out" --subst-var-by version ${version}
  '';
  icns =
    name: svg:
    runCommand name
      {
        nativeBuildInputs = [
          nushell
          oxipng
          python3Packages.icnsutil
          resvg
        ];
      }
      ''
        nu --no-config-file ${./scripts/render-icon.nu} ${svg} ${inter}/share/fonts "$out"
      '';
  appIcon = icns "patchbay.icns" ./packaging/icon.svg;
  nightlyIcon = icns "patchbay-nightly.icns" ./packaging/nightly-icon.svg;
in
stdenvNoCC.mkDerivation {
  pname = "patchbay-app";
  name = "Patchbay.app";
  inherit version;
  dontUnpack = true;
  dontFixup = true;

  installPhase = ''
    runHook preInstall
    ${lib.getExe nushell} --no-config-file ${./scripts/install-app.nu} \
      ${binary}/bin/patchbay ${m1ddc}/bin/m1ddc ${m1ddc.src}/LICENSE \
      ${licences} ${plist} "$out" ${appIcon} ${nightlyIcon}
    runHook postInstall
  '';

  passthru = { inherit binary; };
  meta = metadata;
}
