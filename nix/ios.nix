# Track: ios (M0 spike S3, M3 track C3). Builds the SwiftUI shell on Linux with
# xtool. Pipeline and fallbacks: docs/adr/0003-ios-on-linux.md; the shell:
# docs/ios.md.
#
#   nix run .#ios-codegen        Swift types, BoltFFI bindings, type schema
#   nix run .#swift-linux-test   swift build + swift test on Linux (no SDK)
#   nix run .#ios-build          Tandem.ipa + HabitsFFI.xcframework (needs the SDK)
#
# The one impure input is xtool's Darwin SDK, which the user builds once from an
# Xcode .xip they download with their Apple ID (`nix run .#ios-sdk-status` says how).
# xtool keeps it outside the store, at
#   $XDG_CONFIG_HOME/swiftpm/swift-sdks/darwin.artifactbundle (or ~/.swiftpm/...),
# so the apps below look it up at run time.
{
  pkgs,
  lib,
  toolchain,
  ...
}@ctx:
let
  inherit (pkgs) xtool;
  # Must equal the boltffi runtime crate (ADR 0002); shared with nix/android.nix.
  boltffi = import ./boltffi.nix ctx;
  llvm = pkgs.llvmPackages.llvm;
  clang = pkgs.llvmPackages.clang-unwrapped;

  # nixpkgs' xtool.sdk builds from Xcode 27.1 to match its Swift (6.4.2).
  xcodeVersion = "27.1";
  deploymentTarget = "17.0";

  # The Swift that nixpkgs' xtoolBuildHook propagates: its `clang` runs the
  # unwrapped compiler for Apple targets, because cc-wrapper adds Linux link
  # flags. The hook itself is unusable here: it depends on the Xcode-built SDK.
  swift =
    lib.findFirst (p: lib.getName p == "swift")
      (throw "nix/ios.nix: xtoolBuildHook no longer propagates swift")
      pkgs.xtoolBuildHook.propagatedBuildInputs;

  # Shell helpers shared by the apps. `sdk_state` mirrors xtool's own checks
  # (Sources/PackLib/DarwinSDK.swift, XToolSupport/SDKCommand.swift).
  helpers = ''
    xcode_version=${xcodeVersion}
    xip_name="Xcode_${xcodeVersion}.xip"
    xip_url="https://developer.apple.com/services-account/download?path=/Developer_Tools/Xcode_${xcodeVersion}/Xcode_${xcodeVersion}.xip"
    # Shared by every checkout: only what is the same for all of them (the
    # gcroot keeping xtool's toolset alive). Build outputs go in
    # `checkout_cache`.
    cache="''${XDG_CACHE_HOME:-$HOME/.cache}/habits-clone/ios"
    setup_cmd="nix run .#ios-sdk-setup -- ~/Downloads/$xip_name"

    repo_root() {
      git rev-parse --show-toplevel 2>/dev/null || {
        echo "error: run this from inside the uhabits-clone checkout" >&2
        return 1
      }
    }

    # checkout_cache <repo root>: this checkout's own build directory under
    # $cache, keyed by its path. Worktrees build different code: a shared
    # cargo target or SwiftPM scratch dir hands one worktree's dev-oidc,
    # habits-server or staticlib to another's tests.
    checkout_cache() {
      echo "$cache/$(printf '%s' "$1" | sha256sum | cut -c1-12)"
    }

    sdk_bundle() {
      if [ -n "''${XDG_CONFIG_HOME:-}" ]; then
        echo "$XDG_CONFIG_HOME/swiftpm/swift-sdks/darwin.artifactbundle"
      else
        echo "$HOME/.swiftpm/swift-sdks/darwin.artifactbundle"
      fi
    }

    iphoneos_sdk() {
      local sdk
      for sdk in "$1"/Developer/Platforms/iPhoneOS.platform/Developer/SDKs/iPhoneOS[0-9]*.sdk; do
        if [ -d "$sdk" ]; then
          echo "$sdk"
          return 0
        fi
      done
      return 1
    }

    # The SDK's version stamp names the toolset xtool built it with; nixpkgs
    # bumps change those paths, which makes xtool rebuild (normal SDK) or
    # refuse (slim SDK).
    wrapper_path() {
      grep -o -m 1 "/nix/store/[a-z0-9]*-$1" ${xtool}/bin/xtool
    }

    # Prints one of: ok, missing, broken, stale-normal, stale-slim.
    sdk_state() {
      local bundle stamp
      bundle=$(sdk_bundle)
      if [ ! -d "$bundle" ]; then
        echo missing
        return
      fi
      if ! iphoneos_sdk "$bundle" >/dev/null; then
        echo broken
        return
      fi
      # The toolset holds copies of nixpkgs' lld/llvm binaries; they stop
      # running if their libraries were garbage-collected.
      if ! "$bundle/toolset/bin/orig/ld64.lld" --version >/dev/null 2>&1; then
        echo broken
        return
      fi
      stamp=$(cat "$bundle/darwin-sdk-version.txt" 2>/dev/null || true)
      if [[ $stamp != *"XTL_TOOLSET_TARBALL=$(wrapper_path xtool-toolset)"* ]] ||
        [[ $stamp != *"XTL_OAM_TARBALL=$(wrapper_path xtool-open-apple-macros)"* ]]; then
        if [ -d "$bundle/Xcode.app" ]; then echo stale-normal; else echo stale-slim; fi
        return
      fi
      echo ok
    }

    print_setup_steps() {
      cat <<EOF
    To install it (one time):
      1. In a browser, sign in to developer.apple.com with any Apple ID (a free
         one works; accept the developer agreement if asked) and download
         Xcode $xcode_version ($xip_name, roughly 5 GB):
           $xip_url
         or search "Xcode $xcode_version" on https://developer.apple.com/download/all/
         Use exactly $xcode_version: nixpkgs pairs it with its Swift (${pkgs.swift.version}).
      2. From the repo root (unattended; estimate 10-30 min; leave ~25 GB free
         while it unpacks Xcode; the installed SDK is ~7 GB):
           $setup_cmd
         Add --slim before the path for a ~3 GB SDK that can't update itself:
         re-run this (keep the .xip) after nixpkgs bumps xtool or LLVM.
      3. Check it:
           nix run .#ios-sdk-status
    No Apple ID is entered into any tool here: the browser download is the
    only sign-in. Signing happens later, on the phone, in SideStore.
    EOF
    }
  '';

  mkApp = name: runtimeInputs: text: {
    drv = pkgs.writeShellApplication {
      inherit name text;
      runtimeInputs = [
        pkgs.git
        pkgs.coreutils
        pkgs.gnugrep
        pkgs.gnused
      ]
      ++ runtimeInputs;
      # `helpers` defines variables not every app reads.
      excludeShellChecks = [ "SC2034" ];
    };
  };

  sdkStatus = mkApp "ios-sdk-status" [ xtool swift ] ''
    ${helpers}
    bundle=$(sdk_bundle)
    state=$(sdk_state)
    echo "Darwin SDK for xtool ($bundle): $state"
    case $state in
      ok)
        echo "  iPhoneOS SDK: $(iphoneos_sdk "$bundle")"
        xtool sdk status | sed 's/^/  /'
        ;;
      missing)
        echo
        print_setup_steps
        ;;
      broken)
        echo "  The SDK is incomplete, or its toolset lost its libraries to a"
        echo "  nix garbage collection. Re-install it:"
        echo "    $setup_cmd"
        ;;
      stale-normal)
        echo "  Built by an older xtool/LLVM. The next 'nix run .#ios-build' rebuilds"
        echo "  it in place from the Xcode copy it keeps (a few minutes)."
        ;;
      stale-slim)
        echo "  Built by an older xtool/LLVM, and slim SDKs can't be updated. Re-run:"
        echo "    $setup_cmd"
        ;;
    esac

    echo
    if [ -S /var/run/usbmuxd ] || [ -S /run/usbmuxd ]; then
      echo "usbmuxd: running (needed only to install over USB: iloader, xtool)"
    else
      echo "usbmuxd: not running. Only needed to install over USB (iloader, xtool);"
      echo "  on NixOS set services.usbmuxd.enable = true (or programs.xtool.enable = true)."
    fi
    [ "$state" = ok ] || [ "$state" = stale-normal ]
  '';

  sdkSetup = mkApp "ios-sdk-setup" [ xtool swift ] ''
    ${helpers}
    slim=()
    if [ "''${1:-}" = --slim ]; then
      slim=(--slim)
      shift
    fi
    if [ $# -ne 1 ]; then
      echo "usage: nix run .#ios-sdk-setup -- [--slim] /path/to/$xip_name" >&2
      echo >&2
      print_setup_steps >&2
      exit 2
    fi
    xip=$1
    if [ ! -f "$xip" ] || [ "$(head -c 4 "$xip")" != "xar!" ]; then
      echo "error: $xip is not a .xip (xar) archive" >&2
      exit 1
    fi
    case $(basename "$xip") in
      *"$xcode_version"*) ;;
      *) echo "warning: expected Xcode $xcode_version ($xip_name); other versions may not match nixpkgs' Swift" >&2 ;;
    esac

    # The SDK's toolset is copied from nixpkgs' lld/llvm (via the xtool
    # wrapper). Root xtool so a garbage collection can't break those copies.
    mkdir -p "$cache/gcroots"
    nix-store --realise ${xtool} --add-root "$cache/gcroots/xtool" >/dev/null

    echo "Building the Darwin SDK from $xip (xtool sdk install ''${slim[*]})..."
    xtool sdk install "''${slim[@]}" "$xip"
    echo
    ${lib.getExe sdkStatus.drv}
  '';

  # Generated Swift, all git-ignored (like shells/android/generated/):
  #   Generated/SharedTypes/   facet types + Serde runtime (crates/ffi codegen binary)
  #   Generated/HabitsFFI/     BoltFFI bindings (`boltffi generate swift`; `pack
  #                            apple` needs macOS, S3), header moved next to the
  #                            CHabitsFFI module map
  #   Generated/schema.json    the facet registry behind those types (the
  #                            codegen binary's `schema`), read by the fixture tests
  #   Generated/Info/          the app's Info.plist per configuration: release is
  #                            Support/Habits-Info.plist, debug adds
  #                            Support/Habits-Info.debug.plist (the ATS exception
  #                            for plain HTTP to dev-oidc and a dev server). xtool
  #                            takes one plist for every configuration, so ios-build
  #                            copies the one it builds to Habits-Info.plist.
  codegen = mkApp "ios-codegen" [ toolchain boltffi pkgs.stdenv.cc pkgs.python3 ] ''
    ${helpers}
    root=$(repo_root)
    shell="$root/shells/ios"
    gen="$shell/Generated"
    mkdir -p "$gen"

    echo "::: codegen swift (facet types)"
    rm -rf "$gen/SharedTypes"
    cargo run --locked --quiet --manifest-path "$root/Cargo.toml" \
      -p habits-ffi --features codegen --bin codegen -- swift "$gen"
    # facet_generate writes a standalone package; its targets are ours instead.
    # (It doesn't escape Swift keywords, so no shell-visible variant or field
    # may be named like one: docs/core.md, "Types".)
    rm -f "$gen/SharedTypes/Package.swift"

    echo "::: boltffi generate swift"
    rm -rf "$gen/HabitsFFI"
    (cd "$root/crates/ffi" &&
      boltffi --quiet generate swift --overlay "$shell/boltffi.apple.toml" -o "$gen/HabitsFFI")
    mv "$gen/HabitsFFI/boltffi.h" "$shell/Sources/CHabitsFFI/boltffi.h"

    echo "::: type schema"
    cargo run --locked --quiet --manifest-path "$root/Cargo.toml" \
      -p habits-ffi --features codegen --bin codegen -- schema "$gen/schema.json"

    echo "::: Info.plist per configuration"
    rm -rf "$gen/Info"
    mkdir -p "$gen/Info"
    # merge <out> <plist>...: the plists' top-level keys; none may repeat.
    merge_plists() {
      python3 - "$@" <<'PY'
    import plistlib, sys
    out, *paths = sys.argv[1:]
    info = {}
    for path in paths:
        with open(path, "rb") as f:
            keys = plistlib.load(f)
        clash = sorted(set(info) & set(keys))
        if clash:
            sys.exit(f"{path} repeats {clash}")
        info.update(keys)
    with open(out, "wb") as f:
        plistlib.dump(info, f)
    PY
    }
    merge_plists "$gen/Info/Habits-Info.release.plist" "$shell/Support/Habits-Info.plist"
    merge_plists "$gen/Info/Habits-Info.debug.plist" "$shell/Support/Habits-Info.plist" \
      "$shell/Support/Habits-Info.debug.plist"
  '';

  # habits-ffi as BoltFFI's own `build` compiles it: with the
  # `boltffi_binding_expansion` cfg and the expansion environment, BoltFFI's
  # macros export the symbols `boltffi generate swift` binds to
  # (`boltffi_init_class_…`); a plain cargo build exports older names
  # (`boltffi_core_ffi_new`). Only the staticlib: the crate's cdylib would
  # need the target's linker (Apple's, for iOS). Needs `root` and `build`
  # (checkout_cache).
  ffiStaticlib = ''
    # ffi_staticlib <rust triple> [extra cargo args, e.g. --release]
    ffi_staticlib() {
      local triple=$1
      shift
      BOLTFFI_BINDING_EXPANSION=1 \
        BOLTFFI_BINDING_EXPANSION_ROOT="$root/crates/ffi" \
        BOLTFFI_BINDING_EXPANSION_SOURCE="$root/crates/ffi/src/lib.rs" \
        BOLTFFI_BINDING_EXPANSION_SURFACE=native \
        BOLTFFI_BINDING_METADATA_FEATURES="" \
        cargo rustc --locked --manifest-path "$root/Cargo.toml" -p habits-ffi --lib \
        --crate-type staticlib --target "$triple" --target-dir "$build/target" "$@" \
        -- --cfg boltffi_binding_expansion
    }
  '';

  # Linux, no Darwin SDK: the generated types and bindings, HabitsKit and
  # HabitsCore built with nixpkgs Swift and tested with XCTest against the
  # host-built habits-ffi staticlib. The sync test runs the real dev-oidc and
  # habits-server, started here on loopback.
  swiftLinuxTest =
    mkApp "swift-linux-test"
      [
        toolchain
        swift
        pkgs.swiftpm
        pkgs.stdenv.cc
        pkgs.curl
        pkgs.procps
      ]
      ''
        ${helpers}
        ${ffiStaticlib}
        root=$(repo_root)
        build=$(checkout_cache "$root")
        shell="$root/shells/ios"
        triple=x86_64-unknown-linux-gnu
        target="$build/target"

        ${lib.getExe codegen.drv}

        echo "::: cargo (habits-ffi staticlib, $triple; dev-oidc, habits-server)"
        ffi_staticlib "$triple"
        cargo build --locked --manifest-path "$root/Cargo.toml" --target-dir "$target" \
          -p habits-dev-oidc -p habits-server
        mkdir -p "$shell/.rust/$triple"
        cp "$target/$triple/debug/libhabits_ffi.a" "$shell/.rust/$triple/"

        work=$(mktemp -d -t habits-ios-test.XXXXXX)
        cleanup() {
          for pid in $(jobs -p); do kill "$pid" 2>/dev/null || true; done
          wait 2>/dev/null || true
          rm -rf "$work"
        }
        trap cleanup EXIT INT TERM

        # Every sync round refreshes (the core refreshes within 60 s of expiry)
        # and dev-oidc rotates the refresh token on each refresh.
        oidc_port=''${HABITS_IOS_TEST_OIDC_PORT:-18611}
        server_port=''${HABITS_IOS_TEST_SERVER_PORT:-18610}
        # A port already answering is most likely another checkout's run: its
        # dev-oidc and server would pass the readiness check below and the
        # tests would sign in to the wrong code.
        for port in "$oidc_port" "$server_port"; do
          if (exec 3<>"/dev/tcp/127.0.0.1/$port") 2>/dev/null; then
            echo "error: 127.0.0.1:$port is in use (another swift-linux-test?);" \
              "set HABITS_IOS_TEST_OIDC_PORT / HABITS_IOS_TEST_SERVER_PORT" >&2
            exit 1
          fi
        done
        issuer="http://127.0.0.1:$oidc_port/application/o/tandem/"
        "$target/debug/dev-oidc" serve --listen "127.0.0.1:$oidc_port" \
          --access-token-ttl 5 --quiet &
        HABITS_DB="$work/server.db" HABITS_LISTEN="127.0.0.1:$server_port" \
          HABITS_OIDC_ISSUER="$issuer" HABITS_OIDC_AUDIENCE=tandem \
          "$target/debug/habits-server" >"$work/server.log" 2>&1 &
        for _ in $(seq 100); do
          curl -fsS "''${issuer}.well-known/openid-configuration" >/dev/null 2>&1 &&
            "$target/debug/habits-server" healthcheck "127.0.0.1:$server_port" 2>/dev/null && break
          sleep 0.1
        done
        "$target/debug/habits-server" healthcheck "127.0.0.1:$server_port"

        swift --version 2>&1 | head -n 1
        echo "::: swift build"
        swift build --package-path "$shell" --scratch-path "$build/swiftpm-linux"
        echo "::: swift test"
        HABITS_TEST_ISSUER="$issuer" HABITS_TEST_SERVER="http://127.0.0.1:$server_port" \
          swift test --package-path "$shell" --scratch-path "$build/swiftpm-linux"
      '';

  # Needs the SDK. Produces shells/ios/out/Tandem.ipa, unsigned (xtool applies
  # an ad-hoc signature only to embed the entitlements SideStore reads), and
  # shells/ios/out/HabitsFFI.xcframework for an Xcode build later.
  iosBuild =
    mkApp "ios-build"
      [
        toolchain
        swift
        pkgs.swiftpm
        pkgs.stdenv.cc
        xtool
        pkgs.unzip
        llvm
      ]
      ''
        ${helpers}
        ${ffiStaticlib}
        root=$(repo_root)
        build=$(checkout_cache "$root")
        shell="$root/shells/ios"
        bundle=$(sdk_bundle)
        state=$(sdk_state)
        case $state in
          ok | stale-normal) ;;
          *)
            echo "error: Darwin SDK is $state." >&2
            ${lib.getExe sdkStatus.drv} >&2 || true
            exit 1
            ;;
        esac
        # Debug builds allow plain HTTP to dev-oidc and a dev server (the
        # core, the handlers and the Info.plist's ATS exception, docs/ios.md);
        # release builds are https only.
        configuration=''${HABITS_IOS_CONFIGURATION:-release}
        case $configuration in
          release)
            profile=release
            cargo_profile=(--release)
            ;;
          debug)
            profile=debug
            cargo_profile=()
            ;;
          *)
            echo "error: HABITS_IOS_CONFIGURATION must be release or debug, not '$configuration'" >&2
            exit 2
            ;;
        esac

        ${lib.getExe codegen.drv}
        # xtool.yml's infoPath: the configuration's Info.plist.
        cp "$shell/Generated/Info/Habits-Info.$configuration.plist" "$shell/Generated/Info/Habits-Info.plist"

        # cc-rs adds --target=arm64-apple-ios[-simulator] -m*-version-min
        # -isysroot "$SDKROOT" itself; it only needs the compiler, archiver and
        # SDK path. Only the staticlib is built: the crate's cdylib would need
        # Apple's linker.
        build_slice() { # <rust triple> <SDK dir>
          echo "::: cargo rustc (habits-ffi staticlib, $1, SDK $(basename "$2"))"
          CC_aarch64_apple_ios=${clang}/bin/clang \
            AR_aarch64_apple_ios=${llvm}/bin/llvm-ar \
            CC_aarch64_apple_ios_sim=${clang}/bin/clang \
            AR_aarch64_apple_ios_sim=${llvm}/bin/llvm-ar \
            SDKROOT="$2" \
            IPHONEOS_DEPLOYMENT_TARGET=${deploymentTarget} \
            ffi_staticlib "$1" "''${cargo_profile[@]}"
          mkdir -p "$shell/.rust/$1"
          cp "$build/target/$1/$profile/libhabits_ffi.a" "$shell/.rust/$1/"
        }
        build_slice aarch64-apple-ios "$(iphoneos_sdk "$bundle")"
        sim_sdk=
        for s in "$bundle"/Developer/Platforms/iPhoneSimulator.platform/Developer/SDKs/iPhoneSimulator[0-9]*.sdk; do
          [ -d "$s" ] && sim_sdk=$s && break
        done
        if [ -n "$sim_sdk" ]; then
          build_slice aarch64-apple-ios-sim "$sim_sdk"
        else
          echo "note: no iPhoneSimulator SDK in the bundle; the xcframework gets the device slice only"
        fi

        echo "::: assembling out/HabitsFFI.xcframework (boltffi pack apple needs macOS)"
        xcf="$shell/out/HabitsFFI.xcframework"
        rm -rf "$xcf"
        libraries=""
        add_slice() { # <rust triple> <library id> <platform variant or "">
          [ -f "$shell/.rust/$1/libhabits_ffi.a" ] || return 0
          mkdir -p "$xcf/$2/Headers"
          cp "$shell/.rust/$1/libhabits_ffi.a" "$xcf/$2/"
          cp "$shell/Sources/CHabitsFFI/boltffi.h" "$xcf/$2/Headers/"
          printf '%s\n' 'module CHabitsFFI {' '    header "boltffi.h"' '    export *' '}' \
            >"$xcf/$2/Headers/module.modulemap"
          variant=""
          [ -n "$3" ] && variant="<key>SupportedPlatformVariant</key><string>$3</string>"
          libraries="$libraries<dict><key>BinaryPath</key><string>libhabits_ffi.a</string><key>HeadersPath</key><string>Headers</string><key>LibraryIdentifier</key><string>$2</string><key>LibraryPath</key><string>libhabits_ffi.a</string><key>SupportedArchitectures</key><array><string>arm64</string></array><key>SupportedPlatform</key><string>ios</string>$variant</dict>"
        }
        add_slice aarch64-apple-ios ios-arm64 ""
        add_slice aarch64-apple-ios-sim ios-arm64-simulator simulator
        cat >"$xcf/Info.plist" <<EOF
        <?xml version="1.0" encoding="UTF-8"?>
        <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
        <plist version="1.0"><dict><key>AvailableLibraries</key><array>$libraries</array><key>CFBundlePackageType</key><string>XFWK</string><key>XCFrameworkFormatVersion</key><string>1.0</string></dict></plist>
        EOF
        llvm-objdump --macho --private-headers "$xcf/ios-arm64/libhabits_ffi.a" 2>/dev/null |
          grep -m 2 -E 'platform|minos' || true

        echo "::: xtool dev build --ipa --configuration $configuration"
        # stdin from /dev/null: if xtool wants to prompt (e.g. for an SDK), fail
        # instead of hanging.
        (cd "$shell" && xtool dev build --ipa --configuration "$configuration" </dev/null)

        ipa="$shell/out/Tandem.ipa"
        mkdir -p "$shell/out"
        cp "$shell/xtool/Habits.ipa" "$ipa"

        echo "::: checking $ipa"
        listing=$(unzip -Z1 "$ipa")
        for f in Payload/Habits.app/Habits Payload/Habits.app/Info.plist Payload/Habits.app/AppIcon.png \
          Payload/Habits.app/PlugIns/HabitsWidget.appex/HabitsWidget \
          Payload/Habits.app/PlugIns/HabitsWidget.appex/Info.plist; do
          if ! grep -qxF "$f" <<<"$listing"; then
            echo "error: $f missing from $ipa" >&2
            exit 1
          fi
        done
        info=$(unzip -p "$ipa" Payload/Habits.app/Info.plist)
        grep -qF "<string>com.idanreed.tandem</string>" <<<"$info"
        # Plain HTTP: only a debug app may carry an ATS exception (xtool
        # writes XML plists).
        if [ "$configuration" = debug ]; then
          if ! grep -qF "<key>NSAllowsLocalNetworking</key>" <<<"$info"; then
            echo "error: the debug app's Info.plist lacks NSAllowsLocalNetworking" >&2
            exit 1
          fi
        else
          for plist in Payload/Habits.app/Info.plist Payload/Habits.app/PlugIns/HabitsWidget.appex/Info.plist; do
            contents=$(unzip -p "$ipa" "$plist")
            if grep -qF NSAppTransportSecurity <<<"$contents"; then
              echo "error: the release $plist carries an App Transport Security exception" >&2
              exit 1
            fi
          done
        fi
        exe="$build/Habits.bin"
        unzip -p "$ipa" Payload/Habits.app/Habits >"$exe"
        llvm-objdump --macho --private-headers "$exe" | grep -A4 LC_BUILD_VERSION | grep -E 'platform|minos' ||
          echo "warning: no LC_BUILD_VERSION in the app executable" >&2
        # The core is linked into the app, not into the widget extension.
        llvm-nm "$exe" 2>/dev/null | grep -q boltffi_init_class_habits_ffi_core_ffi_new ||
          echo "warning: the app executable doesn't export the habits-ffi entry points" >&2
        echo "::: wrote $ipa ($(du -h "$ipa" | cut -f1))"
      '';

  # T2 step (nix/verify.nix): the Linux Swift tests always, the iOS compile
  # gate when the SDK exists.
  t2 = mkApp "ios-verify-t2" [ ] ''
    ${helpers}
    ${lib.getExe swiftLinuxTest.drv}
    state=$(sdk_state)
    case $state in
      ok | stale-normal) ${lib.getExe iosBuild.drv} ;;
      missing) echo "SKIP ios-build: SDK missing (run: $setup_cmd; details: nix run .#ios-sdk-status)" ;;
      *)
        echo "FAIL ios-build: Darwin SDK is $state (see: nix run .#ios-sdk-status)" >&2
        exit 1
        ;;
    esac
  '';

  app = description: a: {
    type = "app";
    program = lib.getExe a.drv;
    meta = { inherit description; };
  };
in
{
  apps = {
    ios-sdk-status = app "Report the xtool Darwin SDK state and how to install it" sdkStatus;
    ios-sdk-setup = app "Build xtool's Darwin SDK from a downloaded Xcode .xip" sdkSetup;
    ios-codegen = app "Generate the iOS shell's Swift types, BoltFFI bindings and type schema" codegen;
    ios-build = app "Build the unsigned iOS .ipa and HabitsFFI.xcframework; needs the SDK" iosBuild;
    swift-linux-test = app "swift build + swift test of the iOS shell on Linux (real core over FFI)" swiftLinuxTest;
  };

  devShells.ios = pkgs.mkShell {
    packages = [
      xtool
      swift
      pkgs.swiftpm
      toolchain
      boltffi
      llvm # llvm-ar, llvm-nm, llvm-objdump for inspecting Mach-O output
      pkgs.lld
      # Device side: pairing/info (idevicepair, ideviceinfo) and the SideStore
      # installer. Both talk to the usbmuxd daemon, which on NixOS comes from
      # services.usbmuxd.enable (or programs.xtool.enable).
      pkgs.libimobiledevice
      pkgs.iloader
      sdkStatus.drv
      sdkSetup.drv
      codegen.drv
      iosBuild.drv
      swiftLinuxTest.drv
    ];
    # For hand-run `cargo build --target aarch64-apple-ios` once the SDK exists;
    # SDKROOT is left to the caller (ios-build sets it per invocation).
    CC_aarch64_apple_ios = "${clang}/bin/clang";
    AR_aarch64_apple_ios = "${llvm}/bin/llvm-ar";
    IPHONEOS_DEPLOYMENT_TARGET = deploymentTarget;
  };

  verify.t2 = t2.drv;
}
