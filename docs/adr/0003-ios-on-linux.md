# ADR 0003: Build and install the iOS app from Linux

Status: accepted (2026-11-30, spike S3; implemented by M3-C3, see [docs/ios.md](../ios.md)). Evidence: [docs/spikes/s3-ios.md](../spikes/s3-ios.md).

## Context

- There is no Mac and no paid Apple developer account.
- The iPhone is the partner's daily driver.
- PLAN.md §7 asks for an unsigned `.ipa` built on NixOS and installed with SideStore under a free Apple ID.
- Apple's SDK headers and libraries ship only inside Xcode. Downloading Xcode needs an Apple ID, which only the user may use.

## Decision

1. **Build tool: xtool 1.24.0 from nixpkgs**, not the 2.0 betas.
   - The shell is one SwiftPM package (`shells/ios/Package.swift` + `xtool.yml`).
   - `xtool dev build --ipa` turns it into `Habits.ipa`.
   - Swift is nixpkgs 6.4.2, using the wrapper that `xtoolBuildHook` propagates, so `clang` targets Apple platforms unwrapped.
2. **SDK: xtool-managed and impure, built once from Xcode 27.1.**
   - The user downloads `Xcode_27.1.xip` in a browser and runs `nix run .#ios-sdk-setup -- ~/Downloads/Xcode_27.1.xip`, which wraps `xtool sdk install`.
   - The SDK lives at xtool's path (`$XDG_CONFIG_HOME/swiftpm/swift-sdks/darwin.artifactbundle`), and the scripts find it at run time.
   - Xcode 27.1 is the version nixpkgs pairs with Swift 6.4.2.
   - A GC root on xtool keeps the SDK's copied toolset binaries runnable.
3. **Rust links as a per-target staticlib.**
   - cargo builds it with `CC_aarch64_apple_ios` (unwrapped clang), `AR_aarch64_apple_ios` (llvm-ar), `SDKROOT=<iPhoneOS.sdk>` and `IPHONEOS_DEPLOYMENT_TARGET=17.0`.
   - It is staged in `shells/ios/.rust/<triple>/`.
   - Swift sees it through a `.systemLibrary` module (`link "…"`) plus `unsafeFlags(["-L…"])`, conditioned per platform.
   - With BoltFFI, Linux uses `boltffi generate swift`/`header`. `boltffi pack apple` needs `xcodebuild`, so the xcframework is produced on a Mac, or assembled by hand if a simulator slice is ever needed on Linux.
4. **Install: SideStore signs the unsigned `.ipa` on the device with a free Apple ID and refreshes it every 7 days.**
   - SideStore itself is installed from Linux with **iloader** (nixpkgs), over usbmuxd.
   - That replaces jitterbugpair, which is archived and not in nixpkgs.
5. **Verification on Linux.**
   - `nix run .#swift-linux-test` runs `swift build` + `swift test` of the Foundation-only glue (`HabitsCore`) against the Linux staticlib.
   - `nix run .#ios-build` is the compile gate whenever the SDK is present. The T2 hook prints `SKIP` when the SDK is missing.
   - UI correctness rests on the thin-shell rule plus a manual check on the phone each milestone.
6. **Shell constraints until a Mac exists.**
   - `ObservableObject`, not `@Observable`.
   - Swift 5 language mode for the UI targets until their first real compile.
   - A PNG icon via `iconPath`, with no asset catalogs.
   - Read-only widgets, with no App Intents.
   - The App Group is requested as `group.com.idanreed.habits` and resolved at run time (`HabitsKit`'s App Group resolver; see `docs/ios.md`), because free-account signers rewrite it.

## Fallbacks, in order

| If… | Then… |
|---|---|
| The SideStore refresh fights Tailscale (one VPN at a time) | Use an iOS Shortcut that swaps Tailscale ↔ LocalDevVPN around "Refresh All Apps". Failing that, try tailrpproxy on a tailnet node. Failing that, reinstall weekly over USB. |
| SideStore sign-in breaks (Apple server changes, as in Nov 2026) | Use a newer SideStore or iloader release, or Impactor (in nixpkgs), or **xtool's own install**: `xtool auth login` (password mode), then `xtool install shells/ios/out/Habits.ipa` over USB. xtool 1.24.0 drops App Groups on free accounts (2.0 keeps one), and its IDs are `XTL-…`, so this is a separate app with separate data and needs another App ID. |
| The xtool-managed SDK is a problem (staleness, garbage collection) | Switch to nixpkgs' hermetic `xtool.sdk`: add the extracted `Xcode.app` with `nix-store --add-fixed --recursive sha256` against nixpkgs' pinned hash, then build the app as a derivation with `xtoolBuildHook`. |
| `systemLibrary` + `-L` won't link under Swift Build for iOS | Hand-assemble a static-library `.xcframework` and use `.binaryTarget`, which xtool's Packer already supports for static archives. |
| xtool can't build the shell at all | Per PLAN.md §7: keep writing the shell against the contract, unbuilt, and record the blocker in `docs/status.md`. |
| A Mac arrives | Use an XcodeGen spec over the same `Sources/` and `Support/`, or `xtool dev generate-xcode-project`. Add simulator snapshot tests, interactive widgets, and `boltffi pack apple`. |
| xtool 2.0 goes stable in nixpkgs | Upgrade as a dedicated task. It brings App Groups on free accounts, xcodeproj support, and Swift Build integration. |

## Consequences

- **The one manual, Apple-gated step** is a single browser download plus one command. After that, `nix run .#verify` includes the iOS compile gate with no further sign-in.
- **The SDK is per-machine state outside the flake.** `ios-sdk-status` reports when it is missing, stale or broken. Normal-flavor SDKs rebuild themselves after nixpkgs bumps; slim ones need the `.xip` again.
- **Weekly upkeep on the phone.** There is a 7-day refresh with a VPN swap. With the widget, Habits uses 2 of the 10 App IDs per week, and 2 of the 3 active-app slots together with SideStore.
- **Untested on Linux:** UI code, widgets and notifications. Shells must stay logic-free.
