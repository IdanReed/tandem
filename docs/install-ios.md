# Installing Tandem on an iPhone from Linux (draft)

Status: **draft from spike S3 (2026-11-30). Not yet run end to end.** Steps marked *(unverified)* come from documentation or reports, not from a run of our own. Background is in [docs/spikes/s3-ios.md](spikes/s3-ios.md) and [ADR 0003](adr/0003-ios-on-linux.md).

**What you need:**
- The NixOS machine with this repo.
- The iPhone and a USB cable.
- An Apple ID to sign with. A free one works. A secondary Apple ID is a good idea, because these tools use Apple's private sign-in APIs.
- Wi-Fi on the phone.

## 0. Before you start: check the current state of SideStore

Apple's sign-in changes broke third-party sideloading tools several times in 2026: SideStore 0.6.4 is marked "DO NOT USE", and there were server changes on 2026-11-20. Before installing, read the latest [SideStore releases](https://github.com/SideStore/SideStore/releases) and [iloader releases](https://github.com/nab138/iloader/releases).

## 1. On Linux, once

1. **Let Linux talk to the phone over USB.** Add this to your NixOS configuration and run `nixos-rebuild switch`:
   ```nix
   services.usbmuxd.enable = true;   # or: programs.xtool.enable = true;
   ```
2. **Build the iOS SDK.** Run `nix run .#ios-sdk-status`, which prints these steps:
   1. In a browser, sign in at developer.apple.com and download **Xcode 27.1** (`Xcode_27.1.xip`, roughly 5 GB): <https://developer.apple.com/download/all/?q=Xcode%2027.1>. It must be exactly 27.1.
   2. Then run:
      ```sh
      nix run .#ios-sdk-setup -- ~/Downloads/Xcode_27.1.xip
      ```
      It runs unattended. It needs about 25 GB free while it runs and keeps about 7 GB (about 3 GB with `--slim`). Expect 10–30 minutes *(estimate)*.
3. **Build the app:**
   ```sh
   nix run .#ios-build      # → shells/ios/out/Tandem.ipa (unsigned)
   ```

## 2. Install SideStore on the iPhone, once

1. Install **LocalDevVPN** from the App Store. SideStore uses it to talk to itself when installing and refreshing apps.
2. Plug the iPhone into the Linux machine, unlock it, and tap **Trust** when asked.
   - To check the connection: `nix develop .#ios -c ideviceinfo -k DeviceName`.
3. Run **iloader**, SideStore's official installer, which is in our iOS shell:
   ```sh
   nix develop .#ios -c iloader
   ```
   1. Sign in with the Apple ID. If sign-in fails, use **Reset Anisette State** and try again; nixpkgs ships iloader 2.4.2, and 2.4.3 fixes this.
   2. Select the iPhone.
   3. Choose **Install SideStore (Stable)**.

   iloader also writes the pairing file SideStore needs. This replaces PLAN.md's `jitterbugpair` step, because Jitterbug is archived.
4. On the iPhone, go to **Settings → General → VPN & Device Management**, and trust the developer profile for that Apple ID.
5. Turn on **Developer Mode**:
   1. Go to **Settings → Privacy & Security → Developer Mode**, turn it on, and tap **Restart**.
   2. After the restart, tap **Enable** and enter the passcode.

   The toggle only appears after a developer-signed app such as SideStore is installed *(unverified)*.
6. Open **LocalDevVPN** and connect. Open **SideStore** and sign in with the **same Apple ID**. In **My Apps**, tap the **7 DAYS** badge to refresh once.

## 3. Install Tandem

1. **Put `Tandem.ipa` in the phone's Files app.** For example, serve it from Linux and download it in Safari:
   ```sh
   nix shell nixpkgs#python3 -c python3 -m http.server 8000 --directory shells/ios/out
   # on the iPhone, in Safari: http://<linux-host>:8000/Tandem.ipa → Download
   ```
   Close the server afterwards. Your NixOS firewall may need port 8000 open temporarily.
2. **Swap VPNs.** Only one VPN can be active on iOS. Turn **Tailscale off**, then connect **LocalDevVPN**.
3. In SideStore, go to **My Apps → +** and pick `Tandem.ipa`. When asked about app extensions, choose **Keep app extensions (register App ID for each extension)**. Tandem then uses 2 App IDs: the app and its widget.
4. Disconnect LocalDevVPN and turn **Tailscale** back on. Tailscale's On Demand setting may need re-enabling in the Tailscale app.
5. **Check the install:**
   - Tandem opens on the habit list, or the intro on first launch. Create a habit and tick today.
   - Add a **Tandem** widget to the home screen and pick the habit. It should show today's state. If it stays empty after you tick the habit in the app, App Groups aren't working under this signing setup; please report that back (see `docs/ios.md`).
   - Sign in (Settings → Account). Sync needs Tailscale connected.

## 4. Every 7 days: refresh

Free-account apps stop opening after 7 days unless refreshed. Refreshing keeps the app's data.

1. Turn Tailscale off and connect LocalDevVPN.
2. In SideStore, tap **Refresh All**.
3. Disconnect LocalDevVPN and turn Tailscale back on.

**To make it one tap** *(unverified chain)*, build an iOS Shortcut with these actions in order:
1. Tailscale *Disconnect*
2. LocalDevVPN *Connect*
3. SideStore *Refresh All Apps*
4. LocalDevVPN *Disconnect*
5. Tailscale *Connect*

You can also run it as a weekly personal automation.

**Updating Tandem:** build a new `.ipa` and install it over the old one the same way. A reinstall with the same bundle ID reuses its App IDs and keeps the data.

## Limits of a free Apple ID

- **3 active sideloaded apps per device, SideStore included.** Tandem plus SideStore uses 2.
- **10 App IDs per rolling 7 days.** Tandem needs 2 for a fresh install.
- **The signature expires after 7 days**, hence the refresh in step 4.

## Fallback: install from Linux with xtool, without SideStore

Use this if SideStore can't sign in, or as a weekly USB reinstall. Connect the phone by USB, then run:
```sh
nix develop .#ios -c xtool auth login     # "Password" mode; any Apple ID
nix develop .#ios -c xtool install shells/ios/out/Tandem.ipa
```
Caveats:
- xtool 1.24.0, the nixpkgs version, **drops App Groups** for free accounts, so the widget can't see app data. xtool 2.0 fixes this.
- It installs under a different bundle ID (`XTL-<id>.com.idanreed.tandem`): a separate app with separate data, and more App IDs.
- It still expires after 7 days.
