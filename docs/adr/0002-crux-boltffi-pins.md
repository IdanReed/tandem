# ADR 0002: Crux, BoltFFI and Android toolchain pins

Status: accepted (2026-11-30, spike S2). Evidence: `docs/spikes/s2-android.md`.

## Decision

Rust crates. Every crux, boltffi and facet crate is pinned with `=`, and `Cargo.lock` holds the rest.

| Crate | Pin | Why this version |
|---|---|---|
| `crux_core` | `=0.20.0` | Latest release (2026-08-07); 0.21 is unreleased. |
| `crux_macros` | `=0.10.1` | Released alongside crux_core 0.20.0. Pinned directly so the lock can't drift. |
| `facet` | `=0.46.5` | crux_core 0.20.0 pins it exactly. Any other `facet` in the tree produces a second `facet_core`. |
| `facet_generate` | `=0.19.1` | crux_core 0.20 asks for `^0.19`, and 0.19.1 is the newest 0.19. It is only built under the `codegen` feature. |
| `boltffi` (runtime) | `=0.29.3` | The version crux's workspace and every example pin at the `crux_core-v0.20.0` tag, so it is the tested pairing. crux_core doesn't depend on boltffi itself; our `CoreFfi` does. |
| `boltffi_cli` | 0.29.3 | `nix/boltffi.nix`. It must equal the runtime crate: the CLI generates JNI glue and Kotlin against that release's macro metadata. The `boltffi-version-pin` flake check compares it with `Cargo.lock`. |
| `rusqlite` | `0.43` (`bundled`) | Latest; the lock holds it at 0.43.0. |

Typegen is **facet only** (`facet_typegen`), with no serde-reflection, so the 0.21 removal of serde typegen doesn't affect us.

Android. "Current stable" as of 2026-11-30.

| Thing | Version | Source / reason |
|---|---|---|
| AGP | 9.5.3 | Google Maven. Built-in Kotlin, so there is no `kotlin-android` plugin. |
| Gradle | 9.9.2 | nixpkgs `gradle_9`. AGP 9.5 needs at least 9.6. There is no wrapper jar in the repo. |
| JDK | 21 | `pkgs.jdk21` via `JAVA_HOME`, which overrides gradle_9's default JDK 25. AGP needs at least 17. |
| Kotlin (KGP + Compose compiler) | 2.4.21 | Declaring the compose plugin at 2.4.21 aligns AGP's built-in KGP, which would otherwise be 2.2.10. |
| Compose BOM | 2026.11.01 | Compose 1.13, which **requires compileSdk ≥ 37.1**. |
| core-ktx / activity-compose / lifecycle | 1.19.1 / 1.13.0 / 2.11.1 | core 1.19 requires compileSdk ≥ 37. |
| compileSdk / targetSdk / minSdk | 37.2 / 37 / 28 | DSL: `compileSdk { version = release(37) { minorApiLevel = 2 } }`. |
| SDK platforms | android-37.2, android-37.0 | 37.0 is listed only because androidenv fetches system images per listed platform. |
| build-tools | 37.0.0 | AGP needs at least 36. Pinned in Gradle (`buildToolsVersion`) because the Nix SDK is read-only. Its aapt2 is the NixOS override. |
| NDK | 28.2.13676358 | AGP 9.5's default. Also in `crates/ffi/boltffi.toml` (`ndk_version`) and Gradle (`ndkVersion`). |
| Emulator / platform-tools | 37.3.10 / 37.0.3 | androidenv "latest" at the pinned nixpkgs. |
| System image | `android-37.0;google_apis;x86_64` | 37.1 and 37.2 ship only 16 KB-page (`ps16k`) images. |

Everything Android comes from `nixpkgs.androidenv` (unfree, license accepted in `flake.nix`). There's no new flake input.

## Consequences

- Bumping Crux or BoltFFI is a dedicated task. Change `Cargo.toml`, `nix/boltffi.nix` (version, `hash` and `cargoHash`) and this ADR together. `nix flake check` fails if the CLI and the crate disagree.
- Bumping the nixpkgs lock can move the emulator, platform-tools and cmdline-tools ("latest"). Platforms, build-tools, NDK and the image are pinned in `nix/android.nix`.
- Shell-visible types come from `cargo run -p habits-ffi --features codegen --bin codegen -- <kotlin|swift> <dir>`, and Kotlin/Swift bindings from `boltffi pack <android|apple>` run in `crates/ffi`.

## Upgrade notes for Crux 0.21

As of 2026-11-30, master has a 0.21.0 changelog section dated 2026-09-06, but crates.io's latest is still 0.20.0.

1. **serde typegen is removed.** No impact: we only use `facet_typegen`.
2. **`facet_generate` 0.22.5** is required, while `facet` stays `=0.46.5` on master. Bump the `=0.19.1` pin in `crates/ffi/Cargo.toml`.
3. **BoltFFI moves to `=0.32.1`** in every master example. Bump the crate and `nix/boltffi.nix` together, and expect regenerated Kotlin and JNI glue.
4. **Typegen emits a shell-side `Core` and a typed `EffectHandler`.** It can also bridge that `Core` to BoltFFI's bindings itself. That replaces our hand-written `shells/android/.../core/Core.kt` plumbing, leaving the UI and the effect handlers. Check that the generated `Core` fits our EffectRouter model, where every effect arrives via the `CruxShell.process_effects` callback, possibly off the UI thread, and `update`/`resolve` return nothing. If it doesn't, `CoreFfi`'s signatures change to match what the generator expects.
5. **`TypeRegistry::register_effect`** and operation kinds (`Operation::KIND`, `#[derive(Operation)]`) are new. They probably replace the manual `Effect::register_types` call in `crates/ffi/src/bin/codegen.rs`.
6. **Request ids become structured.** The wire shape of `EffectId` (a transparent `u32` today) may change. The `WireFormatTest` (Kotlin) and `wire_format_fixtures` (Rust) tests pin today's bytes and will flag it.
7. **Swift 6 (#670):** the generated `EffectDispatcher` arrives with 0.21 and doesn't compile in Swift 6 mode. Build generated Swift in Swift 5 mode.
8. Recheck #577, #441 and #484 (see the spike report) against the release notes.
