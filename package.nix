{
  craneLib,
  lib,
  m1ddc,
  runCommand,
  runeSource,
  stdenvNoCC,
}:
let
  version = lib.fileContents ./VERSION;
  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [
      ./Cargo.toml
      ./Cargo.lock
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
      cargoExtraArgs = "--locked --package device-switcher";
      env.NIX_LDFLAGS = "-dead_strip_dylibs";
      passthru = artifacts // {
        inherit commonArgs;
      };
      meta = metadata // {
        mainProgram = "device-switcher";
      };
    }
  );
in
stdenvNoCC.mkDerivation {
  pname = "device-switcher-app";
  name = "Device-Switcher.app";
  inherit version;
  dontUnpack = true;

  installPhase = ''
    runHook preInstall
    mkdir -p "$out/Contents/MacOS"
    install -m 755 ${binary}/bin/device-switcher "$out/Contents/MacOS/device-switcher"
    install -Dm755 ${m1ddc}/bin/m1ddc "$out/Contents/Helpers/m1ddc"
    install -Dm644 ${m1ddc.src}/LICENSE "$out/Contents/Resources/m1ddc-LICENSE"
    substitute ${./packaging/Info.plist} "$out/Contents/Info.plist" \
      --subst-var-by version "${version}"
    runHook postInstall
  '';

  postFixup = ''
    executable="$out/Contents/MacOS/device-switcher"
    if /usr/bin/otool -L "$executable" | tail -n +2 | grep -F /nix/store/; then
      exit 1
    fi
    /usr/bin/codesign --force --sign - "$out/Contents/Helpers/m1ddc"
    /usr/bin/codesign --force --sign - "$out"
    /usr/bin/codesign --verify --deep --strict "$out"
  '';

  passthru = { inherit binary; };
  meta = metadata;
}
