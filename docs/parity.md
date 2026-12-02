# Visual parity (T5)

T5 checks that our app *looks* like upstream Loop Habit Tracker. It works like this:

1. The pinned upstream app (`uhabits-upstream` @ `82c1ff28`) is built from source.
2. It runs on a headless emulator, with a fixed dataset, date, locale and screen state.
3. Every screen and detail card is screenshotted.
4. In M3 our Compose app is captured the same way, through the same screen ids.
5. A reviewer agent compares the pairs (`tools/parity/compare.md`).

| Piece | Path | What it is |
|---|---|---|
| Nix | `nix/parity.nix` | The apps below, `packages.parity-build-sdk`, and `checks.parity-contract` (T1). |
| Dataset | `crates/parity-data`, `fixtures/parity/` | A Rust generator (`habits_domain::testing` fixtures + `habits_io::export_loop_db`) that writes `parity.db` and `dataset.json`. Both are committed. |
| Screen contract | `tools/parity/screens.json` | Screen ids, semantic states, capture modes, element names, and the device settings. **Both apps implement this.** |
| Capture | `tools/parity/parity.py` | Device prep, app adapters (`Upstream`; `Ours` in M3), the capture modes, image stitching, `validate`. |
| Emulator | `tools/parity/emulator.sh` | The `parity-api37` AVD on console port 5590. |
| Report | `tools/parity/report.py` | Run-to-run diff (`diff`), and the side-by-side HTML plus pair images (`html`). |
| Review guide | `tools/parity/compare.md` | How the reviewer agent compares pairs, and what counts as a defect. |

## Running

```sh
nix run .#parity-shots-upstream                  # build if needed, boot, capture all 38 screens, stop
nix run .#parity-shots-upstream -- --only '^detail\.run'   # a subset (regex over screen ids)
nix run .#parity-report                          # report/index.html + report/pairs/*.png
nix run .#parity-shots                           # T5 entry point: upstream shots if missing, then the report
nix run .#parity-build-upstream                  # just the APK
nix run .#parity-emulator [-- start|stop|status] # just the emulator
cargo run -p habits-parity-data                  # regenerate fixtures/parity after editing the generator
```

Environment variables:

| Variable | Effect |
|---|---|
| `PARITY_KEEP_EMULATOR=1` | Leave the emulator running after the shots, if the script booted it. An emulator that was already running is never stopped. |
| `PARITY_REBUILD=1` | Rebuild the APK even if it is current. |
| `PARITY_RECAPTURE_UPSTREAM=1` | Make `parity-shots` capture upstream again instead of reusing the existing set. |
| `PARITY_PORT` | Console port. The default is 5590, so the serial is `emulator-5590`. |
| `PARITY_AVD` | AVD name. The default is `parity-api37`. |
| `PARITY_WIPE=1` | Wipe the AVD's user data on boot. |
| `PARITY_BOOT_TIMEOUT` | Boot timeout in seconds. The default is 420. |

State lives under `~/.cache/habits-clone/parity/`:

| Path | Contents |
|---|---|
| `upstream-src/` | A writable copy of the pinned source, plus Gradle build outputs. It is re-copied when the pin changes. |
| `gradle/` | `GRADLE_USER_HOME`, separate from T3's. |
| `upstream-debug.apk`, `.apk.source` | The APK, and the store path it was built from. A changed pin triggers a rebuild. |
| `avd/` | The AVD. |
| `emulator-5590.log` | The emulator log. |
| `upstream/` | `*.png`, `manifest.json` and `determinism.json`: the latest complete set (partial runs merged in). |
| `upstream.prev/` | The set before the latest run. |
| `ours/`, `ours.prev/` | The same for our app. |
| `report/` | The report output. |

## How it works

### 1. Upstream APK

`parity-build-upstream` copies the `uhabits-upstream` flake input to `upstream-src/` and runs `gradle :uhabits-android:assembleDebug`. The build is non-hermetic, because Gradle downloads dependencies. Upstream's toolchain is not changed:

| Item | Setting | Why |
|---|---|---|
| Gradle | nixpkgs `gradle_8` (8.14) | Upstream's wrapper pins 8.11.1, and AGP 8.9.2 needs at least that. There is no wrapper jar. |
| JDK | 17 | Upstream's `jvmToolchain(17)`. Gradle runs on it, so no toolchain is provisioned. |
| SDK | own androidenv composition (`packages.parity-build-sdk`): platform 36, build-tools 35.0.0 and 36.0.0 | The store SDK is read-only and AGP 8.9 wants its default build-tools, 35.0.0. aapt2 comes from 36.0.0 (`-Pandroid.aapt2FromMavenOverride`), because Maven's aapt2 can't run on NixOS (`docs/spikes/s2-android.md` gotcha 11). |
| Kotlin compiler | `kotlin.compiler.execution.strategy=in-process` | So no Kotlin daemon is left behind. |

D8 prints "error when parsing kotlin metadata" warnings: AGP 8.9's R8 predates Kotlin 2.3. Upstream's own build prints them too, and they are harmless.

### 2. Dataset

The dataset is `fixtures/parity/parity.db` (a v26 Loop database, 53 KB) plus `dataset.json`. The device clock is **Wednesday 2026-11-25, 12:00:00 UTC**. The locale is en-US, so the first weekday is Sunday.

| id | slug | kind | category | covers |
|---|---|---|---|---|
| 1 | wake_up_early | yes/no daily | – | 420 days with NO, SKIP, a 2-week gap and notes; reminder 6:15 every day; description |
| 2 | meditate | yes/no 3/7 | – | upstream `createLongHabit`; a note |
| 3 | read_books | yes/no daily | – | no entries, no description |
| 4 | coffee | numerical AT_MOST 2 cups | Diet | zero entries and gaps; a note |
| 5 | drink_water | numerical AT_LEAST 8 | Diet | no entries |
| 6 | run | numerical AT_LEAST 15 km / week | Fitness | weekly target; reminder Mon/Wed/Fri 7:00; description; a note |
| 7 | steps | numerical AT_LEAST 8000 | Fitness | upstream `createLongNumericalHabit` offsets over 508 days, values ×40 |
| 8 | stretch | yes/no 2/3 | Fitness | upstream `createShortHabit` (10 days, notes, quotes) |
| 9 | learn_spanish | yes/no daily, **archived** | Learning | its own category |

- Completed today: 1, 2, 4, 7 and 8. Not completed today: 3, 5, 6 and 9. `dataset.json` records `completed_today`, `entered_today` and the score for each habit, as computed by `habits-domain`.
- Generation is deterministic, using fixed offsets and a seeded xorshift.
- Three tests in `crates/parity-data/tests/fixture.rs` run in T1:
  - The committed files match the generator, compared by rows so that a SQLite upgrade alone doesn't count.
  - Two runs are byte-identical.
  - The coverage list above holds.

### 3. Device contract (M3 must match it)

`tools/parity/screens.json` → `device`, applied by `parity.py prepare` before every run:

| Setting | Value |
|---|---|
| AVD | `parity-api37`: system image android-37.0 google_apis x86_64 (T3's image from `nix/android.nix`), swiftshader GPU, 4 cores, 4 GB, hardware keyboard |
| Screen | **1080×2400 at 420 dpi** (411×914 dp). `wm size`/`wm density` are reset, then enforced. |
| Font scale | **1.0** |
| Locale | **en-US** (`persist.sys.locale`; the framework is restarted only if it differs) |
| Clock | `auto_time`/`auto_time_zone` off; `cmd alarm set-timezone UTC`; `cmd alarm set-time` = dataset today 12:00 |
| Night mode | off (`cmd uimode night no`). Dark screens are selected through app state, not the system. |
| Animations | window, transition and animator scales all 0 |
| Status bar | SystemUI demo mode, showing only the clock (12:00) and the battery (100%, unplugged). Airplane mode is on and every other icon slot is in `icon_blacklist` (gotcha 9). |
| Other | heads-up notifications off, spell checker off, IME hidden with the hardware keyboard, stay awake |

### 4. Loading the app (upstream adapter)

The upstream adapter:

1. `adb root`. This works on google_apis images. As root, `am start` also opens non-exported activities.
2. Uninstalls the app and installs it fresh (`install -r -t`), then grants `POST_NOTIFICATIONS` and `SCHEDULE_EXACT_ALARM`.
3. Writes `databases/uhabits.db` through `adb exec-in run-as org.isoron.uhabits sh -c 'cat > …'` before the first launch. It then verifies the file by reading its sha256 back, because `exec-in` can return before the remote `cat` has flushed.
   - Upstream opens the file as is: it is v26, so no migration runs.
   - PLAN §6 mentions loading "through its own .db import". The run-as copy was chosen instead (see the brief). It is faster, has no file-picker UI, and gives the same database contents. Our app (M3) loads the same file through its own Loop `.db` import.
4. For each screen:
   1. Force-stops the app, so it can't write a cached copy back.
   2. Writes `shared_prefs/org.isoron.uhabits_preferences.xml`, built from `base_state` plus the screen's `state`:
      - `pref_first_run=false`.
      - Hints exhausted: `last_hint_number=100`, `last_hint_timestamp=today`.
      - `pref_theme`, `pref_pure_black`, `pref_default_order`, `pref_default_secondary_order`, `pref_show_completed`, `pref_show_archived`, `pref_unknown_enabled` and `pref_checkmark_reverse_order`.
   3. Starts the screen with `am start -W`:

| Screen | Intent |
|---|---|
| list | `.MainActivity` |
| detail | `.activities.habits.show.ShowHabitActivity -d content://org.isoron.uhabits/habit/<id>` |
| edit | `EditHabitActivity --el habitId <id>` |
| new habit | `EditHabitActivity --ei habitType 0\|1` |
| settings, about, intro | `SettingsActivity`, `AboutActivity`, `IntroActivity` |

### 5. Capture modes

- **settle.** Raw `screencap` frames (RGBA, ~150 ms each) are taken until three consecutive frames 0.25 s apart are identical.
  - Each screen first waits 1.8 s after launch. Views show their scrollbars for about 1.5 s after attaching, which is long enough to pass the stability check by mistake.
  - A shot that never settles within 12 s is saved anyway, and listed under `unsettled` in the manifest.
- **screen.** One shot.
- **scroll.** The screen's largest `scrollable` view (from `uiautomator dump`) is scrolled down with **mouse-wheel steps**, `input mouse scroll … --axis VSCROLL,-n`, until the frame stops changing. The frames are then **stitched** into one tall `<id>.png`.
  - Stitching aligns consecutive frames by voting on rows that occur once in the overlap.
  - It then checks the alignment with a tolerance. Up to 1% of the rows may differ, because hairlines render a shade differently at different y positions.
  - It skips the toolbar's shadow and the bottom 48 dp, where the gesture pill overlays the content.
  - The header comes from the first frame.
- **cards** (detail screens):
  - The scroll view is walked down in wheel steps. Each card is cropped to its view bounds once it sits strictly inside the viewport, because uiautomator clips bounds at the viewport edges.
  - Cards the app doesn't show (target on yes/no habits, overview on numerical ones, notes without a description) are recorded as `absent`. Whether a card is present is itself a parity fact.
  - The frames are also stitched into `<id>.png`.
  - Card names and their upstream view ids are in `screens.json` → `elements`.
- **slides.** Pager slides, advanced by swiping left.

### 6. Output

Each run writes `upstream/<id>.png` plus `manifest.json`:

- The app, APK sha256 and source.
- The dataset clock.
- The observed device settings: date, locale, `wm size`/`density`, font scale, SDK and fingerprint.
- Per shot: `id`, `file`, `screen`, `kind` (`screen`/`full`/`card`/`slide`), `size`, `sha256` of the pixels, `settled`, `describe`, `state`, and an optional `note` or `absent`.

Each shot also records the `apk_sha256` it was taken with, and the manifest the `only` regex of a partial run.

A run is captured into `<set>.new/` and promoted only on success (`parity.py promote`):

- **A complete run** replaces the set; the previous one moves to `<set>.prev/`.
- **A partial run** (`--only`) is merged into a copy of the current set: its screens' shots replace theirs, every other shot is kept, and the manifest lists the merge under `merged`. So `upstream/` and `ours/` always hold a complete set, and `<set>.prev/` the one before it.

`promote` then compares the run's shots with the same ids in `<set>.prev/` and writes `<set>/determinism.json`, with the verdicts below and `same_apk`. With the same APK on both sides it is a determinism check, so **every run doubles as one**; after a code change it is a change diff.

`parity-report` writes:

- `report/index.html`: side by side, in screens.json order, with each pair's verdict and a "hide matching" toggle.
- `report/pairs/<id>.png`: upstream | ours | diff, for every pair. This is what the reviewer reads. Pairs of different sizes (stitched pages whose content heights differ) are **row-aligned**: both sides are re-spaced so equal content lines up (rows are matched on coarse signatures, anchored on non-blank rows), the paired rows are diffed, and rows only one side has are orange (upstream) or blue (ours) in the diff.
- `report/diff/<id>.png`
- `report/summary.json`: counts per verdict, overall and by shot kind (`screen`, `full`, `card`, `slide`), the tolerances, and per-pair details (visible pixels and their bounding box, or the row-alignment counts).

Verdicts (`report.py`, shared by the report and `determinism.json`):

| Verdict | Meaning |
|---|---|
| `identical` | Every pixel equal. |
| `near_identical` | No channel differs by more than 24. |
| `match` | The visibly differing pixels (a channel off by more than 24) form only strokes at most 2 px thick (a 3×3 erosion of the mask is empty) and cover at most 0.5% of the image: anti-aliasing, hairlines and offsets under 3 px. |
| `different` | Anything else of the same size. |
| `size_differs` | Different sizes. |

## Screens (38 screen ids; 122 PNGs per run, plus 17 cards recorded as absent)

| Group | Screen ids |
|---|---|
| Main list | `list.default`, `list.dark`, `list.pure_black`, `list.sort.{name,name_desc,color,color_desc,score,score_asc,status,status_desc}`, `list.hide_completed`, `list.show_archived`, `list.question_marks`, `list.reverse_days`, `list.hint` |
| Habit detail (stitched page + one PNG per card shown) | `detail.<slug>` for all 9 habits, plus `detail.wake_up_early.dark` and `detail.run.dark` |
| Edit | `edit.{wake_up_early,meditate,coffee,run}`, `edit.new.yes_no`, `edit.new.numerical`, `edit.run.dark` |
| Other | `settings`, `settings.dark`, `about`, `intro` (3 slides) |

Sort states follow the menu flow from the default (manual) order, so `secondary_order` is `BY_POSITION`. "Picked twice" gives the reversed order.

## Timings (this host: 16 cores, KVM)

| Step | Time |
|---|---|
| `parity-build-upstream`, cold (SDK already realised; Gradle downloads included) | 130 s |
| `parity-build-upstream`, warm (no source change) | 7 s (Gradle: 40 of 41 tasks up to date) |
| Emulator cold boot | 12–25 s |
| `parity-shots-upstream`, full: boot, prep, install, 38 screens, stop | 369–380 s wall (capture itself ≈355 s) |
| Per screen: list ≈3.5 s; edit ≈5 s; detail with cards ≈18 s; settings ≈15 s | |

## Determinism

Two consecutive full runs, each with a cold emulator boot, compared by `report.py diff` (2026-12-01, after the status-bar fix):

| Result | Shots |
|---|---|
| Pixel-identical | **120 of 122** |
| Near-identical | 2 (`settings`, `settings.dark`). The preference text anti-aliasing differs by at most 4 of 255 per channel, in about 31 000 pixels. Nothing is visible. |
| Different | 0 |

- `near-identical` means no channel differs by more than 24, which is the tolerance that `compare.md` and the report also treat as invisible.
- Every run writes this comparison against the previous run to `upstream/determinism.json`.
- Our app (2026-12-01, P2): two consecutive full runs of the same APK, 122 of 122 pixel-identical (`ours/determinism.json`, `same_apk: true`).

Earlier runs, before the fixes in gotchas 1 and 9, differed because of:

- Drag flings, which changed scroll offsets in settings.
- A second wifi icon in the status bar, in 37 of 122 shots.

What makes it stable:

- swiftshader CPU rendering.
- A fixed clock, and demo mode for the status bar.
- Animations off.
- Prefs rewritten from scratch for every screen, with the app force-stopped first.
- Wheel scrolling with exact steps.
- The settle check.
- The post-launch wait for the scrollbar fade.

## Gotchas found while building this

1. **Touch drags are not reproducible.** Identical `input motionevent` drags, even ones holding still before release, ended in a fling 4 times out of 6, overshooting by 300–540 px. Mouse-wheel steps move by exactly 64 dp each (168 px), on both RecyclerView and ScrollView, and don't draw a pointer.
2. **A drag starting near the bottom edge is the gesture-navigation home swipe.** It sends the app to the background.
3. **Scrollbars after launch** stay visible for about 1.5 s, long enough to fool a 0.75 s stability window. Hence the 1.8 s launch wait.
4. **Toolbars lift on scroll.** In settings, the toolbar changes shade once content is under it. Stitching therefore takes the header from the first frame, and gets the viewport from the UI tree rather than from "rows identical in every frame".
5. **Hairlines and anti-aliasing** differ by a shade at different screen y positions. Pixels can also be ±1. Stitch alignment therefore tolerates a few rows, and card crops are deterministic only because the wheel offsets are.
6. **`adb exec-in` can return before the remote write lands.** Verify with sha256.
7. **adb server.** One server (port 5037) serves T3's and T5's emulators. Both use the same SDK's adb, and the same `ANDROID_USER_HOME` keys (`~/.cache/habits-clone/android`), so neither restarts the server or ends up with an unauthorised device.
8. **`uiautomator dump`** takes about 2 s, and lists only on-screen views, with bounds clipped to the viewport.
9. **Demo mode alone doesn't fix the status bar.** Real connectivity icons that arrive a few seconds after boot still get drawn: a second wifi icon next to the demo one on 4 of 5 cold boots, and one or two satellite icons once wifi was hidden. `icon_blacklist` didn't hide those (they come from SystemUI's new pipeline). Airplane mode removes the state itself. With it, 4 of 4 cold boots gave identical status bars, unchanged after 15 s.
10. **Posted notifications keep their icons in demo mode.** Some hours into an AVD's life, Safety Center posts "no screen lock" (`android`, channel `safety_center_recommendation`), and its shield showed left of the clock in all 37 of our full-screen shots of one run. `prepare` now snoozes every posted notification for a day (`cmd notification list`, `cmd notification snooze`).

## M3: capturing our app

Add an `Ours` adapter in `tools/parity/parity.py` (the stub explains it), plus a `parity-shots-ours` app that writes `~/.cache/habits-clone/parity/ours/`. It must:

- `install(apk)`: the debuggable Compose build.
- `load_dataset(db)`: import `fixtures/parity/parity.db` **through the app's own Loop `.db` import** (PLAN §6). Do it before any screen is captured, and make sure the import doesn't count as the first run, so no intro appears.
- `apply_state(state)`: every key in `screens.json` → `state_keys`, applied the way the app persists it (for example its own prefs or store, via run-as or a debug-only intent). The app must be stopped first.
- `launch(screen)`: open each screen kind: list, detail by habit id or uuid, edit, new habit by type, settings, about, intro.
- `element(name)`: the Compose `testTag` names in `screens.json` → `elements.*.ours`, exposed with `Modifier.semantics { testTagsAsResourceId = true }` at the root, so that uiautomator sees them as `resource-id`.
  - The detail screen needs `detail.scroll` on its scroll container, and `card.<name>` on each card.
  - The scrolling container must accept mouse-wheel scroll events. Compose `verticalScroll` and `LazyColumn` do.

Same device and settings, same dataset, same ids. Then run `nix run .#parity-report` and hand `tools/parity/compare.md` to the reviewer.

## Known flakiness

| Symptom | Cause | Handling |
|---|---|---|
| `adb root` fails right after boot with "unable to connect for root: closed" | adbd restart race (seen once in 5 boots) | `Device.root()` retries up to 10 times and checks `id -u`. |
| A run fails partway | Any adb error, or an emulator crash | Shots go to `<set>.new/`, and are promoted only on success, so `upstream/` and `ours/` always hold a complete set. |
| Settings text differs by ±1–4 channel levels | swiftshader text anti-aliasing in the PreferenceFragment | Counted as near-identical. Below the review tolerance. |
| Extra status-bar icons | Late connectivity state | Airplane mode + demo mode + `icon_blacklist` (gotcha 9). If an icon ever reappears, the determinism diff shows it as a bbox around y 15–47. |
| An `unsettled` shot | A screen still changing after 12 s | Listed in the manifest and the report. None so far. |
| Port 5590 already in use | Something else holds it | Set `PARITY_PORT`. The scripts never touch T3's `emulator-5580`. |

## Open issues

- **Widgets are not captured yet.** Upstream renders them through its launcher host, and placing them by driving the launcher UI would be slow and fragile. The plan:
  1. Write a tiny neutral widget-host APK (`tools/parity/widget-host`). It binds a given provider with `bindAppWidgetIdIfAllowed`, after `adb shell appwidget grantbind`.
  2. Pre-seed the widget's habit ids. Upstream keeps them in `WidgetPreferences`, `widget_<id>_habit…`.
  3. Show each of the six types, plus the stacked ones, at fixed dp sizes, and screenshot them.
  4. The same host would serve our Glance widgets in M3.
- **Dialogs are not captured:** checkmark/number popups, the history editor, the colour, frequency and weekday pickers, and confetti.
- **`about.png` is very tall** (≈22 000 px, the translator list).
- **The `ours` adapter** lands with the M3 Android shell.
