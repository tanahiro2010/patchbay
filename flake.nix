{
  description = "Patchbay keyboard-first audio and display controls for macOS";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    flake-parts.url = "github:hercules-ci/flake-parts/ea2630b7470978622c7689a1ff75d2b389175399";
    crane.url = "github:ipetkov/crane/79fd63528501446749c09f08cad486a58c7d173e";
    repo-hooks.url = "github:x-ryoppippi/repo-hooks.nix/86415951316949aa0ae1c604314d41791b14a733";
    treefmt-nix = {
      url = "github:numtide/treefmt-nix/a0a97e31a897a3537eea5c49df4f8adaa83b3b37";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    llm-agents.url = "github:numtide/llm-agents.nix/a59764a6424689d67c1bd9070fd48afa44a47ee0";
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
    inputs@{ flake-parts, ... }:
    flake-parts.lib.mkFlake { inherit inputs; } {
      systems = [ "aarch64-darwin" ];
      imports = [
        inputs.repo-hooks.flakeModules.default
        inputs.treefmt-nix.flakeModule
        ./nix/packages.nix
        ./nix/pnpm.nix
        ./nix/checks.nix
        ./nix/dev-shell.nix
        ./nix/hawk.nix
        ./nix/repo-hooks.nix
        ./nix/treefmt.nix
      ];
    };
}
