# Spike S2: Crux 0.20 + BoltFFI 0.29.3 → Android, on NixOS

Status: **done**. T1, T2 and T3 are green on x86_64 NixOS (16 cores, KVM). Pins and the 0.21 upgrade notes are in `docs/adr/0002-crux-boltffi-pins.md`.

## What was built

```
Compose UI ──Event (bincode)──▶ CoreFfi.update ─┐  (BoltFFI / JNI, libhabits_ffi.so)
     ▲                                          ▼
     │                      EffectRouter<Habits> (crux_core 0.20)
     │                        ├─ Store(Get/Put) ─▶ StoreHandler worker thread ─▶ rusqlite (bundled)
     │                        │                         └─ resolve via ResolveSink ─┐
     │                        └─ Render ─▶ Serialized lane ─▶ CruxShell.process_effects(bytes)
     └── Core.kt: post to main thread, view = ViewModel.bincodeDeserialize(ffi.view()) ◀┘
```

- **`crates/core` (`habits-core`)** holds the Crux `App`.
  - Model `{count, loaded}`.
  - Events: `Start` (sent by the shell once), `Increment`, `Decrement`, `Reset`, plus the internal `Loaded(StoreResult)`.
  - A custom `Store` effect: `Get{key}` and `Put{key, value}` returning `Value{value}`, `Written` or `Error{message}`.
  - `Start` issues a `Get`, and every change does `render().and(put)`.
  - Edits that arrive before `Loaded` are dropped, so a late load can't clobber a fresh edit and vice versa.
  - 11 unit tests drive `update` and assert effects and view, using the macro-generated `expect_*` and `resolve_*` helpers.
- **`crates/ffi` (`habits-ffi`)**:
  - `CoreFfi` (BoltFFI-exported) wraps `EffectRouter`. `Store` goes to `store::StoreHandler`, a single worker thread that owns the `rusqlite::Connection` (WAL, `kv` table, FIFO). Everything else goes through the `Serialized` lane to the shell callback.
  - Dropping `CoreFfi` (Kotlin: `close()`) closes the queue, **flushes queued writes and joins the worker**, so a new core on the same file can never race an old write.
  - The `codegen` bin registers the **FFI-level** `Effect` (Render only), so `Store` gets no foreign type.
  - 2 store unit tests and 6 host integration tests drive the real FFI surface (bincode in, callbacks out) against temp SQLite files, including the wire-format fixtures shared with Kotlin.
- **`shells/android`**: AGP 9.5.3, Kotlin 2.4.21 and Compose BOM 2026.11.01, with a version catalog and no gradlew.
  - The `:shared` module holds generated code only: BoltFFI Kotlin, facet types and `jniLibs`.
  - The `:app` module has one Compose screen and a hand-written `Core` (an `AndroidViewModel`).
  - JVM test `WireFormatTest` has 3 tests.
  - Instrumented test `PersistenceTest`:
    1. Launch, tap + twice, see "2".
    2. `recreate()` and see "2".
    3. Close; relaunch (a **new Rust core**, so the count can only come from SQLite) and see "2".
    4. Tap − and Reset, then relaunch and see "0".
  - I confirmed the test fails if persistence is broken, using a per-instance DB name.
- **Nix**:
  - `nix/boltffi.nix` packages the BoltFFI CLI.
  - `nix/android.nix` provides the androidenv SDK, `devShells.android`, the apps `android-build`, `android-emulator` and `android-test-e2e`, `verify.t2`/`t3`, and two checks: `boltffi-cli` and `boltffi-version-pin`.

## Commands

```sh
nix develop .#android               # cargo, boltffi, cargo-ndk, gradle (+aapt2 fix), JDK 21, SDK/NDK, adb, emulator
nix run .#android-build             # boltffi pack android → codegen kotlin → gradle assembleDebug
nix run .#android-emulator          # headless boot of AVD habits-api37_0 as emulator-5580; `-- stop` to stop
nix run .#android-test-e2e          # build, boot if not up, connectedDebugAndroidTest, stop only if it booted
nix flake check -L                  # T1 (adds boltffi-cli, boltffi-version-pin)
nix run .#verify                    # T2 = T1 + android-verify-t2 (testDebugUnitTest + assembleDebug)
nix run .#verify-e2e                # T3 = android-test-e2e
```

What `android-build` runs, step by step (also in `nix develop .#android`):

```sh
(cd crates/ffi && boltffi pack android)      # → shells/android/generated/{kotlin,include,jniLibs}
cargo run -p habits-ffi --features codegen --bin codegen -- kotlin shells/android/generated/types
rm shells/android/generated/types/build.gradle.kts
(cd shells/android && gradle --no-daemon assembleDebug)
```

State lives under `~/.cache/habits-clone/`: `gradle/` (GRADLE_USER_HOME), `android/` (ANDROID_USER_HOME), `avd/`, and `emulator-5580.log`. `HABITS_EMULATOR_PORT` and `HABITS_EMULATOR_BOOT_TIMEOUT` override the defaults.

## Rough timings (this host, warm network)

| Step | Time |
|---|---|
| `boltffi_cli` build (once, then cached) | ≈3 min |
| Android SDK realisation (once; 10.8 GiB closure, from Google's servers) | ≈4 min |
| `boltffi pack android`, cold, 2 ABIs, debug | 26 s (≈5 s warm) |
| First Gradle `assembleDebug` incl. dependency download | ≈1 min; then 10–15 s |
| Emulator cold boot (`google_apis` 37.0, swiftshader, KVM) | 12–18 s |
| `connectedDebugAndroidTest` (test itself: 1.8 s) | 11–15 s |
| `nix flake check -L` with warm deps | ≈1 min |
| `nix run .#verify` warm | ≈20 s |
| `nix run .#verify-e2e` incl. cold emulator boot and shutdown | ≈30 s |

Debug `.so` is ≈27 MB per ABI (unstripped), and the debug APK is 40 MB. Use `boltffi pack android --release` for real builds.

## Gotchas (all handled in the repo)

1. **Crux 0.20 generates no shell-side `Core`/`EffectHandler`.** That is master/0.21-only. Shells hand-write the bridge, as `examples/counter-routing` does at the 0.20 tag. Ours is about 50 lines (`Core.kt`).
2. **With `EffectRouter`, every effect arrives through the `CruxShell.process_effects` callback**, asynchronously and possibly on the Rust worker thread. `update` and `resolve` return nothing. Shells must hop to the UI thread (`Handler(mainLooper).post`).
3. **`#[effect(facet_typegen)]` expands to `#[cfg(feature = "facet_typegen")]` in the calling crate.** Every crate that uses the macro needs its own `facet_typegen` feature forwarding to `crux_core/facet_typegen`.
4. **Register the FFI-level effect enum for typegen**, not the app's. Otherwise Rust-handled effects (`Store`) leak into shell types, and Kotlin's exhaustive `when` has to handle them. Internal events are `#[serde(skip)] #[facet(skip)]` and come last.
5. **`boltffi pack android` does the NDK cross-build itself**:
   - It runs cargo with the NDK clang as linker and CC per target, compiles its generated `jni_glue.c`, and links it with our staticlib into `lib<crate>.so`.
   - So `cargo-ndk` isn't used. It's in the devshell, but a plain cargo-ndk `.so` would lack the JNI glue.
   - It reads `./boltffi.toml` from the cwd only, and writes `target/boltffi/` relative to the cwd. Hence `crates/ffi/.gitignore`.
   - Restrict `architectures = ["arm64", "x86_64"]`; the default is all four ABIs, and our toolchain only has two.
6. **BoltFFI parses source without evaluating `#[cfg]`.** FFI signatures must be cfg-independent (upstream's note).
7. **facet typegen writes a standalone `build.gradle.kts` next to the Kotlin sources.** Inside a source dir, kotlinc tries to compile it and fails, so the build deletes it.
8. **AGP 9 has built-in Kotlin.** Don't apply `org.jetbrains.kotlin.android`. Declaring `org.jetbrains.kotlin.plugin.compose` at 2.4.21 is what moves KGP off AGP's bundled 2.2.10. Extra Kotlin dirs go in `android.sourceSets.main.kotlin.directories`.
9. **Compose 1.13 needs compileSdk ≥ 37.1.** androidenv names the platform `37.2`, and the AGP DSL is `release(37) { minorApiLevel = 2 }`. API 37.1/37.2 system images are 16 KB-page only, so the emulator uses 37.0. androidenv ties images to `platformVersions`, so 37.0 is listed too.
10. **The Nix SDK is read-only.** AGP can't download build-tools or the NDK, so pin `buildToolsVersion` and `ndkVersion` in both modules to exactly what `nix/android.nix` ships.
11. **aapt2 on NixOS:**
    - The `gradle` in the devshell and scripts is a wrapper adding `-Pandroid.aapt2FromMavenOverride=<sdk>/build-tools/37.0.0/aapt2`.
    - AGP 9.5 prints a harmless "option … is experimental" warning for it. Don't suppress it with `android.sync.suppressAgpWarnings`; that hides every unsupported-option warning.
12. **JDK:** nixpkgs `gradle_9` defaults to JDK 25. `JAVA_HOME` (JDK 21) wins because its wrapper uses `--set-default`.
13. **Emulator lifecycle:**
    - The `emulator` launcher `exec`s into `qemu-system-x86_64-headless`. Track it by `pgrep -f "-avd <name> -port <port> "`, not `$!`.
    - `adb emu kill` is asynchronous, so `stop` waits for qemu to exit.
    - The AVD is hand-written (`config.ini`), with no avdmanager or JDK. It is rebuilt when the SDK store path changes.
14. **adb server:** the scripts start the Nix SDK's adb server (5037). A different system adb version would restart it.
15. **AGP runs connected tests on every attached device.** The e2e script sets `ANDROID_SERIAL=emulator-5580`, and the fixed port 5580 avoids a developer's own emulator on 5554.
16. **`compose.ui.test.junit4.createEmptyComposeRule` is deprecated in Compose 1.13.** Use the `…junit4.v2` one (StandardTestDispatcher).
17. **`EffectRouter::new(core, builder)`:** the builder is `FnOnce` with no `'static` bound, so it can hand a route-built object (our `Arc<StoreHandler>`) back out through a captured `&mut`.

## Known Crux issues: what this spike found

- **#577, executor can evict a live task (open).** `run_task` reads `woken` and `Arc::strong_count(waker)` non-atomically. A wake landing in between makes a pending task look abandoned, and it gets dropped.
  - Our only cross-thread resolver is the store worker. A `Store` request reaches the worker only *after* `process()` has returned it, so it can't race the poll that created it.
  - A single-await task is re-polled only after its own resolve, so the window isn't reachable here. No hang showed up across the host tests, which include 10 sequential core lifecycles, or the e2e runs.
  - It **becomes reachable** if a task awaits several things concurrently (`join_all`/`select` inside `Command::new`, or a task awaiting a Store reply and another request at once) and gets re-polled while the store worker resolves one of them.
  - **M2:** keep Store-awaiting tasks single-await (chain with `.then_request`/events instead of `join`). If concurrency is needed, either resolve Rust-handled effects on one core thread, or carry the issue's `Arc::try_unwrap` fix via `[patch]` until upstream merges it.
- **#441, CommandContext doesn't wake a pending Command stream (open).** We use no streams and never pass a `CommandContext` between commands. M2/M3 should keep it that way: plain requests, no `stream_from_shell`, and no contexts carried in events.
- **#484, bridge registry leaks Never/Many requests.** I read the 0.20 source. `ResolveRegistry::register` no longer stores fire-and-forget (`Never`) requests such as Render. That registry is shared by `Bridge` and the `Serialized` lane we use. Stream (`Many`) requests still leak, which is one more reason to avoid shell streams. Rust-handled `Store` requests never enter a registry.
- **#670, Swift 6 codegen.** It doesn't apply to 0.20, which generates no `EffectDispatcher`. It arrives with 0.21's generated shell API. The iOS track should compile generated Swift in Swift 5 mode either way.

## Copy for M2/M3

- The split: `habits-core` is pure Crux, `habits-ffi` holds the FFI, the router and the Rust handlers, and the shells render plus perform effects. Register only the FFI-level effect for typegen.
- The store worker pattern: a single owner thread, FIFO, `ResolveSink`, and flush+join on drop. `crates/store` replaces `SqliteStore`; keep `StoreHandler`.
- The Kotlin `Core` (post to main, re-read `view()` on Render, `close()` in `onCleared`), and its tests: Crux-style `update` tests, host FFI tests against temp DBs, paired Rust/Kotlin wire fixtures, and the instrumented relaunch test.
- `nix/android.nix` scripts and the `boltffi-version-pin` check. The iOS track can `import ./boltffi.nix ctx` and add `[targets.apple]` to `crates/ffi/boltffi.toml`.

## Avoid

- Effects that the shell never handles appearing in shell types (gotcha 4).
- Blocking in `process_effects`. Closing the core joins the store worker, which may still route a Render to the shell during the flush.
- SQLite or other I/O on the UI thread. Keep Rust handlers on workers.
- Streams and concurrent awaits on Rust-resolved effects until #577 and #441 are fixed.
- Committing generated code: `shells/android/generated/` is ignored and rebuilt by every script.

## Open questions

- Panic behaviour across BoltFFI: `boltffi_core` has `catch_ffi_panic`, but I didn't check what Kotlin sees when `update` gets undecodable bytes. Our `CoreFfi` methods `expect()` on shell bugs.
- Release builds and signing (`boltffi pack android --release`, R8) are not exercised.
- Hermetic Gradle (`gradle.fetchDeps`) is still a later nicety. Gradle downloads into `~/.cache/habits-clone/gradle`.
