{
  description = "Keyboard-first macOS device switcher";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    rune-source = {
      url = "github:anomalyco/rune/9d01cca8194c3d052bb04d4c7ef629382870223d";
      flake = false;
    };
  };

  outputs =
    {
      nixpkgs,
      rust-overlay,
      rune-source,
      ...
    }:
    let
      system = "aarch64-darwin";
      pkgs = import nixpkgs {
        inherit system;
        overlays = [ rust-overlay.overlays.default ];
      };
      rustToolchain = pkgs.rust-bin.stable."1.99.1".default;
      rustPlatform = pkgs.makeRustPlatform {
        cargo = rustToolchain;
        rustc = rustToolchain;
      };
      version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).package.version;
      source = pkgs.lib.fileset.toSource {
        root = ./.;
        fileset = pkgs.lib.fileset.unions [
          ./Cargo.toml
          ./Cargo.lock
          ./crates
          ./src
        ];
      };
      binary = rustPlatform.buildRustPackage {
        pname = "device-switcher";
        inherit version;
        src = source;
        cargoLock = {
          lockFile = ./Cargo.lock;
          allowBuiltinFetchGit = true;
        };
        postPatch = ''
          # cargo vendor flattens Rune's monorepo, but rune-text embeds its sibling fonts.
          mkdir -p "$cargoDepsCopy/rune"
          cp -R ${rune-source}/crates/rune/assets "$cargoDepsCopy/rune/"
        '';
        doCheck = false;
        meta = {
          description = "Keyboard-first macOS device switcher";
          mainProgram = "device-switcher";
          platforms = [ system ];
        };
      };
      app = pkgs.stdenvNoCC.mkDerivation {
        pname = "device-switcher-app";
        name = "Device-Switcher.app";
        inherit version;
        dontUnpack = true;

        installPhase = ''
          runHook preInstall
          mkdir -p "$out/Contents/MacOS"
          install -m 755 ${binary}/bin/device-switcher "$out/Contents/MacOS/device-switcher"
          substitute ${./packaging/Info.plist} "$out/Contents/Info.plist" \
            --subst-var-by version "${version}"
          runHook postInstall
        '';

        meta = {
          description = "Keyboard-first macOS device switcher";
          platforms = [ system ];
        };
      };
    in
    {
      packages.${system} = {
        device-switcher = binary;
        inherit app;
        default = app;
      };

      checks.${system}.app = app;

      devShells.${system}.default = pkgs.mkShell {
        packages = [
          rustToolchain
          pkgs.actionlint
          pkgs.jq
          pkgs.nixfmt
        ];
      };

      formatter.${system} = pkgs.nixfmt;
    };
}
