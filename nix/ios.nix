# Track: ios (M0 spike S3). Builds the SwiftUI shell on Linux with xtool.
# Pipeline and fallbacks: docs/adr/0003-ios-on-linux.md; evidence: docs/spikes/s3-ios.md.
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
}:
let
  inherit (pkgs) xtool;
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
    cache="''${XDG_CACHE_HOME:-$HOME/.cache}/habits-clone/ios"
    setup_cmd="nix run .#ios-sdk-setup -- ~/Downloads/$xip_name"

    repo_root() {
      git rev-parse --show-toplevel 2>/dev/null || {
        echo "error: run this from inside the uhabits-clone checkout" >&2
        return 1
      }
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

  # Linux proof for PLAN.md §7: Swift -> C module -> Rust staticlib (with bundled
  # SQLite), built and tested with nixpkgs Swift. No Darwin SDK involved.
  swiftLinuxTest = mkApp "swift-linux-test" [ toolchain swift pkgs.swiftpm pkgs.stdenv.cc ] ''
    ${helpers}
    root=$(repo_root)
    shell="$root/shells/ios"
    triple=x86_64-unknown-linux-gnu

    echo "::: cargo build (staticlib, $triple, bundled SQLite)"
    cargo build --manifest-path "$shell/spike/rust-staticlib/Cargo.toml" \
      --release --features sqlite --target "$triple" --target-dir "$cache/target"
    mkdir -p "$shell/.rust/$triple"
    cp "$cache/target/$triple/release/libhabits_spike.a" "$shell/.rust/$triple/"

    swift --version 2>&1 | head -n 1
    echo "::: swift build"
    swift build --package-path "$shell" --scratch-path "$cache/swiftpm-linux"
    echo "::: swift test"
    swift test --package-path "$shell" --scratch-path "$cache/swiftpm-linux"
  '';

  # Needs the SDK. Produces shells/ios/out/Habits.ipa, unsigned (xtool applies
  # an ad-hoc signature only to embed the entitlements SideStore reads).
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
        root=$(repo_root)
        shell="$root/shells/ios"
        triple=aarch64-apple-ios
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
        sdkroot=$(iphoneos_sdk "$bundle")

        # cc-rs adds --target=arm64-apple-ios -miphoneos-version-min -isysroot
        # "$SDKROOT" itself; it only needs the compiler, archiver and SDK path.
        echo "::: cargo build (staticlib, $triple, bundled SQLite, SDK $(basename "$sdkroot"))"
        CC_aarch64_apple_ios=${clang}/bin/clang \
          AR_aarch64_apple_ios=${llvm}/bin/llvm-ar \
          SDKROOT="$sdkroot" \
          IPHONEOS_DEPLOYMENT_TARGET=${deploymentTarget} \
          cargo build --manifest-path "$shell/spike/rust-staticlib/Cargo.toml" \
          --release --features sqlite --target "$triple" --target-dir "$cache/target"
        mkdir -p "$shell/.rust/$triple"
        cp "$cache/target/$triple/release/libhabits_spike.a" "$shell/.rust/$triple/"

        echo "::: xtool dev build --ipa"
        # stdin from /dev/null: if xtool wants to prompt (e.g. for an SDK), fail
        # instead of hanging.
        (cd "$shell" && xtool dev build --ipa --configuration release </dev/null)

        ipa="$shell/out/Habits.ipa"
        mkdir -p "$shell/out"
        cp "$shell/xtool/Habits.ipa" "$ipa"

        echo "::: checking $ipa"
        listing=$(unzip -Z1 "$ipa")
        for f in Payload/Habits.app/Habits Payload/Habits.app/Info.plist Payload/Habits.app/AppIcon.png \
          Payload/Habits.app/PlugIns/HabitsWidget.appex/HabitsWidget \
          Payload/Habits.app/PlugIns/HabitsWidget.appex/Info.plist; do
          if ! grep -qxF "$f" <<<"$listing"; then
            echo "error: $f missing from Habits.ipa" >&2
            exit 1
          fi
        done
        info=$(unzip -p "$ipa" Payload/Habits.app/Info.plist)
        grep -qF "<string>com.idanreed.habits</string>" <<<"$info"
        exe="$cache/Habits.bin"
        unzip -p "$ipa" Payload/Habits.app/Habits >"$exe"
        llvm-objdump --macho --private-headers "$exe" | grep -A4 LC_BUILD_VERSION | grep -E 'platform|minos' ||
          echo "warning: no LC_BUILD_VERSION in the app executable" >&2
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
    ios-build = app "Build the unsigned iOS .ipa (Rust staticlib + xtool); needs the SDK" iosBuild;
    swift-linux-test = app "swift build + swift test of the iOS shell's glue on Linux" swiftLinuxTest;
  };

  devShells.ios = pkgs.mkShell {
    packages = [
      xtool
      swift
      pkgs.swiftpm
      toolchain
      llvm # llvm-ar, llvm-nm, llvm-objdump for inspecting Mach-O output
      pkgs.lld
      # Device side: pairing/info (idevicepair, ideviceinfo) and the SideStore
      # installer. Both talk to the usbmuxd daemon, which on NixOS comes from
      # services.usbmuxd.enable (or programs.xtool.enable).
      pkgs.libimobiledevice
      pkgs.iloader
      sdkStatus.drv
      sdkSetup.drv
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
