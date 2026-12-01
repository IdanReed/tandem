# Track: oracle (PLAN.md §6 T4). Differential oracle over upstream uhabits-core.
#
# - packages.oracle-kotlin: the Kotlin harness (upstream uhabits-core JVM sources +
#   JSON Lines CLI), built hermetically with nixpkgs' Gradle mitm-cache
#   (tools/oracle-kotlin/deps.json). Refresh the lockfile after changing Gradle
#   dependencies, from the repo root:
#     $(nix build --no-link --print-out-paths .#oracle-kotlin.mitmCache.updateScript)
# - packages.oracle-diff: the Rust runner (crates/oracle), built with crane.
# - apps.oracle-kotlin / apps.oracle-diff: the CLIs; oracle-diff is wired to the harness.
# - devShells.oracle: jdk, gradle, kotlin, sqlite, with UHABITS_SRC set.
{
  pkgs,
  lib,
  craneLib,
  inputs,
  root,
  ...
}:
let
  upstream = inputs.uhabits-upstream;
  gradle = pkgs.gradle_8;
  jre = pkgs.jdk21_headless;
  harnessRoot = root + "/tools/oracle-kotlin";

  harness = pkgs.stdenv.mkDerivation (finalAttrs: {
    pname = "oracle-kotlin";
    version = "0.1.0";

    src = lib.fileset.toSource {
      root = harnessRoot;
      fileset = lib.fileset.unions [
        (harnessRoot + "/build.gradle.kts")
        (harnessRoot + "/settings.gradle.kts")
        (harnessRoot + "/gradle.properties")
        (harnessRoot + "/src")
      ];
    };

    nativeBuildInputs = [
      gradle
      pkgs.makeWrapper
    ];

    mitmCache = gradle.fetchDeps {
      pkg = finalAttrs.finalPackage;
      data = harnessRoot + "/deps.json";
    };

    # Pinned upstream tree; build.gradle.kts compiles its uhabits-core sources.
    UHABITS_SRC = "${upstream}";

    gradleFlags = [ "-Dfile.encoding=utf-8" ];
    gradleBuildTask = "installHarness";

    installPhase = ''
      runHook preInstall
      mkdir -p $out/share/oracle-kotlin $out/bin
      cp -r build/harness/lib $out/share/oracle-kotlin/lib
      classpath=$(find $out/share/oracle-kotlin/lib -name '*.jar' | sort | paste -sd:)
      makeWrapper ${lib.getExe' jre "java"} $out/bin/oracle-kotlin \
        --add-flags "-Duser.timezone=UTC -Duser.language=en -Duser.country=US -Dfile.encoding=UTF-8" \
        --add-flags "-XX:+UseSerialGC -cp $classpath habits.oracle.MainKt"
      runHook postInstall
    '';

    meta = {
      description = "Oracle harness: upstream uhabits-core answering JSON scenarios";
      mainProgram = "oracle-kotlin";
      sourceProvenance = with lib.sourceTypes; [
        fromSource
        binaryBytecode # mitm cache
      ];
    };
  });

  cargoSrc = lib.fileset.toSource {
    inherit root;
    fileset = lib.fileset.unions [
      (craneLib.fileset.commonCargoSources root)
      # habits-io include_str!s upstream's migration scripts.
      (lib.fileset.fileFilter (f: f.hasExt "sql") (root + "/crates"))
    ];
  };
  cargoCommon = {
    src = cargoSrc;
    strictDeps = true;
    pname = "habits-oracle";
    version = "0.1.0";
    cargoExtraArgs = "-p habits-oracle";
  };
  oracleDiff = craneLib.buildPackage (
    cargoCommon
    // {
      cargoArtifacts = craneLib.buildDepsOnly cargoCommon;
      doCheck = false; # the workspace tests run in checks.rust-tests
      meta.mainProgram = "oracle-diff";
    }
  );

  oracleDiffApp = pkgs.writeShellApplication {
    name = "oracle-diff";
    text = ''
      export ORACLE_HARNESS="''${ORACLE_HARNESS:-${lib.getExe harness}}"
      exec ${lib.getExe oracleDiff} "$@"
    '';
  };
in
{
  packages = {
    oracle-kotlin = harness;
    oracle-diff = oracleDiff;
  };

  apps = {
    oracle-kotlin = {
      type = "app";
      program = lib.getExe harness;
    };
    oracle-diff = {
      type = "app";
      program = lib.getExe oracleDiffApp;
    };
  };

  devShells.oracle = pkgs.mkShell {
    packages = [
      gradle
      pkgs.jdk21
      pkgs.kotlin
      pkgs.sqlite
    ];
    UHABITS_SRC = "${upstream}";
    shellHook = ''
      export GRADLE_USER_HOME="''${GRADLE_USER_HOME:-$HOME/.cache/habits-clone/gradle}"
    '';
  };
}
