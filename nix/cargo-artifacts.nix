{
  pkgs,
  rustToolchain,
  crane,
  commonArgs,
  vendored,
  cargo-hawk,
}:
let
  craneLib = (crane.mkLib pkgs).overrideScope (
    _: prev: {
      buildDepsOnly = args: prev.buildDepsOnly (args // { version = "0.0.0"; });
      cargo = pkgs.buildPackages.cargo-auditable-cargo-wrapper.override {
        cargo = rustToolchain;
        inherit (pkgs) cargo-auditable;
      };
      rustc = rustToolchain;
      clippy = rustToolchain;
      rustfmt = rustToolchain;
    }
  );
  cargoVendorDir = pkgs.runCommand "patchbay-cargo-vendor-config" { } ''
    mkdir -p "$out"
    for source in ${vendored}/*/; do
      index="$out/$(basename "$source")"
      mkdir -p "$index"
      for crate in "$source"*; do
        ln -s "$(readlink -f "$crate")" "$index/"
      done
    done
    substitute ${vendored}/config.toml "$out/config.toml" \
      --replace-fail ${vendored} "$out"
    cat >> "$out/config.toml" <<'EOF'

    [build]
    target = "${pkgs.stdenv.hostPlatform.rust.rustcTarget}"

    [target."${pkgs.stdenv.hostPlatform.rust.rustcTarget}"]
    linker = "${pkgs.stdenv.cc}/bin/cc"
    rustflags = [ "-Cforce-frame-pointers=yes" ]

    [profile.dev]
    debug = false

    [profile.dev.package."*"]
    debug = false
    EOF
  '';
  baseArgs = commonArgs // {
    inherit cargoVendorDir;
    prePatch = ''
      export NIX_RUSTFLAGS="''${NIX_RUSTFLAGS-} --remap-path-prefix=${cargoVendorDir}=/vendor"
    '';
    env.CARGO_PROFILE_RELEASE_STRIP = "false";
  };
  releaseArgs = baseArgs // {
    CARGO_PROFILE = "release";
    cargoExtraArgs = "--offline --locked --package patchbay";
    doCheck = false;
  };
  debugArgs = baseArgs // {
    CARGO_PROFILE = "dev";
    cargoExtraArgs = "--offline --locked --workspace";
  };
  fixturesArgs = releaseArgs // {
    pname = "patchbay-fixtures";
    cargoExtraArgs = "--offline --locked --package patchbay --features rune/tooling";
  };
  releaseArtifacts = craneLib.buildDepsOnly releaseArgs;
  debugArtifacts = craneLib.buildDepsOnly debugArgs;
  lintAndTest = craneLib.mkCargoDerivation (
    debugArgs
    // {
      pname = "patchbay-lint-and-test";
      cargoArtifacts = debugArtifacts;
      buildPhaseCargoCommand = ''
        cargo clippy --workspace --all-targets --offline --locked --config 'build.warnings="deny"'
      '';
      checkPhaseCargoCommand = "cargo test --workspace --offline --locked";
      doCheck = true;
      doInstallCargoArtifacts = false;
      installPhaseCommand = "touch $out";
    }
  );
  hawkArgs = baseArgs // {
    pname = "patchbay-hawk";
    nativeBuildInputs = [ cargo-hawk ];
    doCheck = false;
  };
  hawkDepsConfig = pkgs.writeText "hawk.toml" ''
    [[production]]
    package = "patchbay"
    bin = "patchbay"
    reason = "the dependency build"
  '';
  hawkArtifacts = craneLib.buildDepsOnly (
    hawkArgs
    // {
      buildPhaseCargoCommand = "cargo-hawk check --manifest-path Cargo.toml --config ${hawkDepsConfig}";
    }
  );
  hawk = craneLib.mkCargoDerivation (
    hawkArgs
    // {
      nativeBuildInputs = hawkArgs.nativeBuildInputs ++ [ pkgs.nushell ];
      postPatch = ''
        cp ${../hawk.toml} hawk.toml
      '';
      buildPhaseCargoCommand = "nu ${../scripts/hawk.nu}";
      cargoArtifacts = hawkArtifacts;
      doInstallCargoArtifacts = false;
      installPhaseCommand = "touch $out";
    }
  );
  cargoBinary = craneLib.buildPackage (
    releaseArgs
    // {
      cargoArtifacts = releaseArtifacts;
      doRemapPathPrefix = false;
      stripAllList = [ "bin" ];
      stripAllFlags = [ "--strip-all" ];
      env = releaseArgs.env // {
        NIX_LDFLAGS = "-dead_strip_dylibs";
      };
    }
  );
  fixturesBinary = craneLib.buildPackage (
    fixturesArgs
    // {
      cargoArtifacts = craneLib.buildDepsOnly fixturesArgs;
      meta.mainProgram = "patchbay";
    }
  );
in
{
  inherit
    releaseArtifacts
    debugArtifacts
    lintAndTest
    hawkArtifacts
    hawk
    cargoVendorDir
    cargoBinary
    fixturesBinary
    ;
}
