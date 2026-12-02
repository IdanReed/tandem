# T5 parity review: instructions for the reviewer agent

You compare screenshots of **upstream Loop Habit Tracker** (built from the pinned source) with **our app**. Both were taken on the same emulator, with the same dataset, clock, locale and screen state. Your job is to find every place where our app looks or behaves differently from upstream, and to sort each finding into "parity defect" or "acceptable".

How the screenshots are produced is described in `docs/parity.md`.

## Inputs

All paths are under `~/.cache/habits-clone/parity/`:

| Path | What it is |
|---|---|
| `report/pairs/<id>.png` | One image per pair: upstream, ours, and a diff in which visibly different pixels are red. Pairs of different heights are row-aligned first: equal content lines up, and rows only upstream has are orange in the diff, rows only ours has blue. **Read these.** |
| `report/index.html` | The same pairs in screens.json order, with each verdict, for humans. |
| `report/summary.json` | Verdict counts (below), overall and by shot kind, and per-pair details: visible pixels and their bounding box, or the row-alignment counts. |
| `upstream/manifest.json`, `ours/manifest.json` | Per shot: `id`, `file`, `screen`, `kind`, `size`, `describe`, `state`, `note`, `absent`. Also the dataset clock and the observed device settings. |
| `upstream/*.png`, `ours/*.png` | The raw shots. |
| `fixtures/parity/dataset.json` (repo) | The habits, their ids, which are completed today, and score today. Use it to check the numbers on screen. |
| `tools/parity/screens.json` (repo) | Each screen id, its state, and a one-line description of what it should show. |

Shot ids:

- `<screen id>` is a full screen, or the whole scrollable screen stitched into one tall image.
- `<screen id>.card.<name>` is one detail-screen card, cropped to its bounds.
- `<screen id>.s<n>` is a pager slide.

## Procedure

1. **Check the run first.**
   - Both manifests must have the same `dataset.today`, `time` and `timezone`, and the same `device.wm_size`, `wm_density`, `font_scale` and `locale`.
   - The `unsettled` list should be empty. An unsettled shot was still animating, so treat any difference in it as suspect.
   - If either check fails, stop and report the run as invalid.
2. **Skim `report/summary.json`.** Its verdicts use the tolerances this guide calls acceptable:
   - `identical`: every pixel equal. `near_identical`: no channel differs by more than 24.
   - `match`: the visibly differing pixels (a channel off by more than 24) are only strokes at most 2 px thick and cover at most 0.5% of the image: anti-aliasing, hairlines and offsets under 3 px. Still read the text in both: a 1-character change can pass.
   - `different` and `size_differs`: everything else. Review these.
   - Ids captured or shown on only one side are findings in themselves. For example, a card that upstream shows but we mark `absent`.
3. **Review every differing pair** in screens.json order. Go list, then detail, then edit, then settings, about and intro. For each pair:
   1. Read `report/pairs/<id>.png`.
   2. If you need detail, crop or zoom the raw PNGs.
   3. Check the content against `describe` and `dataset.json`: the right habits in the right order, the right day headers (dataset today is WED 25), values, colours, and the presence of notes indicators, skips and archived styling.
4. **Look beyond the diff.**
   - Red only marks pixels.
   - A layout that is shifted by 2 px paints a whole screen red, but the cause is a single defect, so report it once.
   - Conversely, an identical-looking crop can hide a wrong number. Read the text in both images.

## What counts as a parity defect

Report these, most severe first:

1. **Wrong data:**
   - A different value, score, percentage, streak, date, label or count.
   - A habit missing or extra.
   - A wrong sort order, or a filter that doesn't match `describe`.
   - A wrong completed or not-completed state.
   - Wrong chart bucket boundaries or axis labels.
2. **Missing or extra UI:**
   - A card, menu item, icon, field, setting, hint card, category header, notes indicator, skip or question-mark glyph, or archived styling that exists on one side only.
   - An element in a different order on the screen.
3. **Visual mismatches a user would notice:**
   - A colour that is not the same palette entry.
   - A theme surface that is light where upstream is dark, or similar.
   - A clearly different size, weight or spacing of text or icons.
   - Different chart geometry (bar widths, ring thickness, dot sizes, grid lines).
   - Different truncation or wrapping of text.
   - Elements misaligned by more than about 2 dp (6 px at 420 dpi) or sized more than about 5% differently.
4. **Text differences:**
   - Wording, capitalisation, punctuation, units, plurals, or number and date formats such as `9.2k`, `6:15 AM` or `Nov 2026`.

Each finding needs:

- The shot id or ids.
- What upstream shows and what ours shows, quoting the text.
- The region of the image, either approximately or as a pixel bbox.
- A severity:
  - **blocker**: wrong data, or missing functionality.
  - **major**: missing or extra UI, or a clear visual mismatch.
  - **minor**: small spacing, size or colour drift.
- A best guess at the cause, if you can see it. For example, "ScoreCard uses a 1-day bucket where upstream uses a week".

## Acceptable differences (don't report)

- **Anti-aliasing and hairlines:**
  - Edge pixels differing by a shade, and 1 px borders a shade lighter or darker.
  - Both apps render with swiftshader, but Compose and Android Views rasterise curves and text slightly differently.
- **Font rendering.** Identical font and size with sub-pixel differences in glyph placement or kerning, as long as the line breaks and widths match within about 1%.
- **Platform widget chrome:**
  - Material 2 (upstream) vs Material 3 (Compose) ripple, scrollbar, overscroll and switch-thumb styling.
  - Spinner and dropdown arrow shapes.
  - Text field outlines that differ only in corner radius or stroke weight.
  - Report these only if the *state* differs: a switch on vs off, a field filled vs empty.
- **Elevation and shadows:** shadow softness and spread, if the element and its position match.
- **System UI:** the status bar and the gesture-navigation pill are fixed by demo mode and the device. Ignore them unless one app draws behind them and the other doesn't. In that case report it, because edge-to-edge handling is part of the UI.
- **Stitched-image seams:**
  - Tall images are stitched from frames taken while scrolling.
  - A hairline at a seam a shade off is an artefact.
  - Different total heights are **not** an artefact. They mean the content heights differ, so find out why.
- **Intentional divergences** listed in `docs/deviations.md`. Cite the entry instead of reporting.

When in doubt, report the difference as **minor** and say why you are unsure. Upstream's behaviour wins, quirks included (CLAUDE.md).

## Output

Write one Markdown report:

1. **Run validity.** One line.
2. **Counts.** Pairs, identical, different, findings by severity.
3. **Findings.** Grouped by screen id, in screens.json order.
4. **"Looks right".** A list of ids you checked that differ only in acceptable ways, so the next review can skip them.

Don't edit screenshots, goldens or `screens.json`. If a screen id is missing on our side, that's a finding for the shell, not a reason to change the contract.
