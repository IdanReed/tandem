# Verification entry points (PLAN.md §6). Tracks plug in by returning
# `verify = { t2 = <script drv>; t3 = <script drv>; }` from their nix/<track>.nix.
{
  pkgs,
  lib,
  modules,
  ...
}:
let
  steps =
    tier: lib.concatMap (m: lib.optional ((m.verify or { }) ? ${tier}) m.verify.${tier}) modules;
  runner =
    name: tier: preamble:
    pkgs.writeShellApplication {
      inherit name;
      runtimeInputs = [ pkgs.nix ];
      text = ''
        set -euo pipefail
        ${preamble}
        ${lib.concatMapStringsSep "\n" (s: ''
          echo "::: ${s.name}"
          ${lib.getExe s}
        '') (steps tier)}
        echo "::: ${name}: all steps passed"
      '';
    };
  app = drv: {
    type = "app";
    program = lib.getExe drv;
  };
in
{
  apps = {
    # T2: T1 plus non-hermetic suites (Gradle, xtool, Playwright).
    verify = app (
      runner "verify" "t2" ''
        echo "::: nix flake check"
        nix flake check -L
      ''
    );
    # T3: emulator + multi-device e2e. Run after T2.
    verify-e2e = app (runner "verify-e2e" "t3" "");
  };
}
