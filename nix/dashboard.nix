# Track: dashboard (M2-B3). The demo server over fixture data
# (`apps.dashboard-demo`) and the T2 step `verify.t2`: Playwright screenshots
# of the demo, with page-error, console-error and phone-overflow checks.
# Routes, assets and how to run: docs/dashboard.md.
{
  pkgs,
  lib,
  craneLib,
  root,
  ...
}:
let
  # The same source set and arguments as nix/rust.nix, so the dependency
  # build (`cargoArtifacts`) is the same derivation and is shared.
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

  demo = craneLib.buildPackage (
    commonArgs
    // {
      inherit cargoArtifacts;
      pname = "habits-dashboard-demo";
      cargoExtraArgs = "--locked -p habits-dashboard --example demo";
      doCheck = false;
      postInstall = ''
        mv $out/bin/demo $out/bin/habits-dashboard-demo
      '';
      meta.mainProgram = "habits-dashboard-demo";
    }
  );

  python = pkgs.python3.withPackages (ps: [ ps.playwright ]);

  # Starts the demo with a pinned "today", screenshots it, stops it.
  shots = pkgs.writeShellApplication {
    name = "dashboard-shots";
    runtimeInputs = [
      demo
      python
      pkgs.coreutils
      pkgs.curl
      pkgs.git
    ];
    text = ''
      export PLAYWRIGHT_BROWSERS_PATH=${pkgs.playwright-driver.browsers}
      export PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS=true
      # Per checkout (sha256 of its path, 12 hex digits): worktrees' runs
      # would otherwise overwrite each other's shots.
      checkout=$(git rev-parse --show-toplevel 2>/dev/null || pwd)
      key=$(printf '%s' "$checkout" | sha256sum | cut -c1-12)
      out="''${1:-''${XDG_CACHE_HOME:-$HOME/.cache}/habits-clone/dashboard-shots/$key}"
      mkdir -p "$out"
      port=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
      log=$(mktemp)
      habits-dashboard-demo --port "$port" --today 2026-11-30 --viewer idan >"$log" 2>&1 &
      pid=$!
      trap 'kill "$pid" 2>/dev/null || true; rm -f "$log"' EXIT
      for _ in $(seq 100); do
        if curl -fsS -o /dev/null "http://127.0.0.1:$port/"; then break; fi
        if ! kill -0 "$pid" 2>/dev/null; then
          cat "$log" >&2
          echo "dashboard-shots: demo exited" >&2
          exit 1
        fi
        sleep 0.1
      done
      python3 ${root + "/crates/dashboard/tools/shots.py"} "http://127.0.0.1:$port" "$out"
    '';
  };
in
{
  packages.dashboard-demo = demo;

  apps = {
    dashboard-demo = {
      type = "app";
      program = lib.getExe demo;
      meta.description = "Serve the dashboard over two users' fixture data (default http://127.0.0.1:8080)";
    };
    dashboard-shots = {
      type = "app";
      program = lib.getExe shots;
      meta.description = "Playwright screenshots of the dashboard demo into ~/.cache/habits-clone/dashboard-shots/<checkout>";
    };
  };

  verify.t2 = shots;
}
