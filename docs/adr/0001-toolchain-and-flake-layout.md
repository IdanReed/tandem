# ADR 0001: Toolchain and flake layout

Status: accepted (2026-11-30)

- Rust **1.100.1**, pinned in `rust-toolchain.toml`. rust-overlay supplies it, with targets for android (aarch64, x86_64) and ios (device and sim).
- nixpkgs `nixos-unstable` (27.05 pre-release at lock time); crane builds the hermetic Rust checks.
- Each track owns one `nix/<track>.nix`, which returns `{ packages, checks, apps, devShells, shellPackages, verify }`. `flake.nix`, `nix/rust.nix`, `nix/lint.nix` and `nix/verify.nix` belong to the orchestrator.
- `verify.t2` and `verify.t3` scripts from track modules are chained by `nix run .#verify` and `nix run .#verify-e2e`.
- Upstream uhabits is pinned as the non-flake input `uhabits-upstream` @ `82c1ff28`.
- ADRs are one file each under `docs/adr/`, so parallel tracks never conflict on a shared decisions file.
