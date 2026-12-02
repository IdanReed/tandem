# Track: android (spike S2, M3 C1). The Android SDK (nixpkgs androidenv), the
# `android` devshell, and the scripts behind
#   nix run .#android-build        Rust .so + Kotlin bindings/types + assembleDebug
#   nix run .#android-release      release .so + signed assembleRelease → shells/android/out/
#   nix run .#android-emulator     headless AVD boot (`-- stop` to stop it)
#   nix run .#android-test-e2e     build, boot if needed, start dev-oidc + server,
#                                  connectedDebugAndroidTest, check the server
#   nix run .#android-screenshots  Roborazzi goldens: verify | record | compare
#   nix run .#parity-shots-ours    T5: our app on the parity emulator (docs/parity.md)
# plus verify.t2 (JVM unit + screenshot tests + assembleDebug) and verify.t3
# (e2e). Pins: docs/adr/0002-crux-boltffi-pins.md; the shell: docs/android.md.
{
  pkgs,
  lib,
  toolchain,
  root,
  ...
}@ctx:
let
  boltffi = import ./boltffi.nix ctx;
  # dev-oidc and habits-server for the sign-in + sync e2e (docs/dev-oidc.md).
  server = (import ./server.nix ctx).packages;
  # The T5 harness (P1): its emulator app; tools and fixtures come from the repo.
  parityEmulator = (import ./parity.nix ctx).apps.parity-emulator.program;
  parityPython = pkgs.python3.withPackages (ps: [ ps.pillow ]);

  pins = {
    # compileSdk. AGP 9.5.3 supports API 37; Compose 1.13 (BOM 2026.11.01)
    # requires >= 37.1, androidx.core 1.19 >= 37.
    platform = "37.2";
    # AGP 9.5 needs >= 36.0.0. Also the aapt2 we hand to AGP (see `gradle`).
    buildTools = "37.0.0";
    # AGP 9.5's default NDK; also pinned in crates/ffi/boltffi.toml.
    ndk = "28.2.13676358";
    # Emulator image. 37.1/37.2 ship only 16 KB-page (ps16k) images; 37.0 has
    # the plain x86_64 google_apis one.
    imageApi = "37.0";
    imageTag = "google_apis";
    imageAbi = "x86_64";
  };

  androidPkgs = pkgs.androidenv.composeAndroidPackages {
    # androidenv fetches system images per listed platform (where one exists
    # for the requested tag/ABI), so the image's platform is listed too.
    platformVersions = [
      pins.platform
      pins.imageApi
    ];
    buildToolsVersions = [ pins.buildTools ];
    includeNDK = true;
    ndkVersions = [ pins.ndk ];
    includeEmulator = true;
    includeSystemImages = true;
    systemImageTypes = [ pins.imageTag ];
    abiVersions = [ pins.imageAbi ];
    includeCmake = false;
  };
  sdk = androidPkgs.androidsdk;
  sdkRoot = "${sdk}/libexec/android-sdk";
  ndkRoot = "${sdkRoot}/ndk/${pins.ndk}";

  # AGP 9.x needs JDK >= 17; 21 is the LTS it is tested against most.
  jdk = pkgs.jdk21;

  # Gradle from nixpkgs (no wrapper jar in the repo). The NixOS aapt2 fix:
  # AGP otherwise downloads aapt2 from Maven, a generic-Linux binary that
  # can't run on NixOS; point it at the SDK's (patched) one instead.
  gradle = pkgs.writeShellScriptBin "gradle" ''
    exec ${lib.getExe pkgs.gradle_9} \
      -Pandroid.aapt2FromMavenOverride=${sdkRoot}/build-tools/${pins.buildTools}/aapt2 \
      "$@"
  '';

  sdkEnv = {
    ANDROID_HOME = sdkRoot;
    ANDROID_SDK_ROOT = sdkRoot;
    ANDROID_NDK_ROOT = ndkRoot;
    # boltffi and cargo-ndk look here.
    ANDROID_NDK_HOME = ndkRoot;
    JAVA_HOME = jdk.home;
  };

  # Mutable state lives outside the repo and the store. Gradle's home (a
  # cache Gradle locks itself), ANDROID_USER_HOME and the AVD (instances run
  # -read-only) are shared by every checkout; build outputs stay in each
  # checkout (cargo's target/, shells/android/**/build); android-test-e2e
  # keys its logs by checkout and takes the emulator's lock.
  cacheEnv = ''
    cache="''${XDG_CACHE_HOME:-$HOME/.cache}/habits-clone"
    export GRADLE_USER_HOME="$cache/gradle"
    export ANDROID_USER_HOME="$cache/android"
    export ANDROID_EMULATOR_HOME="$ANDROID_USER_HOME"
    export ANDROID_AVD_HOME="$cache/avd"
    mkdir -p "$GRADLE_USER_HOME" "$ANDROID_USER_HOME" "$ANDROID_AVD_HOME"
  '';

  # One emulator, on a fixed console port so it never collides with a
  # developer's own emulator (5554) and ANDROID_SERIAL pins tests to it.
  emulatorPrelude = ''
    port="''${HABITS_EMULATOR_PORT:-5580}"
    serial="emulator-$port"

    emulator_up() {
      [ "$(adb -s "$serial" get-state 2>/dev/null || true)" = device ]
    }
  '';

  mkScript =
    name: runtimeInputs: text:
    pkgs.writeShellApplication {
      inherit name;
      runtimeInputs = runtimeInputs ++ [
        pkgs.coreutils
        pkgs.git
      ];
      text = ''
        ${lib.concatStrings (lib.mapAttrsToList (k: v: "export ${k}=${lib.escapeShellArg v}\n") sdkEnv)}
        ${cacheEnv}
        repo="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"
        if [ ! -f "$repo/crates/ffi/boltffi.toml" ]; then
          echo "${name}: run me from inside the uhabits-clone checkout" >&2
          exit 1
        fi
        ${text}
      '';
    };

  buildInputs = [
    toolchain
    boltffi
    gradle
    jdk
    pkgs.stdenv.cc # host linker for build scripts and proc-macros
  ];

  # Rust → arm64-v8a + x86_64 .so (boltffi drives cargo with the NDK clang,
  # then links its generated JNI glue in) + BoltFFI Kotlin bindings, then the
  # facet-generated Kotlin types (Event, ViewModel, Effect, Requests).
  # `packFlags`: "--release" builds the .so with cargo's release profile.
  generateWith = packFlags: ''
    echo "::: boltffi pack android ${packFlags}"
    (cd "$repo/crates/ffi" && boltffi pack android ${packFlags})
    echo "::: codegen kotlin"
    rm -rf "$repo/shells/android/generated/types"
    cargo run --locked --quiet --manifest-path "$repo/Cargo.toml" \
      -p habits-ffi --features codegen --bin codegen -- \
      kotlin "$repo/shells/android/generated/types"
    # facet_generate also writes a standalone JVM build script; we compile the
    # sources inside :shared instead, and a stray .kts there breaks kotlinc.
    rm -f "$repo/shells/android/generated/types/build.gradle.kts"
  '';
  generate = generateWith "";

  gradleRun = ''
    gradle_run() {
      (cd "$repo/shells/android" && gradle --no-daemon --console=plain "$@")
    }
  '';

  androidBuild = mkScript "android-build" buildInputs ''
    ${generate}
    ${gradleRun}
    echo "::: gradle assembleDebug"
    gradle_run assembleDebug "$@"
    ls -l "$repo"/shells/android/app/build/outputs/apk/debug/*.apk
  '';

  # The release key's certificate (SHA-256, docs/android.md "Releases").
  # android-release refuses an APK signed by anything else: phones only
  # update an app signed by the key they installed it with.
  releaseCertSha256 = "ba748be90592070ac3fb5e2db23b209a0c938dc0b45da76546d312bcfc002e78";
  buildToolsDir = "${sdkRoot}/build-tools/${pins.buildTools}";

  # The signed release APK: release .so's, assembleRelease (signed with the
  # key from ~/.config/habits-clone/release.properties or
  # $TANDEM_RELEASE_PROPERTIES; app/build.gradle.kts), copied to
  # shells/android/out/tandem-<versionName>.apk with a .sha256 beside it.
  androidRelease =
    mkScript "android-release"
      (
        buildInputs
        ++ [
          pkgs.gnused
          pkgs.gnugrep
        ]
      )
      ''
        props="''${TANDEM_RELEASE_PROPERTIES:-$HOME/.config/habits-clone/release.properties}"
        if [ ! -f "$props" ]; then
          echo "android-release: no release signing properties at $props" >&2
          echo "  (set TANDEM_RELEASE_PROPERTIES, or see docs/android.md \"Releases\")" >&2
          exit 1
        fi

        ${generateWith "--release"}
        ${gradleRun}
        echo "::: gradle assembleRelease"
        gradle_run assembleRelease "$@"

        apk="$repo/shells/android/app/build/outputs/apk/release/app-release.apk"
        if [ ! -f "$apk" ]; then
          echo "android-release: no signed APK at $apk" >&2
          exit 1
        fi
        badging="$(${buildToolsDir}/aapt2 dump badging "$apk")"
        version="$(printf '%s\n' "$badging" | sed -n "s/^package: .* versionName='\([^']*\)'.*/\1/p")"
        if [ -z "$version" ]; then
          echo "android-release: no versionName in $apk" >&2
          exit 1
        fi
        if printf '%s\n' "$badging" | grep -q '^application-debuggable'; then
          echo "android-release: $apk is debuggable" >&2
          exit 1
        fi

        out="$repo/shells/android/out"
        mkdir -p "$out"
        dest="$out/tandem-$version.apk"
        cp "$apk" "$dest"

        echo "::: apksigner verify --print-certs"
        certs="$(${buildToolsDir}/apksigner verify --verbose --print-certs "$dest")"
        printf '%s\n' "$certs"
        # Every signer line (v1 "Signer #1", v2 "V2 Signer", …) names one cert.
        signers="$(printf '%s\n' "$certs" | sed -n 's/.*[Ss]igner.*certificate SHA-256 digest: //p' | sort -u)"
        if [ "$signers" != "${releaseCertSha256}" ]; then
          echo "android-release: $dest is not signed by the release key (${releaseCertSha256}) alone" >&2
          exit 1
        fi

        (cd "$out" && sha256sum "tandem-$version.apk" >"tandem-$version.sha256")
        echo "::: $dest ($(stat -c %s "$dest") bytes)"
        echo "::: sha256 $(cut -d' ' -f1 "$out/tandem-$version.sha256")"
      '';

  androidEmulator = mkScript "android-emulator" [ sdk pkgs.procps ] ''
    ${emulatorPrelude}
    avd="tandem-api${lib.replaceStrings [ "." ] [ "_" ] pins.imageApi}"
    emulator_log="$cache/emulator-$port.log"

    # The launcher execs into qemu, which keeps these arguments.
    emulator_running() { pgrep -f -- "-avd $avd -port $port " >/dev/null; }

    case "''${1:-start}" in
      stop)
        if emulator_up; then adb -s "$serial" emu kill >/dev/null 2>&1 || true; fi
        for _ in $(seq 60); do
          emulator_running || break
          sleep 0.5
        done
        if emulator_running; then pkill -f -- "-avd $avd -port $port " || true; fi
        echo "$serial stopped"
        exit 0
        ;;
      start) ;;
      *)
        echo "usage: android-emulator [start|stop]" >&2
        exit 2
        ;;
    esac

    if emulator_up; then
      echo "$serial already running"
      exit 0
    fi

    # Hand-written AVD (no avdmanager/JDK needed); recreated if the SDK path moved.
    sysdir="system-images/android-${pins.imageApi}/${pins.imageTag}/${pins.imageAbi}/"
    if ! grep -qsF "$ANDROID_SDK_ROOT" "$ANDROID_AVD_HOME/$avd.avd/.sdk"; then
      rm -rf "''${ANDROID_AVD_HOME:?}/$avd.avd"
      mkdir -p "$ANDROID_AVD_HOME/$avd.avd"
      printf '%s\n' \
        "avd.ini.encoding=UTF-8" \
        "path=$ANDROID_AVD_HOME/$avd.avd" \
        "target=android-${pins.imageApi}" > "$ANDROID_AVD_HOME/$avd.ini"
      printf '%s\n' \
        "AvdId=$avd" \
        "avd.ini.displayname=$avd" \
        "abi.type=${pins.imageAbi}" \
        "hw.cpu.arch=x86_64" \
        "hw.cpu.ncore=4" \
        "hw.ramSize=4096" \
        "disk.dataPartition.size=6G" \
        "image.sysdir.1=$sysdir" \
        "tag.id=${pins.imageTag}" \
        "hw.lcd.width=1080" \
        "hw.lcd.height=2400" \
        "hw.lcd.density=420" \
        "hw.keyboard=yes" \
        "hw.gpu.enabled=yes" \
        "hw.gpu.mode=swiftshader_indirect" \
        "fastboot.forceColdBoot=yes" > "$ANDROID_AVD_HOME/$avd.avd/config.ini"
      echo "$ANDROID_SDK_ROOT" > "$ANDROID_AVD_HOME/$avd.avd/.sdk"
    fi

    if [ ! -w /dev/kvm ]; then
      echo "android-emulator: /dev/kvm is not writable; the emulator needs KVM" >&2
      exit 1
    fi

    adb start-server >/dev/null
    if emulator_running; then
      # Booting (or shutting down) from an earlier call: just wait for it.
      echo "::: $avd is already starting as $serial"
    else
      echo "::: booting $avd as $serial (log: $emulator_log)"
      # -read-only: tracks share the AVD; each instance gets a scratch copy
      # (several may run at once on different ports).
      nohup emulator -avd "$avd" -port "$port" -read-only \
        -no-window -gpu swiftshader_indirect -no-snapshot-save \
        -no-boot-anim -no-audio -no-metrics \
        >"$emulator_log" 2>&1 &
    fi

    deadline=$((SECONDS + ''${HABITS_EMULATOR_BOOT_TIMEOUT:-420}))
    until [ "$(adb -s "$serial" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; do
      if [ "$SECONDS" -ge 5 ] && ! emulator_running; then
        echo "android-emulator: emulator exited during boot; tail of $emulator_log:" >&2
        tail -n 40 "$emulator_log" >&2
        exit 1
      fi
      if [ "$SECONDS" -ge "$deadline" ]; then
        echo "android-emulator: boot timed out; tail of $emulator_log:" >&2
        tail -n 40 "$emulator_log" >&2
        pkill -f -- "-avd $avd -port $port " || true
        exit 1
      fi
      sleep 3
    done

    # Steadier UI tests.
    for s in window_animation_scale transition_animation_scale animator_duration_scale; do
      adb -s "$serial" shell settings put global "$s" 0
    done
    echo "$serial booted in ''${SECONDS}s"
  '';

  # T3: the instrumented suite on the emulator against the real Rust core,
  # with a local dev-oidc + habits-server for the sign-in and sync e2e
  # (docs/dev-oidc.md, setup A: `adb reverse`, the app uses 127.0.0.1).
  androidTestE2e =
    mkScript "android-test-e2e"
      (
        buildInputs
        ++ [
          sdk
          server.habits-server
          server.dev-oidc
          pkgs.curl
          pkgs.gnugrep
          pkgs.util-linux
        ]
      )
      ''
        ${emulatorPrelude}

        # One run per emulator at a time: the emulator, the `adb reverse`
        # ports and the backend ports are shared by every checkout, and a
        # second run would install its APK and point the tests at its own
        # dev-oidc mid-run. Another checkout's run makes this one wait. The
        # lock is held by flock itself (-o), so the adb server or an emulator
        # this run starts doesn't inherit it.
        lock="$cache/e2e-$port.lock"
        if [ "''${HABITS_E2E_LOCK:-}" != "$lock" ]; then
          export HABITS_E2E_LOCK="$lock"
          flock -n "$lock" true || echo "::: waiting for another android-test-e2e on $serial"
          exec flock -o -w "''${HABITS_E2E_LOCK_TIMEOUT:-3600}" "$lock" "$0" "$@"
        fi
        logs="$cache/e2e/$(printf '%s' "$repo" | sha256sum | cut -c1-12)"
        mkdir -p "$logs"

        ${generate}
        ${gradleRun}

        oidc_port="''${HABITS_E2E_OIDC_PORT:-10411}"
        server_port="''${HABITS_E2E_SERVER_PORT:-10410}"
        issuer="http://127.0.0.1:$oidc_port/application/o/tandem/"
        backend="$(mktemp -d -t habits-e2e.XXXXXX)"
        started=0
        pids=()
        cleanup() {
          for pid in "''${pids[@]}"; do kill "$pid" 2>/dev/null || true; done
          wait 2>/dev/null || true
          if emulator_up; then
            adb -s "$serial" reverse --remove "tcp:$oidc_port" >/dev/null 2>&1 || true
            adb -s "$serial" reverse --remove "tcp:$server_port" >/dev/null 2>&1 || true
          fi
          rm -rf "$backend"
          if [ "$started" = 1 ]; then ${lib.getExe androidEmulator} stop; fi
        }
        trap cleanup EXIT

        # Held by something outside the lock (a dev server, another port
        # setting): its dev-oidc would answer the readiness check below.
        for p in "$oidc_port" "$server_port"; do
          if (exec 3<>"/dev/tcp/127.0.0.1/$p") 2>/dev/null; then
            echo "android-test-e2e: 127.0.0.1:$p is in use; set HABITS_E2E_OIDC_PORT / HABITS_E2E_SERVER_PORT" >&2
            exit 1
          fi
        done

        echo "::: dev-oidc ($issuer) and habits-server (127.0.0.1:$server_port), logs in $logs"
        dev-oidc serve --listen "127.0.0.1:$oidc_port" --key "$backend/oidc-key.json" \
          2>"$logs/dev-oidc.log" &
        pids+=("$!")
        for _ in $(seq 100); do
          curl -fsS "''${issuer}.well-known/openid-configuration" >/dev/null 2>&1 && break
          sleep 0.1
        done
        HABITS_DB="$backend/habits.db" HABITS_LISTEN="127.0.0.1:$server_port" \
          HABITS_OIDC_ISSUER="$issuer" HABITS_OIDC_AUDIENCE=tandem \
          habits-server 2>"$logs/server.log" &
        pids+=("$!")
        for _ in $(seq 100); do
          habits-server healthcheck "127.0.0.1:$server_port" 2>/dev/null && break
          sleep 0.1
        done
        habits-server healthcheck "127.0.0.1:$server_port"

        if ! emulator_up; then
          ${lib.getExe androidEmulator} start
          started=1
        fi
        adb -s "$serial" reverse "tcp:$oidc_port" "tcp:$oidc_port" >/dev/null
        adb -s "$serial" reverse "tcp:$server_port" "tcp:$server_port" >/dev/null

        # ANDROID_SERIAL keeps AGP off any other attached device.
        export ANDROID_SERIAL="$serial"
        echo "::: gradle connectedDebugAndroidTest on $serial"
        gradle_run connectedDebugAndroidTest \
          "-Pandroid.testInstrumentationRunnerArguments.devOidcIssuer=$issuer" \
          "-Pandroid.testInstrumentationRunnerArguments.syncServer=http://127.0.0.1:$server_port" \
          "$@"
        echo "::: reports: $repo/shells/android/app/build/reports/androidTests/connected/"

        if [ "$#" -gt 0 ]; then
          echo "::: filtered run: skipping the server-side sync check"
          exit 0
        fi
        # SignInSyncTest signed in as alice, created a habit and synced it.
        echo "::: the server has the habit the app synced"
        token="$(dev-oidc mint --key "$backend/oidc-key.json" --issuer "$issuer" --sub alice --email alice@example.com)"
        curl -fsS "http://127.0.0.1:$server_port/api/v1/sync" \
          -H "Authorization: Bearer $token" -H 'Content-Type: application/json' \
          -d '{"api_version":1,"node":1,"cursor":0,"changes":[]}' >"$backend/pull.json"
        if ! grep -q '"Synced from Android"' "$backend/pull.json"; then
          echo "android-test-e2e: the server has no 'Synced from Android' habit for alice" >&2
          head -c 2000 "$backend/pull.json" >&2
          exit 1
        fi
        echo "::: server check passed"
      '';

  # T2: JVM unit tests and the Roborazzi screenshot goldens, then the APK.
  verifyT2 = mkScript "android-verify-t2" buildInputs ''
    ${generate}
    ${gradleRun}
    echo "::: gradle verifyRoborazziDebug (unit + screenshot tests) assembleDebug"
    gradle_run verifyRoborazziDebug assembleDebug
  '';

  # Screenshot goldens (shells/android/app/src/test/screenshots). `record`
  # rewrites them: review every changed image before committing (CLAUDE.md).
  androidScreenshots = mkScript "android-screenshots" buildInputs ''
    ${generate}
    ${gradleRun}
    case "''${1:-verify}" in
      verify) gradle_run verifyRoborazziDebug ;;
      record)
        # Roborazzi copies build/intermediates/roborazzi back into the golden
        # dir whenever the test task is up to date, so images of removed
        # cases would come back: start from an empty cache.
        rm -rf "$repo/shells/android/app/build/intermediates/roborazzi"
        gradle_run recordRoborazziDebug --rerun-tasks
        ;;
      compare)
        gradle_run compareRoborazziDebug
        echo "::: diffs: $repo/shells/android/app/build/outputs/roborazzi/"
        ;;
      *)
        echo "usage: android-screenshots [verify|record|compare]" >&2
        exit 2
        ;;
    esac
  '';

  # T5, our side: the debug APK on the parity emulator, captured through
  # tools/parity/parity.py's `ours` adapter into $cache/parity/ours (the same
  # screen ids and manifest format as parity-shots-upstream).
  parityShotsOurs =
    mkScript "parity-shots-ours"
      (
        buildInputs
        ++ [
          sdk
          parityPython
        ]
      )
      ''
        ${generate}
        ${gradleRun}
        echo "::: gradle assembleDebug"
        gradle_run assembleDebug
        apk="$repo/shells/android/app/build/outputs/apk/debug/app-debug.apk"
        parity="$cache/parity"

        serial="emulator-''${PARITY_PORT:-5590}"
        started=0
        if [ "$(${parityEmulator} status)" != "$serial up" ]; then
          ${parityEmulator} start
          started=1
        fi
        stop_emulator() {
          if [ "$started" = 1 ] && [ "''${PARITY_KEEP_EMULATOR:-0}" != 1 ]; then
            ${parityEmulator} stop
          fi
        }
        trap stop_emulator EXIT

        # Staged, then promoted only on success (as parity-shots-upstream):
        # a partial run (--only) merges into the complete set.
        out="$parity/ours"
        python3 "$repo/tools/parity/parity.py" capture --app ours --apk "$apk" \
          --source "$(git -C "$repo" rev-parse HEAD)" \
          --serial "$serial" --screens "$repo/tools/parity/screens.json" \
          --fixtures "$repo/fixtures/parity" --out "$out.new" "$@"
        python3 "$repo/tools/parity/parity.py" promote --staged "$out.new" --dir "$out" \
          --screens "$repo/tools/parity/screens.json"
      '';

  app = drv: {
    type = "app";
    program = lib.getExe drv;
  };

  # The CLI and the runtime crate must be the same release.
  lockedBoltffi =
    let
      lock = builtins.fromTOML (builtins.readFile (root + "/Cargo.lock"));
      matches = builtins.filter (p: p.name == "boltffi") lock.package;
    in
    if matches == [ ] then null else (builtins.head matches).version;
in
{
  packages = {
    inherit boltffi;
    android-sdk = sdk;
  };

  checks = {
    boltffi-cli = boltffi;
    boltffi-version-pin = pkgs.runCommand "boltffi-version-pin" { } ''
      if [ "${toString lockedBoltffi}" != "${boltffi.version}" ]; then
        echo "boltffi CLI ${boltffi.version} != boltffi crate ${toString lockedBoltffi} in Cargo.lock" >&2
        echo "bump nix/boltffi.nix and Cargo.toml together (docs/adr/0002)" >&2
        exit 1
      fi
      touch $out
    '';
  };

  apps = {
    android-build = app androidBuild;
    android-release = app androidRelease;
    android-emulator = app androidEmulator;
    android-test-e2e = app androidTestE2e;
    android-screenshots = app androidScreenshots;
    parity-shots-ours = app parityShotsOurs;
  };

  devShells.android = pkgs.mkShell (
    sdkEnv
    // {
      packages = buildInputs ++ [
        sdk
        pkgs.cargo-ndk
        pkgs.cargo-nextest
      ];
      shellHook = cacheEnv;
    }
  );

  verify = {
    t2 = verifyT2;
    t3 = androidTestE2e;
  };
}
