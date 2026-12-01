# S3: iOS without a Mac

Spike report for PLAN.md §7. Written 2026-11-30 on NixOS x86_64 with nixpkgs `e713fda5` (flake.lock).
The decision it supports is [ADR 0003](../adr/0003-ios-on-linux.md); the user-facing install steps are in [install-ios.md](../install-ios.md).

**Bottom line.** Everything that can run without Apple's SDK runs:
- The Rust staticlib cross-compiles to `aarch64-apple-ios`.
- `swift build` and `swift test` call into Rust on Linux.
- The xtool project is laid out and parses.
- The scripts are wired and green, and T2 skips the iOS build cleanly.

The actual iOS compile waits on one user step: downloading the Xcode 27.1 `.xip` and running `nix run .#ios-sdk-setup -- ~/Downloads/Xcode_27.1.xip`.

| Step | Result |
|---|---|
| 1. xtool facts | Read from the xtool 1.24.0 source and the nixpkgs packaging (details below). |
| 2. `swift test` on Linux | **Works.** `nix run .#swift-linux-test`: 7/7 XCTest cases pass, calling Rust and bundled SQLite. |
| 3a. Pure-Rust staticlib for `aarch64-apple-ios`, no SDK | **Works.** |
| 3b. Same with `rusqlite` `bundled`, no SDK | **Fails as expected** (`xcrun` not found). |
| 3c. cc environment for when the SDK exists | **Designed and scripted.** The wiring was proven against stand-in headers; the real SDK is untested. |
| 3d. iOS headers without Xcode (zig and others) | **No.** Only macOS headers are available; that is a hack and was not adopted. |
| 4. Scaffold `shells/ios` | **Ready, not yet built for iOS.** xtool parses it and stops only at the missing SDK. |
| 5. `nix/ios.nix` | **Done.** `nix flake check` and `nix run .#verify` are green, with ios-build skipped. |
| 6. SideStore and install path | Researched. The VPN conflict with Tailscale is **confirmed**. See below. |

---

## 1. xtool facts

**Versions.**
- nixpkgs has `xtool` **1.24.0** (`pkgs/by-name/xt/xtool`), Swift and SwiftPM **6.4.2**, `xtoolBuildHook`, `xtool.sdk`, and a NixOS module `programs.xtool`.
  - The module enables `services.usbmuxd` and can link `xtool.sdk` into `~/.swiftpm`.
- Upstream is at 2.0.0-beta.2 (2026-11-25), which is not in nixpkgs.
- nixpkgs wraps xtool so that it builds its SDK toolset from nixpkgs' `lld`/`llvm` (`XTL_TOOLSET_TARBALL`) and OpenAppleMacros (`XTL_OAM_TARBALL`), instead of downloading binaries.

**What `xtool setup` needs.** It is `xtool auth` followed by `xtool sdk` (`Sources/XToolSupport/SetupCommand.swift`).
- **`auth`** asks for a login mode:
  - *API key*, which needs a paid account.
  - *Password*, which works with any Apple ID but uses private APIs, with anisette data from a third-party service.
  - Auth is only needed to **sign or install** with xtool.
- **`sdk`** does not download anything. If no SDK is installed, it prompts: "Please download Xcode from http://developer.apple.com/download/all/?q=Xcode and enter the path to the downloaded Xcode.xip".
- So the answer is **both, but they are separable.** Building an unsigned `.ipa` needs only `xtool sdk install <path-to-xip>` and no Apple ID in any tool.
  - The Apple ID login happens once, in a browser, to download the `.xip`.
  - `nix run .#ios-sdk-setup` wraps exactly that.
- Xcode version: xtool's Linux docs ask for **Xcode 27.1**, and nixpkgs' `xtool/sdk.nix` pins `darwin.xcode_27_1` to match Swift 6.4.2.
  - An SDK from a newer Xcode can carry `.swiftinterface` files that the older compiler can't read.
  - Issue #197 below is exactly such an SDK/compiler mismatch.

**Where the SDK goes.** The path is `$XDG_CONFIG_HOME/swiftpm/swift-sdks/darwin.artifactbundle`, or `~/.swiftpm/swift-sdks/darwin.artifactbundle` if `XDG_CONFIG_HOME` is unset (`Sources/PackLib/DarwinSDK.swift`). On this machine that is `~/.config/swiftpm/...`. The bundle contains:
- `Developer/Platforms/{iPhoneOS,iPhoneSimulator,MacOSX}.platform/Developer/SDKs/*.sdk`
- `swift-sdk.json` and `toolset-swb.json`
- `toolset/`: copies of nixpkgs' `ld64.lld`, `llvm-libtool-darwin` and `dsymutil`
- `darwin-sdk-version.txt`: a stamp of the xtool epoch plus the two override store paths

There are two flavors:
- **Normal** keeps a trimmed `Xcode.app` and rebuilds itself when the stamp changes (about 7 GB).
- **`--slim`** keeps only the SDKs and must be reinstalled from the `.xip` (about 3 GB).

The sizes are from the xtool 1.20.0 release notes.

**Referencing the impure path from scripts.** `nix/ios.nix` repeats xtool's lookup (`sdk_bundle`) and globs `iPhoneOS[0-9]*.sdk`. Its `sdk_state` reports `ok`, `missing`, `broken`, `stale-normal` or `stale-slim`:
- **Stale:** the stamp no longer names the current toolset and OAM store paths, which happens after nixpkgs bumps.
- **Broken:** the copied `ld64.lld` no longer runs, for example after a garbage collection removed its libraries. `ios-sdk-setup` adds a GC root for xtool (`~/.cache/habits-clone/ios/gcroots/xtool`) to prevent that.

**A hermetic alternative exists but was not chosen.** nixpkgs' `xtool.sdk` builds the SDK as a derivation from `darwin.xcode_27_1`, a `requireFile` of an *extracted* `Xcode.app` with a pinned recursive hash. It would make the iOS build a pure derivation via `xtoolBuildHook`, but has three costs:
- Unpacking with `xar` / `pbzx` / `cpio`.
- `nix-store --add-fixed --recursive` of the whole app.
- The risk that a local extraction doesn't reproduce nixpkgs' hash.

See ADR 0003.

**Feature support.** These come from `PackSchema.swift`, `Planner.swift`, `Packer.swift`, `DevCommand.swift` and the `Examples/`.

| Need | Support in 1.24.0 |
|---|---|
| Static library / binary target | `.binaryTarget` xcframeworks are handled: dynamic ones are embedded under `Frameworks/`, and static archives are linked but not embedded. A `.systemLibrary` module plus `linkerSettings: .unsafeFlags(["-L…"])` also works. xtool builds a generated package that depends on ours via `.package(path: "../..")`, and SwiftPM 6.4.2 still applies our `unsafeFlags` (shown on Linux: the `-L…/.rust/<triple>` flag reaches the link line). |
| App extension (WidgetKit) | Yes. `extensions:` in `xtool.yml` takes `product`, `bundleID`, `infoPath`, `entitlementsPath` and `resources`, and is packed as `PlugIns/<product>.appex` with entry point `_NSExtensionMain`. Upstream `Examples/DemoExtensions` is a widget. Open upstream issue #313 reports a widget extension that renders empty or crashes. |
| Entitlements / App Groups | `entitlementsPath` per product. `dev build` applies an **ad-hoc** signature only to embed them, so SideStore can read them. xtool's *own* free-account signing **drops App Groups in 1.24.0**: `AppGroupEntitlement` has `isFree: false` with "FIXME: Enable app groups on free accounts". 2.0.0-beta.2 has `isFree: true`. |
| Info.plist keys | `infoPath` is merged over the generated plist, and its keys win. URL scheme, `UIBackgroundModes`, `BGTaskSchedulerPermittedIdentifiers`: fine. Local notifications need no key. |
| App icon | `iconPath` takes a PNG only. It is copied to the bundle root and set as `CFBundleIconFile`. There are **no asset catalogs** on Linux, still missing in 2.0: "Asset catalogs, app intents, storyboards" not yet supported. |
| Unsigned .ipa | Yes: `xtool dev build --ipa [--configuration release]` writes `xtool/<Product>.ipa`. |
| Free Apple ID sign + install | Yes: password auth, then `xtool dev run`, `xtool install <ipa>` or `dev build --sign`. The bundle ID is rewritten to `XTL-<id>.<bundleID>` (`ProvisioningIdentifiers.swift`). Install goes over **usbmuxd**, so in practice USB on Linux; Wi-Fi would need netmuxd or usbmuxd2 (upstream #134). |
| Mac later | `xtool dev generate-xcode-project` writes an Xcode project from the same `Package.swift` + `xtool.yml`. |
| Macros | Issue #197 (`@Observable` fails) is still open. The reporter traced it to an SDK/compiler mismatch: iOS 26.2 SDK + Swift 6.2.4 works. We still use `ObservableObject`, as PLAN.md says. |

---

## 2. Swift on Linux (no SDK)

- **Toolchain:** nixpkgs `swift-6.4.2-RELEASE`, with SwiftPM 6.4.2 on the `swiftbuild` backend. Both XCTest and swift-testing are present.
- **Package:** `shells/ios/Package.swift` has these pieces:
  - **`CHabitsFFI`**: a `.systemLibrary` whose module map says `link "habits_spike"`.
  - **`HabitsCore`**: the Swift wrappers. Its `-L` points at `.rust/<rust-triple>/`, staged by the scripts.
  - **`HabitsCoreTests`**: the tests.
  - **The UI targets** are wrapped in `#if canImport(SwiftUI)` / `canImport(WidgetKit)`, so they compile to empty modules on Linux and the whole package builds.
- **Rust side:** `shells/ios/spike/rust-staticlib`, a standalone crate with an empty `[workspace]`. It is built for `x86_64-unknown-linux-gnu` with `--features sqlite`, which brings in `rusqlite` 0.43.0 `bundled`. Linking needs no extra system libraries; glibc ≥ 2.34 has pthread and dl in libc.

**Evidence** (`nix run .#swift-linux-test`, also step 1 of the T2 hook):
```
::: cargo build (staticlib, x86_64-unknown-linux-gnu, bundled SQLite)
Swift version 6.4.2 (swift-6.4.2-RELEASE)
::: swift build      Build complete!
::: swift test
Test Suite 'AppGroupTests' passed     Executed 3 tests, with 0 failures
Test Suite 'RustBridgeTests' passed   Executed 4 tests, with 0 failures
Test Suite 'All tests' passed         Executed 7 tests, with 0 failures
```
`RustBridgeTests` covers the following:
- `answer` (42) and wrapping `add`.
- `sqliteAnswer`, which runs `SELECT 40 + 2` in bundled SQLite.
- `greeting`, which marshals a C string.

`AppGroupTests` parses SideStore's `ALTAppGroups` key and the entitlements inside a `embedded.mobileprovision`-shaped blob.

**What this covers:** Foundation-only Swift, such as generated BoltFFI bindings, effect handlers and plist/profile parsing.
**What it can't cover:** SwiftUI, Combine (`ObservableObject` view models), WidgetKit and UIKit, none of which exist on Linux. That is one more reason for the thin-shell rule.

---

## 3. Rust cross-compile for iOS

**3a: pure Rust, no SDK. Works.**
```
nix develop -c cargo build --manifest-path shells/ios/spike/rust-staticlib/Cargo.toml \
  --target aarch64-apple-ios --release --target-dir ~/.cache/habits-clone/ios/target
→ Finished; libhabits_spike.a 6.4 MB; llvm-nm: T _habits_spike_{add,answer,greeting,sqlite_answer};
  LC_VERSION_MIN_IPHONEOS 10.0 (rustc default; scripts set IPHONEOS_DEPLOYMENT_TARGET=17.0)
```
rustc ships the target's `std`, and a staticlib is never linked, so no Apple linker or SDK is involved.

**3b: `rusqlite` `bundled`, no SDK. Fails as expected.**
```
cargo build ... --target aarch64-apple-ios --release --features sqlite
  CC_aarch64_apple_ios = None   CC = Some(gcc)   SDKROOT = None
  Detecting "ios" SDK path for iphoneos
  error occurred in cc-rs: failed to find tool "xcrun": No such file or directory (os error 2)
```

**3c: cc environment for when the SDK exists.** `ios-build` uses it per invocation, and `devShells.ios` exports everything except `SDKROOT`:

| Variable | Value |
|---|---|
| `CC_aarch64_apple_ios` | `${llvmPackages.clang-unwrapped}/bin/clang`, the **unwrapped** compiler (cc-wrapper adds glibc flags) |
| `AR_aarch64_apple_ios` | `${llvmPackages.llvm}/bin/llvm-ar` |
| `SDKROOT` | `<bundle>/Developer/Platforms/iPhoneOS.platform/Developer/SDKs/iPhoneOS27.1.sdk`, which also stops cc-rs from calling `xcrun` |
| `IPHONEOS_DEPLOYMENT_TARGET` | `17.0`, read by both rustc and cc-rs |
| `CFLAGS` | not needed. cc-rs adds `--target=arm64-apple-ios -miphoneos-version-min=17.0 -isysroot $SDKROOT` itself. |
| `BINDGEN_*` | not needed. `libsqlite3-sys` `bundled` ships pre-generated bindings (bindgen runs only with `buildtime_bindgen`), and BoltFFI doesn't use bindgen. |

The wiring was shown with a **stand-in** sysroot made from zig's Darwin headers (scratch only, not adopted). The same environment compiled `sqlite3.c` for iOS, and cc-rs recorded this invocation:
```
clang -O3 -fPIC --target=arm64-apple-ios -miphoneos-version-min=17.0 -isysroot <sdk> ... -DSQLITE_THREADSAFE=1 ...
```
A dry run of `ios-build` against a fake SDK bundle got through `cargo build` (bundled SQLite, iOS target). It then failed inside xtool on the fake bundle's missing `toolset-swb.json`, which is where a real SDK takes over.

**3d: iOS headers without Xcode.**
- `zig cc -target aarch64-ios` (zig 0.17.1) fails with `'stdio.h' file not found`. zig bundles *macOS* libc headers (`lib/libc/include/any-darwin-any`, `libc/darwin/libSystem.tbd`) and compiles `-target aarch64-macos` fine, but it has no iOS headers.
- Using macOS headers for iOS compiles mechanically, as 3c shows, but `TargetConditionals.h` and availability macros differ. That is a correctness hack, so it was **not adopted**.
- Every other route found (osxcross, cctools-port, theos SDKs) also extracts the SDK from Xcode. There is no legitimate source of iOS headers without the Xcode download.

**BoltFFI.** Checked in the source of `boltffi_cli` 0.32.1, the latest on crates.io; re-check at S2's pinned version.
- `pack apple` runs `lipo -create` (only when there are several slices per platform) and `xcodebuild -create-xcframework` (`src/pack/apple/xcframework.rs`). **It needs macOS.**
- `boltffi generate swift` and `generate header` are plain codegen.
- On Linux, the plan is codegen plus `cargo build --target aarch64-apple-ios` plus the same `.systemLibrary` + `-L` linking the spike uses. An xcframework (a directory plus `Info.plist`, with `llvm-lipo`) only matters for the Mac/simulator build.

---

## 4. Scaffold: `shells/ios`

```
Package.swift            products Habits (app), HabitsWidget (extension), HabitsCore (glue)
xtool.yml                bundleID com.idanreed.habits, product Habits, widget com.idanreed.habits.widget
Sources/CHabitsFFI/      module.modulemap + habits_spike.h (C ABI of the Rust staticlib)
Sources/HabitsCore/      RustBridge.swift, AppGroup.swift          (Linux-tested)
Sources/HabitsApp/       @main App, HelloView, HelloViewModel      (ObservableObject/@Published)
Sources/HabitsWidget/    read-only WidgetKit widget reading the App Group
Tests/HabitsCoreTests/   XCTest, run on Linux
Support/                 Habits-Info.plist (URL scheme com.idanreed.habits, fetch background
                         mode, BGTask id), HabitsWidget-Info.plist, *.entitlements
                         (group.com.idanreed.habits)
Resources/AppIcon.png    1024 px placeholder (xtool iconPath)
spike/rust-staticlib/    throwaway C-ABI crate standing in for crates/ffi
```

**The screen.** It shows "Hello from Rust: 42" with a detail line: the Rust greeting (`target ios, sqlite 3.x`), SQLite's answer, and the resolved App Group. On load it writes the greeting into the App Group's `UserDefaults` and reloads widgets, so the widget **proves App Groups and extensions work under free signing on the first install**.

**App Group IDs are rewritten by every free-account signer.** SideStore uses `group.com.idanreed.habits.<TEAMID>` and xtool 2.x uses `group.XTL-<id>.com.idanreed.habits`. `AppGroup.current` therefore resolves the real ID at run time, in this order:
1. The `ALTAppGroups` Info.plist key.
2. The entitlements in `embedded.mobileprovision`.
3. The requested ID.

**Not yet compiled for iOS.** The UI targets use Swift 5 language mode until their first real compile. Evidence of readiness:
- Linux builds the whole package.
- The plists parse with Linux Foundation, including `PropertyListDecoder`, which is what xtool uses for entitlements.
- xtool accepted `xtool.yml` in the fake-SDK dry run: it got to "Planning…" and wrote its BSP file.

**Mac later.** Two routes over the same files:
- An XcodeGen spec: app target over `Sources/HabitsApp`, extension over `Sources/HabitsWidget`, the local package product `HabitsCore`, and `Support/*`.
- `xtool dev generate-xcode-project`.

---

## 5. `nix/ios.nix`

**`devShells.ios`**:
- xtool 1.24.0.
- Swift 6.4.2: the wrapper `xtoolBuildHook` propagates, whose `clang` runs the unwrapped compiler for `-apple-` targets.
- swiftpm, the pinned Rust toolchain, llvm and lld.
- `libimobiledevice` and `iloader` 2.4.2.
- The four apps below.
- The cc variables from 3c.

jitterbugpair is **not in nixpkgs**; upstream has been archived since 2022 (see §6). `usbmuxd` must run as a system service: `services.usbmuxd.enable = true` or `programs.xtool.enable = true`. It is **not enabled on this machine yet**.

**Apps**

| App | What it does |
|---|---|
| `nix run .#ios-sdk-status` | Reports the SDK state and, when the SDK is missing, the exact download and setup steps. It also checks usbmuxd. Exits 0 only when the SDK is usable. |
| `nix run .#ios-sdk-setup -- [--slim] ~/Downloads/Xcode_27.1.xip` | Validates the `.xip` (xar magic and version in the name), adds the GC root, runs `xtool sdk install`, then prints the status. |
| `nix run .#ios-build` | Requires the SDK. Builds the Rust staticlib for `aarch64-apple-ios` with bundled SQLite, stages it, then runs `xtool dev build --ipa --configuration release </dev/null` and copies the result to `shells/ios/out/Habits.ipa` (gitignored). It then checks the payload: the app binary, `Info.plist` with the bundle ID, the icon, `PlugIns/HabitsWidget.appex`, and `LC_BUILD_VERSION`. |
| `nix run .#swift-linux-test` | The step 2 proof. |

**`verify.t2`** (`ios-verify-t2`) runs `swift-linux-test` first. Then it acts on the SDK state:
- **Usable:** runs `ios-build`.
- **Missing:** prints `SKIP ios-build: SDK missing (run: nix run .#ios-sdk-setup -- ~/Downloads/Xcode_27.1.xip; details: nix run .#ios-sdk-status)` and exits 0.
- **Broken or stale-slim:** fails.

**Evidence**
- `nix flake check` passes (exit 0). The only warning comes from crane, about the root workspace `Cargo.toml` having no package name.
- `nix run .#verify` passes:
  - `::: nix flake check`
  - `::: ios-verify-t2`: 7 Swift tests passed, then the SKIP line
  - `::: verify: all steps passed`

---

## 6. SideStore and the install path (late 2026)

The user steps are in [install-ios.md](../install-ios.md). A research subagent gathered these findings, with sources; any it could not verify are marked as such.

- **Installer from Linux:** [iloader](https://github.com/nab138/iloader) is SideStore's official installer ([docs](https://docs.sidestore.io/docs/installation/install)).
  - It needs usbmuxd, USB and an Apple ID, and it places the pairing files itself.
  - nixpkgs has 2.4.2. Upstream 2.4.3 (2026-11-29) fixes a login problem; on 2.4.2, use "Reset Anisette State" first.
  - Alternatives:
    - [Impactor](https://github.com/claration/Impactor), in nixpkgs as `impactor` 2.7.3.
    - Altcon, via a container.
    - AltServer-Linux, stale since 2022.
- **Pairing file:** Jitterbug / jitterbugpair has been [archived](https://github.com/osy/Jitterbug) since 2022 and isn't in nixpkgs. iOS 17+ wants an *rppairing* file from [idevice_pair](https://github.com/jkcoxson/idevice_pair) or iloader ([SideStore#1790](https://github.com/SideStore/SideStore/issues/1790)). **iloader replaces the jitterbugpair step from PLAN.md.**
- **Refresh VPN:** [LocalDevVPN](https://apps.apple.com/app/id6755608044) (App Store) has replaced WireGuard and StosVPN since SideStore 0.6.3. It must be on only while installing, updating or refreshing, and it needs Wi-Fi.
- **Tailscale conflict: confirmed.**
  - Tailscale: "iOS and Android enforce a limit of running only one VPN at a time" ([kb/1105](https://tailscale.com/kb/1105/other-vpns)).
  - Turning on another VPN disables Tailscale's On Demand until it is re-enabled ([kb/1291](https://tailscale.com/kb/1291/ios-vpn-on-demand)).
  - SideStore fails while another VPN is up ([#1474](https://github.com/SideStore/SideStore/issues/1474)), and SideStore can't switch VPNs itself ([#1484](https://github.com/SideStore/SideStore/issues/1484)).
  - **Mitigation:** a Shortcut that chains Tailscale Disconnect → LocalDevVPN Connect → SideStore "Refresh All Apps" → LocalDevVPN Disconnect → Tailscale Connect. Each action exists, but the chain is **unverified**.
  - Also possible: experimental [tailrpproxy](https://github.com/eseiker/tailrpproxy), which is unverified with Headscale. Or reinstall weekly over USB.
- **Free-account limits:** 3 active apps per device (SideStore is one), 10 App IDs per 7 days, 7-day expiry ([AltStore FAQ](https://faq.altstore.io/altstore-classic/app-ids)). No change found in 2025–26, though that absence is unverified.
- **App Groups and extensions under SideStore: supported, with ID rewriting.**
  - The app becomes `com.idanreed.habits.<TEAMID>`, and the group becomes `group.com.idanreed.habits.<TEAMID>`. Each extension costs one App ID, so Habits uses 2.
  - SideStore offers three choices for extensions: "Keep (register App ID for each)", "Keep (use main profile)" and "Remove".
  - Known issue [#1437](https://github.com/SideStore/SideStore/issues/1437): a widget couldn't read App Group defaults. It was closed, but its status is unclear. The scaffold's widget tests exactly this.
  - SideStore's develop branch stopped writing `ALTAppGroups` (2026-09-15), which is why `AppGroup` also reads the provisioning profile.
- **Apple sign-in churn (risk):**
  - SideStore 0.6.4 is marked "DO NOT USE", and 0.7.0-alpha fixed sign-in.
  - Since 2026-11-20, Apple rejects some client headers that third-party tools send ([#1745](https://github.com/SideStore/SideStore/issues/1745)).
  - Check the [releases](https://github.com/SideStore/SideStore/releases) right before installing.
- **xtool's own sign + install:**
  - Works with a free Apple ID (password mode) over USB.
  - 1.24.0 drops App Groups on free accounts (verified in source), and 2.0 betas keep one group.
  - Bundle and group IDs differ from SideStore's (`XTL-…`), so it would be a separate app with separate data.

---

## What's still unverified

1. **The iOS compile itself.** This covers:
   - `xtool dev build` of `shells/ios` with a real SDK.
   - The Swift UI code.
   - The Rust/SQLite C build against the real `iPhoneOS27.1.sdk`.
   - Whether `.systemLibrary` + `-L` links under Swift Build for `arm64-apple-ios`.
   - The SDK install time and disk figures (taken from xtool's notes; the timings are estimates).
2. **On the device:**
   - The app runs and shows "Hello from Rust: 42".
   - `CFBundleIconFile` shows the icon on current iOS.
   - The widget reads App Group data after SideStore signing.
   - `ALTAppGroups` vs. profile lookup.
3. **The Shortcuts automation** for VPN switching, and tailrpproxy with Headscale.
4. **`boltffi pack apple`** at S2's pinned version. Checked at 0.32.1 only.
