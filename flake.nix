{
  description = "uhabits-clone: Loop Habit Tracker clone (Rust/Crux core, Compose + SwiftUI shells, axum sync server)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    crane.url = "github:ipetkov/crane";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    # Behavioural reference (PLAN.md). Pinned; bump only as a dedicated task.
    uhabits-upstream = {
      url = "github:iSoron/uhabits/82c1ff287a8ac05321bfa95b61399fa8a2d1da5b";
      flake = false;
    };
  };

  # Each track owns one file under nix/ and returns
  #   { packages, checks, apps, devShells, shellPackages, verify }
  # (all optional). flake.nix and nix/verify.nix are orchestrator-owned.
  outputs =
    inputs@{
      nixpkgs,
      crane,
      rust-overlay,
      ...
    }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs {
        inherit system;
        overlays = [ rust-overlay.overlays.default ];
        config = {
          allowUnfree = true;
          android_sdk.accept_license = true;
        };
      };
      inherit (pkgs) lib;
      toolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
      craneLib = (crane.mkLib pkgs).overrideToolchain (_: toolchain);
      ctx = {
        inherit
          pkgs
          lib
          toolchain
          craneLib
          inputs
          ;
        root = ./.;
      };

      modules = map (f: import f ctx) [
        ./nix/rust.nix
        ./nix/lint.nix
        ./nix/android.nix
        ./nix/ios.nix
        ./nix/oracle.nix
        ./nix/server.nix
        ./nix/dashboard.nix
        ./nix/parity.nix
      ];
      merge = attr: lib.foldl' (acc: m: acc // (m.${attr} or { })) { } modules;
      verify = import ./nix/verify.nix (ctx // { inherit modules; });
    in
    {
      packages.${system} = merge "packages";
      checks.${system} = merge "checks";
      apps.${system} = merge "apps" // verify.apps;
      devShells.${system} = {
        default = pkgs.mkShell {
          packages = lib.concatMap (m: m.shellPackages or [ ]) modules;
        };
      }
      // merge "devShells";
      formatter.${system} = pkgs.nixfmt;
    };
}
