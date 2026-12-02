# T5 parity review: Android (M3)

The first full review of our Compose app against upstream Loop Habit Tracker. It follows `tools/parity/compare.md`, using the shots in `~/.cache/habits-clone/parity/{upstream,ours}/`.

**Run validity: valid.**

- Both manifests agree on the dataset (2026-11-25 12:00 UTC, en-US, first weekday Sunday) and on the device (1080×2400, 420 dpi, font scale 1.0, SDK 37, same fingerprint).
- `unsettled` is empty on both sides, and card presence and absence agree on every detail screen.
- `ours` was built from `c014484`. The only later changes are in `shells/android/.../NotifyEffects.kt` (reminders) and behaviour-preserving domain refactors (`cdba4d8`, `9c6cbdb`), none of which changes what is drawn. It was therefore not recaptured.

**Method.**

- I read every pair image and cropped the raw PNGs where I needed detail.
- I measured with Pillow and numpy: ink bounding boxes, colour runs along columns, and colours sampled at points.
- List screens were split into rows and compared row by row, allowing a ±2 px shift, to check order and content.
- For card crops of equal size, I listed every cluster of pixels differing by more than 40.
- All coordinates below are device pixels (1 dp = 2.625 px).

## Summary

| | Pixel match | Acceptable only | With defects |
|---|---|---|---|
| Screen ids (38) | 0 | 0 | 38 |
| Card crops (82) | 27 | 33 | 22 |
| Absent-card records (17) | 17 agree | – | – |

**Data parity is good.** Every list order (all 10 sorts, including upstream's inverted score quirk), every filter, every cell value and notes dot, and every overview number agree. The same goes for the streak, frequency and target cards, and for the score, bar and calendar geometry. The defects are in the chrome (toolbars, edit form, settings, about, intro), in text styling, and in one missing unit label.

### Screen ids

| Screen id | Result | Defects |
|---|---|---|
| `list.default`, `list.dark` | defects (5) | D7, D8, D9, D13, D15 |
| `list.pure_black` | defects (4) | D7, D8, D9, D15 (no shadow to see on black) |
| `list.sort.name`, `.name_desc`, `.color`, `.color_desc`, `.score`, `.score_asc`, `.status`, `.status_desc` | defects (5 each) | D7, D8, D9, D13, D15. Orders are correct. |
| `list.hide_completed`, `list.show_archived`, `list.reverse_days` | defects (5 each) | D7, D8, D9, D13, D15. Content is correct, archived styling included. |
| `list.question_marks` | defects (6) | **D1**, D7, D8, D9, D13, D15 |
| `list.hint` | defects (6) | D7, D8, D9, D11, D13, D15 |
| `detail.wake_up_early`, `.meditate`, `.read_books`, `.coffee`, `.drink_water`, `.run`, `.steps`, `.stretch`, `.learn_spanish`, `.wake_up_early.dark`, `.run.dark` | defects (4 each) | D7, D11, D13, D15. Chart labels are acceptable (views-1). |
| `edit.wake_up_early`, `.meditate`, `.coffee`, `.run`, `.new.yes_no`, `.new.numerical`, `.run.dark` | defects (6 each) | D6, D7, D8, D10, D12, D13. Field order and values are correct. |
| `settings` | defects (7) | **D2**, **D3**, D7, D8, D12, D14, D16 |
| `settings.dark` | defects (6) | **D2**, **D3**, D7, D8, D14, D16. The dark summary colour matches. |
| `about` | defects (5) | **D4**, D7, D8, D13, D16 |
| `intro` (`.s1`–`.s3`) | defects (2) | **D5**, D8 |

### Card crops

| Card | Result |
|---|---|
| `card.streak` (11), `card.frequency` (11), `card.target` (5) | Match: 0 pixels differ by more than 40, in light and dark. |
| `card.score` (11), `card.bar` (11) | Acceptable. The only differences are the views-1 first axis label and the spinner text (≤3 px narrower, D15). |
| `card.history` (11) | Acceptable. The views-1 month/year header differs, and EDIT is within 1–2 px. |
| `card.subtitle` (11) | Defects: D11 (2 px shorter on yes/no habits, 4 px on numerical ones) and D15. |
| `card.overview` (6) | Defect: D11 (4 px shorter). The values match. |
| `card.notes` (5) | Defect: D15 (text 2–2.5% narrower). The 2 px height difference is acceptable. |

## Defects, ranked

Severity order is data/behaviour, then layout, then cosmetic. File references are upstream `uhabits-android/src/main/…` (`U:`) and ours under `shells/android/`.

### Data / behaviour

**D1. Numerical "?" cells lose their unit.** `list.question_marks`, rows Drink water, Run and Steps.

- **Upstream** shows "?" with the unit under it ("? glasses", "? km", "? steps"), on the number's baseline.
- **Ours** shows a bare "?", vertically centred, with no unit line.
- **Target:** `U:java/.../list/views/NumberButton.kt:166-205`. The `areQuestionMarksEnabled` branch picks the FontAwesome "?" at `smallerTextSize`, then the shared draw path adds the units at +1.3 em.
- **Ours:** "?" (and skip) on numerical rows arrive as `CellContent.Glyph`, and `app/.../ui/list/Cells.kt:117` sends them to `drawGlyph` (`:133`), which never draws `cell.unit`. They need to go through the number layout of `drawNumber` (`:162`), with the unit.

**D2. The About row is missing from Settings.** `settings`, `settings.dark`.

- **Upstream:** the Links category ends with "About" (`U:res/xml/preferences.xml:182-186`, which opens `AboutActivity`).
- **Ours:** the list ends at "Help & FAQ".
- **Cause:** `crates/core/src/event.rs:280` `SettingKey` has no About entry. Deviation core-6 doesn't list it.

**D3. "Select public backup folder" is missing.** `settings`, `settings.dark`.

- **Upstream:** a row in Database, "No folder selected" (`U:res/xml/preferences.xml:140-142`).
- **Ours:** absent.
- Deviation core-6 defers it explicitly: "The public backup folder is an Android shell task (M3)". There is no `SettingKey` for it, and nothing in the shell.

**D4. The About screen is mostly missing.** `about`: upstream stitches to 22 332 px, ours to 2 400 px.

- **Upstream:** the Links card has "Rate this app on Google Play", "Send feedback to developer", "Help translate this app", "View source code at GitHub" and "View privacy policy" (`U:res/layout/about.xml:81-93`). It is followed by a **Developers** card (`:113`) and a **Translators** card (`:190`, `about_translators`).
- **Ours:** only the last two links, and no credits.
- **Cause:** `crates/core/src/view_model.rs:63` `AboutVm` carries only `links` (2 entries), and `app/.../ui/about/AboutScreen.kt` has no credits sections.
- Some links may be deliberately dropped (no Play listing, English only). If so, that needs a deviations entry. The credits lists are upstream's attribution and should be kept.

### Layout

**D5. Intro slides are mis-laid out.** `intro.s1`–`.s3`. Deviation android-4 covers drawing the controls ourselves "to match AppIntro2", not a different layout. Measured on slides 1, 2 and 3:

| Element | Upstream | Ours |
|---|---|---|
| Image width (s1, s2, s3) | 863, 895, 874 px | 459, 846, 666 px (53%, 95%, 76%) |
| Title top (all slides) | y 246 | y 292 (+46 px) |
| Description top (all slides) | y 1809 | y 1856 (+47 px) |
| Description wrap, s1 | "…create and maintain / good habits." | "…create and / maintain good habits." (see also D8) |
| Round buttons, vertical extent | y 2209–2355 (45 px above the bottom edge) | y 2250–2396 (+41 px, 4 px from the edge) |
| Page dots | 26 px (10 dp), 40 px pitch, unselected (22,61,100) | 21 px (8 dp), 43 px pitch, unselected (16,46,75), the button colour |

- **Ours:** `app/.../ui/intro/IntroScreen.kt`:
  - Hard-coded fractions: title `h*0.133` at `:86`, image `w*0.8` / `h*0.433` at `:88-91`, description `h*0.79` at `:98`. The image renders at its intrinsic size, not 80% of the width.
  - Bottom padding is `1.dp` plus the nav-bar inset (`:106`). Upstream's bar sits about 17 dp up.
  - Dots are `size(8.dp)` (`:121`) and `DotOff` is 35% black (`:55`).
- Upstream's measured centres are about 11.4% (title), 43% (image) and 77.3% (description) of the height.

**D6. Every edit-form box is 8 px shorter.** All `edit.*` screens.

- Between border lines, upstream's boxes measure: Question 159, Frequency 160, Reminder 305, Notes 208, Category 159.
- Ours are each 8 px shorter: 151, 152, 297, 200, 151.
- The 35 px gaps match. The shortfall accumulates to **−47 px** at the Category box, which ends at y 1519 vs 1567.
- Inside a box, ours loses about 1 px above the value and 7 px below it.
- **Target:**
  - `U:res/values/styles.xml:312-365`: `FormLabel` margins −15/−4 dp (truncated to −39/−10 px), `FormInput` and `FormDropdown` padding.
  - `U:res/drawable/bg_input_group.xml`: 8 dp top padding.
  - The EditText line box: `FontMetricsInt` gives 57 px for 16 sp.
- **Ours:** `app/.../ui/edit/EditScreen.kt:161-191` (`FormBox`: `padding(top = 5.dp)`, label `offset(-7.dp)`) and `:196-231` (`FormInput`).

**D7. Toolbar geometry differs on every screen.**

- **Nav icon and title inset** (`edit.*`, `settings*`, `about`):
  - The back arrow's centre is x 63 vs 73.
  - The title starts at x 170 vs 191 (−21 px).
  - Upstream's nav button is 56 dp wide and the title sits at 72 dp. Ours uses a 48 dp box plus a 16 dp spacer (`app/.../ui/common/Common.kt:88-89`).
- **Action item widths** (`list.*`, `detail.*`):
  - AppCompat gives the add button 56 dp (its icon is 32 dp, plus 2 × 12 dp padding), the filter and edit buttons 48 dp, and the overflow button 40 dp (6 + 24 + 10 dp padding).
  - Ours makes every one 48 dp (`Common.kt:119`; `charts/.../ShowHabitScreen.kt:138,144-147`).
  - Measured icon centres:

    | Icon | Upstream x | Ours x |
    |---|---|---|
    | List add | 773.5 | 765 |
    | List filter | 911 | 891 (−20 px) |
    | Detail edit | 900.5 | 890.5 |
    | Overflow | 1022 | 1017 |

- **The add icon is too small and too white** (`list.*`):
  - Upstream's `ic_action_add_dark` is a 32 dp vector tinted `#D8D9D9` (`U:res/drawable/ic_action_add_dark.xml:18-20`). Its glyph measures 38×37 px.
  - Ours draws it at 24 dp in pure white (29×29 px), because `ToolbarIcon` forces `Modifier.size(24.dp)` and `tint = Color.White` (`Common.kt:116,122`).
  - The detail screen's edit icon is already right: 32 dp, `#D8D9D9`.

**D8. App-module `Text` keeps Material 3 letter-spacing, so text runs about 6% wide.**

- **Cause:** `app/.../ui/theme/Theme.kt:195-221`. `textView()` clears the line height but keeps `bodyLarge`'s 0.5 sp `letterSpacing`, which every default-styled `Text` inherits. Upstream's TextViews have none.
- The charts module's `ViewText` sets `letterSpacing = 0.sp` (`charts/.../Text.kt:30`) and is unaffected.
- **Measured widths, upstream → ours:**

  | Text | Width (px) |
  |---|---|
  | Settings titles ("Toggle with short press") | 435 → 463 |
  | Settings summaries | 710 → 754 |
  | List category "Fitness" | 114 → 121 |
  | Hint body line | 966 → 1022 |
  | Edit dropdown value "Every day" | 172 → 183 |
  | Edit hint "(Optional)" | 180 → 192 |
  | Edit field label "Question" | 124 → 129 |
  | About app name | 357 → 379 |
  | About link | 514 → 546 |

- **Visible effect:** line breaks differ in 8 settings summaries. Examples:
  - "…after midnight. / Requires app restart."
  - "Customize notifications": one line upstream, two in ours.
  - The intro descriptions also wrap differently.

**D9. List rows are 1 px taller each.** All `list.*` screens.

- Row pitch is 134 px vs 133. Stretch, the last row, sits 7 px low, and Learn Spanish under `show_archived` 8 px low.
- **Target:** `U:java/.../list/views/HabitCard.kt:197-198` uses `dp(3f).toInt()`, which truncates to 7 px bottom padding.
- **Ours:** `app/.../ui/list/HabitList.kt:272` uses `padding(bottom = 3.dp)`, which rounds to 8 px.

**D10. The edit SAVE button is too small.** All `edit.*` screens.

- **Upstream:** the outline is 231×96 px, with the text 98 px wide. It is an MDC `OutlinedButton` (`U:res/layout/activity_edit_habit.xml:48-58`) with the Button text appearance's 1.25 sp tracking.
- **Ours:** 177×91 px, with the text 90 px wide (`app/.../ui/edit/EditScreen.kt:84-93`: 16/8 dp padding, no tracking).

**D11. Text line boxes are about 1 px shorter.**

- **Detail cards** come out shorter: subtitle 216 vs 218 (yes/no) or 265 vs 269 (numerical), notes 176 vs 178, overview 261 vs 265.
- So the stitched detail pages are 4–10 px shorter: `detail.learn_spanish` is 4470 vs 4480.
- The `list.hint` card is 4 px shorter: its top edge is at y 2162 vs 2158.
- **Likely cause:** Compose derives line height from float font metrics, while TextView uses `FontMetricsInt` (top floored, bottom ceiled). Each line is ≤1 px short, so the gap grows with the number of lines.
- **Ours:** `charts/.../Text.kt` (`viewTextStyle`) and `ListScreen.kt:314` (`Hint`).

### Cosmetic

**D12. Three text colours are off-palette.**

- **Edit field values** (EditText):
  - Light: ours (66,66,66) `#424242`, upstream (33,33,33) `#212121`, which is MDC `textColorPrimary`.
  - Dark: ours `#F5F5F5`, upstream `#FFFFFF`.
  - Ours: `EditScreen.kt:216` uses `colors.text`.
  - Dropdown values are `#424242` / `#F5F5F5` on both sides, so those are correct.
- **Edit placeholders:** ours (158,158,158), upstream (102,102,102), which is `textColorHint` at 60% black (`EditScreen.kt:209` uses `contrast60`).
- **Settings summaries, light theme:** ours (117,117,117) = `#8A000000`, upstream (102,102,102) = `#99000000`, which is MDC `textColorSecondary` (`SettingsScreen.kt:88`). Dark matches at (189,189,189).

**D13. Elevation shadows are hidden or missing.**

- **The list header's 2 dp shadow** (`U:.../list/views/Header.kt:69`) falls over the first row upstream (y 337–342). Ours has `Cells.kt:207` `.shadow(2.dp)`, but the `LazyColumn` drawn after it covers the shadow: it needs a `zIndex`.
- **The detail toolbar shadow** is missing the same way (`ShowHabitScreen.kt:120`).
- **The about toolbar shadow** is missing too: its first card is drawn over it.
- **The edit colour swatch** has a shadow below it upstream (y 362–367) and none in ours. Ours is also 2 px smaller (82×67 vs 84×69 px).

**D14. Settings category labels are too heavy.** Ours draws "Interface", "Reminder", etc. in `FontWeight.Medium` (`SettingsScreen.kt:71`). Upstream uses Regular: `U:res/layout/preference_category_custom.xml` sets no style, via `styles.xml:254-256`.

**D15. Compose text is 2–4.5% narrower than TextView at 14 sp and 20 sp.**

- The glyphs themselves are identical in size and shape, and canvas-drawn text matches exactly (headers, charts).
- **16 sp (42 px, a whole number of pixels) matches to the pixel.** For example, the detail question line is 611 px on both sides.
- **14 sp (36.75 px) and 20 sp (52.5 px) are narrower.** Upstream → ours:

  | Text | Width (px) |
  |---|---|
  | List name "Wake up early" | 227 → 221 |
  | "Every day" | 153 → 147 |
  | A notes line | 441 → 431 |
  | Detail toolbar title | 338 → 323 |

- Inline neighbours shift with it: the subtitle's bell and time move 8 px left.
- This exceeds the 1% rule in `compare.md`. The likely cause is how Compose positions glyphs (hinting or subpixel advances) at fractional pixel sizes.
- Try a `TextMotion` or paint-flag change. If it can't be matched, record it in `docs/deviations.md`.
- In the app module, D8's tracking currently masks it. "Habits" measures 154 → 153 because the two effects cancel.

### Undocumented divergences (no UI fix, but they need a `docs/deviations.md` row)

**D16. Two intended differences aren't recorded.**

- **Settings → "Account" section:** "Not signed in · 817 changes waiting to sync", "Sync server", "Sign in". This is the PLAN §3 sync feature, but no deviations entry covers it.
- **About → version** "0.1.0" vs upstream's "2.3.2". This is our own `versionName`, which is expected.

## Acceptable differences (don't re-report)

- **views-1 chart labels.**
  - The score and bar charts' first visible column reads "Aug 2026" upstream and "30" or "23" in ours.
  - The calendar header reads "Jul · Aug 2026" upstream and "Aug" in ours.
  - The columns, values and every other label are identical.
- **core-5:** the extra "Theme: Same as system" row in Settings.
- **core-6:** "Troubleshooting" (Generate bug report, Repair database) and "Rate this app on Google Play" are absent from Settings. This does *not* cover the backup folder (D3) or About (D2).
- **android-4:** the intro's skip, next and done buttons are drawn by us. The button shape (56 dp circle) and colour (16,46,75) match. Layout is D5.
- **Spinner arrows** ("Week" / "Day"): the darkest pixel is (115,115,115) vs (100,100,100). Platform chrome.
- **Edit toolbar shadow spread:** upstream's AppBarLayout shadow fades over about 32 px, ours over about 10 px. Same position; only the softness differs.
- **Sub-3 px offsets:**
  - List checkmarks, rings and dots: ±1 px.
  - Calendar EDIT: 1–2 px.
  - Spinner text: 1 px.
  - Overview columns: ±1–2 px horizontally.
  - Notes and subtitle cards on yes/no habits: 2 px shorter.
- **Settings switches:** same off state and same position. The thumb and track styling is chrome.
- **Status bar and system UI:** identical on all screens, and neither side draws a nav pill on the intro.
- **Exactly equal colours**, sampled:
  - Toolbar, status bar, header, card, window and category backgrounds in light, dark and pure black.
  - Habit, archived and text colours in the list.
  - Every chart colour.
- **Exactly equal data:**
  - Every list order and filter, cell values ("9.2k", "5.2 km", "0 glasses"), and notes dots.
  - Overview numbers, streaks, frequency dots, targets, and the score and bar series.
  - Subtitle text: frequency, reminder ("6:15 AM", "7:00 AM"), target ("15 km", "2 cups") and category.

## Harness notes

- **`report/summary.json` reports 0 identical / 122 different.** It compares exact pixels. The 27 card crops that match within the review tolerance (no channel off by more than 24) still count as "different". Reusing `report.py diff`'s `near_identical` tolerance would make the summary usable.
- **There is no determinism baseline for `ours`.** `ours.prev/` holds a 2-shot partial run, so `ours/determinism.json` reports all 122 as "only in B". Run-to-run stability of our capture is untested.
- **Different stitched heights paint everything red** after the first offset in the pair diff (detail pages, settings, about). Row-wise or card-wise comparison is needed there. Card crops of equal size remain the reliable signal.
- **`about` (ours) is a single frame.** Our content fits the screen, so there's nothing to scroll. That is D4, not a capture fault.

## Re-review (P2, 2026-12-01)

Our app recaptured after the P2 fixes with `nix run .#parity-shots` (upstream's set reused). The run is valid: same dataset and device as above, `unsettled` empty on both sides. Measurements are device pixels, taken as in the first review (ink bounding boxes, uiautomator view bounds, sampled colours), plus the report's new verdicts.

**The root cause of D11 and D15 was not Compose.** On the emulator, a `TextView` and a Compose `Text` at the same pixel size measure the same to the pixel ("15 km" 102 px, "Every week" 186, "7:00 AM" 137, lines 51 px). `TextView` reads `android:textSize` with `getDimensionPixelSize`, so upstream's 14 sp text is drawn at 37 px, while we drew 36.75. Text from XML or a text appearance is now drawn at whole pixels (`wholePx`, `:charts`' `ViewText`), so D15 needs no deviation.

### Counts

| | Before (first review) | After |
|---|---|---|
| Screen ids with defects | 38 of 38 | 2 of 38: `settings`, `settings.dark`, D3 only (in track R1) |
| Pairs matching within tolerance (`report/summary.json`) | 27 of 122 | 70 of 122: 24 identical, 26 near-identical, 20 match |
| Card crops matching | 27 of 82 | 45 of 82 |
| Full-screen list shots matching | 0 of 16 | 16 of 16 (1 identical, 15 near-identical) |
| Shots of a different size from upstream's | 36 of 122 | 3 (`settings`, `settings.dark`, `about`: content the deviations list) |

The 52 pairs still not matching differ only in what this section calls acceptable: views-1 chart labels (score, bar and history cards and the detail pages that hold them), the subtitle row's 1–2 px (below), the spinner arrow, upstream-only and our-only settings and About rows, and the intro.s2 image's resampling.

### Per defect

| Defect | Outcome | Measured after (upstream = ours unless noted) |
|---|---|---|
| D1 numerical "?" without unit | **Fixed** | "?" and skip on numerical rows use the number layout with the unit 1.3 em below. `list.question_marks` is near-identical. |
| D2 About row in Settings | **Fixed** (core, merged earlier) | "About" ends the Links section. |
| D3 public backup folder | **Built** (R1), not re-captured | "Select public backup folder", "No folder selected" after Import data (core `SettingKey::PublicBackupFolder`, Android SAF, iOS bookmarks; deviation core-16). R1 also renamed the app: About's title and `intro.s1`'s line say Tandem (deviation core-15). |
| D4 About content | **Fixed** (core, merged) + deviation core-13 | Developers and Translators cards row-align with upstream's (22 014 rows paired, 138 with visible differences). The links differ as core-13 records. |
| D5 intro layout | **Fixed** | Title ink top 246, description 1809, round buttons y 2209–2355 (x 45–191, 888–1034), dots 26 px at a 40 px pitch, off dot #22000000. Image ink widths 872 / 896 / 880 px (upstream 872 / 897 / 880). s1 and s3 are pixel-identical. The s2 image differs only in resampling (0.16% of pixels). |
| D6 edit boxes 8 px short | **Fixed** | Every border, label and value row equals upstream's (Name 242–403, …, Category 1748–1909). All 7 `edit.*` shots are `match`. |
| D7 toolbar geometry | **Fixed** | Back arrow ink x 52–94, titles at x 189–192 with upstream's width (MDC Headline6 tracks 0.0125 em: "Settings" 191–388, "Learn Spanish" 192–533). Action icons: add 755–792, filter 888–934, detail edit 877–924, overflow 1017–1027, all at upstream's y. The add icon is 32 dp in #D8D9D9. |
| D8 Material 3 tracking | **Fixed** | No tracking. "Habits" 45–198 and all settings rows wrap as upstream's. |
| D9 list rows 1 px tall | **Fixed** | Cards 7 px in from the edges, rows 133 px apart, Stretch where upstream has it. |
| D10 SAVE button | **Fixed** | Outline 807–1037 × 88–183; text 873–970 × 123–150. |
| D11 line boxes | **Fixed** (whole-pixel text) | Subtitle 218 / 269 px, notes 135, overview 265. Every detail page stitches to upstream's height (e.g. `detail.learn_spanish` 4480). The `list.hint` card's top is at 2158. |
| D12 text colours | **Fixed** | Edit values (33,33,33), hints (102,102,102), settings summaries (102,102,102). |
| D13 shadows | **Fixed** | The list header's shadow rows (y 334–345) are identical. The detail toolbar, subtitle card (2 dp, onto the next card), About toolbar and colour swatch cast theirs. The swatch measures 84×69 like upstream's. |
| D14 category weight | **Fixed** | Regular weight. |
| D15 narrower text | **Fixed**, no deviation | Cause above. Remaining: the subtitle's FontAwesome icon TextViews are 33 px wide upstream and 32 in ours, so the labels after them sit 1–2 px left. |
| D16 Account section, version | **Deviations** | core-14 (Settings Account section, debug builds' sign-in server), android-5 (version string). |

### Also fixed while re-measuring

- The settings switch: 48 dp widget, a 34×14 dp track ending 11.6 dp before it, the thumb #ECECEC and track 30% black (dark: #B9B9B9). Rows: no gap between title and summary, a 16 dp widget frame.
- The bucket spinner is as wide as its widest option, with the text at the start ("Day" and "Week" at upstream's x).
- `about`'s language headers have About.Item's 6 dp padding.

### Harness

- `summary.json` gives tolerance verdicts:
  - `near_identical`: no channel delta above 24.
  - `match`: visible differences only in strokes at most 2 px thick, covering at most 0.5% of the image.
  - Counts are given by shot kind.
  - `compare.md` and `docs/parity.md` document the rules.
- Pairs of different heights get a row-aligned diff: equal content lines up, and rows only one side has are orange (upstream) or blue (ours).
- Partial runs (`--only`) merge into the complete set (`parity.py promote`). `ours.prev/` is therefore always a complete run, and `determinism.json` compares the recaptured shots, noting whether both sides came from the same APK.
- **Determinism baseline for `ours`:** two consecutive full runs of the same APK (`same_apk: true`) gave 122 of 122 shots pixel-identical.
- New gotcha 10: Safety Center's "no screen lock" notification put a shield icon into all 37 of our full-screen shots in one run. `prepare` now snoozes posted notifications.

### Acceptable (unchanged list above, plus)

- The subtitle icons' 1 px width difference and the 1–2 px label offsets it causes.
- The intro.s2 image's resampling.
- Settings rows the deviations record: core-5, core-6, core-12, core-14, sync-2. D3 is the only open item.
