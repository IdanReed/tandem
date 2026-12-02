# Track: parity (PLAN.md §6 T5, visual parity). docs/parity.md has the details.
#
#   nix run .#parity-build-upstream   pinned upstream → debug APK (Gradle, non-hermetic)
#   nix run .#parity-emulator         boot the parity AVD headless (`-- stop` to stop)
#   nix run .#parity-shots-upstream   build if needed, boot, load fixtures/parity, screenshot
#   nix run .#parity-report           side-by-side HTML of upstream/ vs ours/
#
# State: ~/.cache/habits-clone/parity/ (source copy, Gradle home, AVD, shots).
{
  pkgs,
  lib,
  inputs,
  root,
  ...
}@ctx:
let
  upstream = inputs.uhabits-upstream;

  # Build SDK for upstream (compileSdk 36). AGP 8.9 defaults to build-tools
  # 35.0.0 and can't download it into the read-only store SDK, so it ships
  # here; aapt2 comes from 36.0.0, the build-tools matching compileSdk.
  buildPins = {
    platform = "36";
    buildTools = [
      "35.0.0"
      "36.0.0"
    ];
    aapt2 = "36.0.0";
  };
  buildSdk =
    (pkgs.androidenv.composeAndroidPackages {
      platformVersions = [ buildPins.platform ];
      buildToolsVersions = buildPins.buildTools;
      includeEmulator = false;
      includeSystemImages = false;
      includeNDK = false;
      includeCmake = false;
    }).androidsdk;
  buildSdkRoot = "${buildSdk}/libexec/android-sdk";

  # Runtime SDK: the same emulator, system image and adb as T3
  # (nix/android.nix), so both apps are shot on the same device image and a
  # single adb server version serves every track.
  runtimeSdk = (import ./android.nix ctx).packages.android-sdk;
  runtimeSdkRoot = "${runtimeSdk}/libexec/android-sdk";

  # Upstream pins Gradle 8.11.1 (wrapper) and `jvmToolchain(17)`; Gradle
  # running on JDK 17 satisfies the toolchain without auto-provisioning.
  gradle = pkgs.gradle_8;
  jdk = pkgs.jdk17;

  python = pkgs.python3.withPackages (ps: [ ps.pillow ]);
  tools = root + "/tools/parity";
  fixtures = root + "/fixtures/parity";

  cacheEnv = ''
    cache="''${XDG_CACHE_HOME:-$HOME/.cache}/habits-clone"
    parity="$cache/parity"
    mkdir -p "$parity"
  '';

  mkScript =
    name: runtimeInputs: text:
    pkgs.writeShellApplication {
      inherit name;
      runtimeInputs = runtimeInputs ++ [ pkgs.coreutils ];
      text = ''
        ${cacheEnv}
        ${text}
      '';
    };

  buildUpstream = mkScript "parity-build-upstream" [ gradle jdk ] ''
    export JAVA_HOME=${jdk.home}
    export ANDROID_HOME=${buildSdkRoot}
    export ANDROID_SDK_ROOT=${buildSdkRoot}
    export GRADLE_USER_HOME="$parity/gradle"
    export ANDROID_USER_HOME="$parity/android-build"
    mkdir -p "$GRADLE_USER_HOME" "$ANDROID_USER_HOME"

    # Gradle needs a writable tree; build outputs survive source refreshes
    # only while the pinned source stays the same.
    src="$parity/upstream-src"
    if [ "$(cat "$src/.parity-source" 2>/dev/null || true)" != "${upstream}" ]; then
      echo "::: copying ${upstream} → $src"
      rm -rf "$src"
      mkdir -p "$src"
      cp -r ${upstream}/. "$src"/
      chmod -R u+w "$src"
      echo "${upstream}" > "$src/.parity-source"
    fi

    apk="$parity/upstream-debug.apk"
    start=$SECONDS
    echo "::: gradle :uhabits-android:assembleDebug (upstream @ 82c1ff28)"
    (
      cd "$src"
      gradle --no-daemon --console=plain \
        -Dorg.gradle.jvmargs=-Xmx4g \
        -Pandroid.aapt2FromMavenOverride=${buildSdkRoot}/build-tools/${buildPins.aapt2}/aapt2 \
        -Pkotlin.compiler.execution.strategy=in-process \
        -Porg.gradle.java.installations.auto-download=false \
        :uhabits-android:assembleDebug "$@"
    )
    cp "$src/uhabits-android/build/outputs/apk/debug/uhabits-android-debug.apk" "$apk"
    echo "${upstream}" > "$apk.source"
    echo "::: $apk ($(du -h "$apk" | cut -f1)) built in $((SECONDS - start))s"
  '';

  runtimeEnv = ''
    export ANDROID_HOME=${runtimeSdkRoot}
    export ANDROID_SDK_ROOT=${runtimeSdkRoot}
  '';
  runtimeInputs = [
    runtimeSdk
    pkgs.procps
    pkgs.findutils
    pkgs.gnugrep
  ];

  emulator = mkScript "parity-emulator" runtimeInputs ''
    ${runtimeEnv}
    ${builtins.readFile (tools + "/emulator.sh")}
  '';

  # Every run keeps the previous set as <dir>.prev and diffs against it, so
  # each run doubles as a determinism check (DIR/determinism.json).
  shotsUpstream = mkScript "parity-shots-upstream" (runtimeInputs ++ [ python ]) ''
    ${runtimeEnv}
    export ANDROID_USER_HOME="$cache/android"
    apk="$parity/upstream-debug.apk"
    if [ "''${PARITY_REBUILD:-0}" = 1 ] || [ ! -f "$apk" ] \
      || [ "$(cat "$apk.source" 2>/dev/null || true)" != "${upstream}" ]; then
      ${lib.getExe buildUpstream}
    fi

    serial="emulator-''${PARITY_PORT:-5590}"
    started=0
    if [ "$(${lib.getExe emulator} status)" != "$serial up" ]; then
      ${lib.getExe emulator} start
      started=1
    fi
    stop_emulator() {
      if [ "$started" = 1 ] && [ "''${PARITY_KEEP_EMULATOR:-0}" != 1 ]; then
        ${lib.getExe emulator} stop
      fi
    }
    trap stop_emulator EXIT

    # Captured into a staging dir; the sets rotate only on success, so a
    # failed run never costs the last good set.
    out="$parity/upstream"
    python3 ${tools}/parity.py capture --app upstream --apk "$apk" --source ${upstream} \
      --serial "$serial" --screens ${tools}/screens.json --fixtures ${fixtures} \
      --out "$out.new" "$@"
    # A partial run (--only) is merged into the current set, so it stays
    # complete; either way the previous set becomes $out.prev and the
    # recaptured shots are diffed against it ($out/determinism.json).
    python3 ${tools}/parity.py promote --staged "$out.new" --dir "$out" --screens ${tools}/screens.json
  '';

  report = mkScript "parity-report" [ python ] ''
    out="$parity/report"
    rm -rf "$out"
    python3 ${tools}/report.py html --upstream "$parity/upstream" --ours "$parity/ours" \
      --screens ${tools}/screens.json --out "$out" "$@"
  '';

  # T5 entry point (CLAUDE.md). Upstream shots are reused while present;
  # PARITY_RECAPTURE_UPSTREAM=1 forces a new set. Our app is always
  # recaptured (its capture lives in nix/android.nix, so it is invoked by
  # flake reference; run from the repo root).
  shots = mkScript "parity-shots" [ pkgs.nix ] ''
    if [ "''${PARITY_RECAPTURE_UPSTREAM:-0}" = 1 ] || [ ! -f "$parity/upstream/manifest.json" ]; then
      ${lib.getExe shotsUpstream}
    fi
    nix run .#parity-shots-ours
    ${lib.getExe report}
  '';

  # T1: the screen contract agrees with the dataset, and the tools lint.
  # (The app scripts aren't built here: their closure is the 10 GiB emulator
  # SDK. writeShellApplication shellchecks them on first `nix run`.)
  contract =
    pkgs.runCommand "parity-contract"
      {
        nativeBuildInputs = [
          python
          pkgs.ruff
          pkgs.shellcheck
        ];
      }
      ''
        python3 ${tools}/parity.py validate --screens ${tools}/screens.json --fixtures ${fixtures}
        ruff check --no-cache --select E9,F ${tools}
        # A fragment: $cache and $parity come from the wrapper.
        shellcheck -s bash -e SC2154 ${tools}/emulator.sh
        touch $out
      '';

  app = drv: {
    type = "app";
    program = lib.getExe drv;
  };
in
{
  packages = {
    parity-build-sdk = buildSdk;
  };

  checks = {
    parity-contract = contract;
  };

  apps = {
    parity-build-upstream = app buildUpstream;
    parity-emulator = app emulator;
    parity-shots-upstream = app shotsUpstream;
    parity-report = app report;
    parity-shots = app shots;
  };
}
