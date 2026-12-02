# Track: server (M2-B2). The habits-server binary, its OCI image, dev-oidc,
# and a local dev stack (`nix run .#server-dev`). See docs/server.md.
{
  pkgs,
  lib,
  craneLib,
  root,
  ...
}:
let
  version = "0.1.0";

  # The workspace sources the server links (the dashboard's compile-time
  # assets included), mirroring nix/rust.nix.
  src = lib.fileset.toSource {
    inherit root;
    fileset = lib.fileset.unions [
      (craneLib.fileset.commonCargoSources root)
      (lib.fileset.maybeMissing (root + "/fixtures"))
      (lib.fileset.maybeMissing (root + "/crates/dashboard/templates"))
      (lib.fileset.maybeMissing (root + "/crates/dashboard/static"))
      (lib.fileset.fileFilter (f: f.hasExt "sql") (root + "/crates"))
    ];
  };

  commonArgs = {
    inherit src version;
    pname = "habits-server";
    strictDeps = true;
    nativeBuildInputs = [ pkgs.pkg-config ];
    cargoExtraArgs = "--locked -p habits-server -p habits-dev-oidc";
    # The tests run in nix/rust.nix (checks.rust-tests).
    doCheck = false;
  };
  cargoArtifacts = craneLib.buildDepsOnly commonArgs;

  habits-server = craneLib.buildPackage (
    commonArgs
    // {
      inherit cargoArtifacts;
      cargoExtraArgs = "--locked -p habits-server";
      meta.mainProgram = "habits-server";
    }
  );

  dev-oidc = craneLib.buildPackage (
    commonArgs
    // {
      inherit cargoArtifacts;
      pname = "habits-dev-oidc";
      cargoExtraArgs = "--locked -p habits-dev-oidc";
      meta.mainProgram = "dev-oidc";
    }
  );

  server = lib.getExe habits-server;

  # No shell, no curl: the healthcheck is the binary's own subcommand. TLS
  # roots (webpki) and the tz database are compiled in.
  server-image = pkgs.dockerTools.buildLayeredImage {
    name = "ghcr.io/idanreed/tandem-server";
    tag = version;
    # On PATH as /bin/habits-server, so compose healthchecks can name it
    # (`["CMD", "habits-server", "healthcheck"]`).
    contents = [ habits-server ];
    fakeRootCommands = ''
      mkdir -p data tmp
      chmod 1777 tmp
      chown 1000:1000 data
    '';
    config = {
      Entrypoint = [ server ];
      User = "1000:1000";
      WorkingDir = "/data";
      Env = [
        "PATH=/bin"
        "HABITS_DB=/data/habits.db"
        "HABITS_LISTEN=0.0.0.0:8080"
      ];
      ExposedPorts."8080/tcp" = { };
      Volumes."/data" = { };
      Healthcheck = {
        Test = [
          "CMD"
          server
          "healthcheck"
        ];
        Interval = 30 * 1000000000;
        Timeout = 5 * 1000000000;
        StartPeriod = 10 * 1000000000;
        Retries = 3;
      };
      Labels = {
        "org.opencontainers.image.title" = "tandem-server";
        "org.opencontainers.image.description" =
          "Tandem, a Loop Habit Tracker clone: sync server and read-only dashboard";
        # Links the GHCR package to its repository.
        "org.opencontainers.image.source" = "https://github.com/IdanReed/tandem";
        "org.opencontainers.image.version" = version;
        "org.opencontainers.image.licenses" = "GPL-3.0-or-later";
      };
    };
  };

  # The release binaries end to end: dev-oidc issues, the server verifies,
  # the healthcheck subcommand answers (loopback works in the sandbox).
  server-smoke =
    pkgs.runCommand "server-smoke"
      {
        nativeBuildInputs = [
          habits-server
          dev-oidc
          pkgs.curl
        ];
      }
      ''
        export HOME=$TMPDIR
        issuer=http://127.0.0.1:18411/application/o/tandem/
        dev-oidc serve --listen 127.0.0.1:18411 --key $TMPDIR/key.json &
        oidc=$!
        HABITS_DB=$TMPDIR/habits.db HABITS_LISTEN=127.0.0.1:18410 \
          HABITS_OIDC_ISSUER=$issuer HABITS_OIDC_AUDIENCE=tandem habits-server &
        srv=$!
        for _ in $(seq 100); do
          habits-server healthcheck 127.0.0.1:18410 2>/dev/null && break
          sleep 0.1
        done
        habits-server healthcheck 127.0.0.1:18410
        for _ in $(seq 100); do
          test -f $TMPDIR/key.json && break
          sleep 0.1
        done
        token=$(dev-oidc mint --key $TMPDIR/key.json --issuer $issuer --sub alice)
        now=$(date +%s%3N)
        body='{"api_version":1,"node":1,"cursor":0,"changes":[{"kind":"habit","habit":"0123abcd","field":{"field":"name","value":"Smoke"},"hlc":{"wall_ms":'$now',"counter":0,"node":1}}]}'
        curl -fsS -H "Authorization: Bearer $token" -H 'Content-Type: application/json' \
          -d "$body" http://127.0.0.1:18410/api/v1/sync | tee $TMPDIR/resp.json
        grep -q '"cursor":1' $TMPDIR/resp.json
        test "$(curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:18410/)" = 401
        test "$(curl -s -o /dev/null -w '%{http_code}' -X POST http://127.0.0.1:18410/api/v1/sync)" = 401
        habits-server --version
        kill $srv $oidc
        touch $out
      '';

  server-dev = pkgs.writeShellApplication {
    name = "server-dev";
    runtimeInputs = [
      habits-server
      dev-oidc
      pkgs.coreutils
      pkgs.curl
    ];
    text = ''
      port="''${HABITS_DEV_PORT:-10310}"
      oidc_port="''${HABITS_DEV_OIDC_PORT:-10311}"
      dir="$(mktemp -d -t habits-server-dev.XXXXXX)"
      cleanup() {
        for pid in $(jobs -p); do kill "$pid" 2>/dev/null || true; done
        wait 2>/dev/null || true
        rm -rf "$dir"
      }
      trap cleanup EXIT INT TERM

      issuer="http://127.0.0.1:$oidc_port/application/o/tandem/"
      dev-oidc serve --listen "127.0.0.1:$oidc_port" --key "$dir/oidc-key.json" &
      for _ in $(seq 100); do
        curl -fsS "''${issuer}.well-known/openid-configuration" >/dev/null 2>&1 && break
        sleep 0.1
      done

      HABITS_DB="$dir/habits.db" HABITS_LISTEN="127.0.0.1:$port" \
        HABITS_OIDC_ISSUER="$issuer" HABITS_OIDC_AUDIENCE=tandem \
        HABITS_TZ="''${HABITS_TZ:-UTC}" RUST_LOG="''${RUST_LOG:-info}" habits-server &
      for _ in $(seq 100); do
        habits-server healthcheck "127.0.0.1:$port" 2>/dev/null && break
        sleep 0.1
      done
      habits-server healthcheck "127.0.0.1:$port"

      token="$(dev-oidc mint --key "$dir/oidc-key.json" --issuer "$issuer" \
        --sub alice --email alice@example.com)"
      now="$(date +%s%3N)"
      cat <<EOF

      habits-server dev stack (Ctrl-C stops it and deletes $dir)
        server   http://127.0.0.1:$port   (database $dir/habits.db)
        issuer   $issuer
        token    for alice, valid 1 hour (mint more: dev-oidc mint --key $dir/oidc-key.json --issuer $issuer --sub bob)

      Sync (push one habit name, pull everything):
        curl -sS http://127.0.0.1:$port/api/v1/sync \\
          -H 'Authorization: Bearer $token' \\
          -H 'Content-Type: application/json' \\
          -d '{"api_version":1,"node":1,"cursor":0,"changes":[{"kind":"habit","habit":"0123abcd","field":{"field":"name","value":"Meditate"},"hlc":{"wall_ms":$now,"counter":0,"node":1}}]}'

      Dashboard (as if Caddy forward-auth signed alice in):
        curl -sS -H 'X-Authentik-Username: alice' http://127.0.0.1:$port/

      EOF
      wait
    '';
  };
in
{
  packages = {
    inherit habits-server dev-oidc server-image;
  };
  checks = {
    inherit server-image server-smoke;
  };
  apps.server-dev = {
    type = "app";
    program = lib.getExe server-dev;
  };
}
