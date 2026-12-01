# Mac setup (when one is available)

This unlocks what Linux can't do: compiling and running the SwiftUI app in the Simulator, XCUITest/snapshot tests, interactive widgets (App Intents), and `boltffi pack apple`. Until then, see [ios.md](ios.md) for what's verified on Linux.

## One-time setup (you)
1. **Install Xcode 27.1** from the App Store or developer.apple.com, open it once to accept the licence, then run `sudo xcode-select -s /Applications/Xcode.app`.
2. **Install Nix** with the Determinate or official installer, then **nix-darwin** with flakes enabled.
3. **SSH from the Linux box.** Enable Remote Login and add the Linux key to `~/.ssh/authorized_keys`. On Linux, add a host alias:
   ```
   Host mac
     HostName <mac ip or tailnet name>
     User <you>
   ```
   Join the Mac to Headscale, so the alias also works off the LAN.
4. **Remote builder (optional).** Use it for `aarch64-darwin` derivations. On the Linux box:
   - set `nix.buildMachines = [{ hostName = "mac"; system = "aarch64-darwin"; protocol = "ssh-ng"; maxJobs = 4; }];`
   - set `nix.distributedBuilds = true;`
   - add the Linux user to the Mac's `trusted-users`.
5. Tell the orchestrator the alias. It records it in `docs/status.md` and enables the Mac steps below.

## What the orchestrator then adds
- **`nix run .#ios-mac-build`:** rsync the repo to the Mac, run `nix run .#ios-codegen` there, then do a real `boltffi pack apple`. That replaces the hand-assembled xcframework.
- **The Xcode project:** an XcodeGen spec over the existing `shells/ios/Sources/*` and `Support/*` (no source moves; see [ADR 0003](adr/0003-ios-on-linux.md)), or `xtool dev generate-xcode-project`.
- **`nix run .#ios-sim-test`:**
  - `xcodebuild test` on an iPhone simulator, covering unit tests plus XCUITest flows that mirror the Android instrumented suite;
  - snapshot tests rendering `fixtures/viewmodels/*.json`, compared against goldens in the same way as Roborazzi.
- **A T5 "ios" column:** Simulator screenshots of the parity dataset (`fixtures/parity/parity.db`), added to `nix run .#parity-report`.
- **Interactive widgets:** App Intents toggles, replacing today's read-only widgets.
- **First-build triage:** expect a round of SwiftUI type fixes. The SwiftUI code has only been syntax-checked so far. The likely risks are listed in [ios.md](ios.md).

## Distribution
It doesn't change: the app is still sideloaded with SideStore under a free Apple ID ([install-ios.md](install-ios.md)). A Mac only adds a faster loop (Simulator, and direct install from Xcode over USB with a free Apple ID).
