# Rust workspace: hermetic build + tests (tier T1). Owned by the orchestrator;
# tracks add crate-specific needs (fixtures, templates) via the fileset below.
{
  pkgs,
  lib,
  toolchain,
  craneLib,
  root,
  ...
}:
let
  src = lib.fileset.toSource {
    inherit root;
    fileset = lib.fileset.unions [
      (craneLib.fileset.commonCargoSources root)
      (lib.fileset.maybeMissing (root + "/fixtures"))
      (lib.fileset.maybeMissing (root + "/crates/dashboard/templates"))
      (lib.fileset.maybeMissing (root + "/crates/dashboard/static"))
      (lib.fileset.fileFilter (f: f.hasExt "sql") (root + "/crates"))
      (lib.fileset.fileFilter (f: f.hasExt "snap") (root + "/crates"))
    ];
  };
  commonArgs = {
    inherit src;
    strictDeps = true;
    pname = "habits-workspace";
    version = "0.1.0";
    nativeBuildInputs = [ pkgs.pkg-config ];
  };
  cargoArtifacts = craneLib.buildDepsOnly commonArgs;
in
{
  checks = {
    rust-clippy = craneLib.cargoClippy (
      commonArgs
      // {
        inherit cargoArtifacts;
        cargoClippyExtraArgs = "--workspace --all-targets -- -D warnings";
      }
    );
    rust-fmt = craneLib.cargoFmt { inherit src; };
    rust-tests = craneLib.cargoNextest (
      commonArgs
      // {
        inherit cargoArtifacts;
        cargoNextestExtraArgs = "--workspace --no-tests=pass";
        INSTA_UPDATE = "no";
      }
    );
  };

  shellPackages = [
    toolchain
    pkgs.cargo-nextest
    pkgs.cargo-insta
    pkgs.cargo-edit
    pkgs.pkg-config
    pkgs.sqlite
    pkgs.just
  ];
}
