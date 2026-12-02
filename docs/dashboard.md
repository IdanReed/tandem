# Web dashboard (`habits-dashboard`)

The read-only web view of both users' habits (PLAN.md §1 "Web UI", §4). It is
a library crate: the server (`habits-server`, track B2) builds a
`DashboardData` over its `ServerStore` and merges `habits_dashboard::router`
into its own router at `/`. Requests reach it through Caddy forward-auth; the
server puts the signed-in user into each request as a `Viewer` extension.

## Routes

| Route | What |
|---|---|
| `GET /` | Overview: every user's habits side by side (tabs below 760px wide). |
| `GET /u/{user}/h/{uuid}` | One habit's detail cards. `?score=` and `?bar=` pick the chart buckets (`day`, `week`, `month`, `quarter`, `year`). |
| `GET /u/{user}/h/{uuid}/score` | The score card alone (htmx swap when its bucket changes). Takes the same query. |
| `GET /u/{user}/h/{uuid}/bar` | The history (bar) card alone, likewise. |
| `GET /static/{path}` | Embedded CSS, JS and icons. |

- `{user}` is the username, percent-encoded. It is the numeric user id
  instead when the username is empty, numeric, or shared by two users.
- Unknown users, unknown habits and deleted (tombstoned) habits are `404`
  with an error page; archived habits stay reachable. A failing
  `DashboardData` is a `500`.
- Pages are `Cache-Control: no-store`. Card fragments also send
  `HX-Replace-Url` with the full page URL, so a reload keeps the buckets.
- The router sets no fallback, so the server can `merge` it with routers that
  have one. It defines nothing under `/api` or `/healthz`.
- Everything is visible to every viewer (PLAN §4); the viewer only appears
  in the header.

## Data flow

Per request, on a blocking thread (`spawn_blocking`, since `DashboardData`
may hit SQLite):

1. `DashboardData::users()` and `state(user_id)` give a `ReplicaState`.
2. `ReplicaState::habits()` lists the live habits in manual order and
   `entries(uuid)` gives each one's original entries.
3. `habits_domain::recompute(habit, entries, clock())` derives computed
   entries, scores and streaks. `clock` is the server's `ClockFn`.
4. The overview is `habits_domain::list::build_list_state` with upstream's
   default order (category first, then manual order, then name) over every
   live habit, 7 days per row. Archived habits are rendered but hidden until
   the column's "Archived" toggle is on; category headers follow upstream
   `HabitCardListAdapter.buildRows` for both states of the toggle.
5. The detail page is `habits_domain::cards::show_habit` with the chosen
   buckets (upstream defaults: score by week, bars by week for yes/no and by
   day for numerical habits).

Nothing is cached; the data is small (a year of entries for ~20 habits
renders in a few milliseconds).

## What each card shows

The detail page mirrors upstream's `ShowHabitActivity` card order. On wide
screens it is split into two columns (notes, overview or target, score,
history | calendar, best streaks, frequency); below 900px it is upstream's
single column.

| Card | Source | Rendering |
|---|---|---|
| Subtitle | `SubtitleCard` | Question in the habit colour; target (numerical), frequency, reminder, category. Upstream strings (`formatFrequency`, en-US 12-hour time, "Off"). |
| Notes | `NotesCard` | The habit description; hidden when empty, as upstream. |
| Overview | `OverviewCard` | Yes/no habits only (upstream `ShowHabitView`). Ring plus score, month and year change and total, formatted like `OverviewCardView` (`%.0f%%`, `+`/`−`); negative changes are grey. |
| Target | `TargetCard` | Numerical habits only. Upstream `TargetChart` rows as HTML bars. |
| Score | `ScoreCard` | uPlot line, one column per bucket, newest on the right; axis labels from upstream `ScoreChart.drawFooter`. Bucket selector swaps the card with htmx. |
| History | `BarCard` | uPlot bars with `toShortString` captions; axis labels from upstream `BarChart.drawAxis`. Bucket selector as above. |
| Calendar | `HistoryCard` | Server-rendered SVG port of upstream `HistoryChart`: ON/OFF/GREY/DIMMED/HATCHED squares, day numbers coloured by upstream's contrast rule, the notes dot, month/year header. At least 53 weeks; scrolls, starting at today, showing whole columns only (see below). Each day's tooltip has its date, state and note. |
| Best streaks | `StreakCard` | Server-rendered SVG port of upstream `StreakChart`: centred bars, four colour levels, start and end dates. |
| Frequency | `FrequencyCard` | Server-rendered SVG port of upstream `FrequencyChart`: a punchcard of months × weekdays, circle size and colour level as upstream. At least 24 months (enough to fill a desktop card, as upstream fills its view); scrolls, starting at this month, showing whole columns only. |

**Scrolling SVG cards.** The calendar and the punchcard sit in a `.hscroll` box with `direction: rtl`, so they open at the newest column without script. Each SVG declares its column width and the width of its label column on the right (`data-col`, `data-fixed`). `app.js` narrows the box to the label column plus a whole number of columns, right-aligned in the card, so the leftmost visible column and its labels are never cut at the card's edge (upstream draws whole columns too: `FrequencyChart` has `nColumns = (width / columnWidth).toInt()`). The few leftover pixels stay empty on the left, and the box re-snaps when the card resizes. `dashboard-shots` fails if a box that scrolls shows part of a column or doesn't open at the newest one.

Colours are upstream's: the 20-colour palette in its light (`LightTheme`) and
dark (`DarkTheme`) variants, and the Android `contrast*` greys. The page
follows `prefers-color-scheme`; every habit-dependent colour is emitted for
both schemes as `--name-l`/`--name-d` custom properties and resolved in CSS.

### Deliberate differences from upstream's views

- The bar chart axis shows years for yearly buckets. Upstream tests
  `axis[0].daysUntil(axis[1]) > 300` on a newest-first axis, which is never
  true, so it labels yearly bars "Jan", "1", "1"…; we use the bucket size,
  which is what the check intends.
- The frequency punchcard prints the year under January and under the first
  column. Upstream prints it under February (`date.month == 2`).
- Charts send at most the newest 240 score buckets and 300 bar buckets, so the
  scrollable canvas stays within browser limits (upstream scrolls through
  everything). Switch to a larger bucket to see further back.
- The overview strip shows 7 days on wide columns and the newest 5 on phones.

## Assets

Everything is embedded in the binary (`include_bytes!`) and served from
`/static/`. Pages link `?v=<content hash>` URLs, served with
`Cache-Control: public, max-age=31536000, immutable`; unversioned requests
get `no-cache` and an `ETag` (`304` on `If-None-Match`). No CDN is used
anywhere.

| File | Version | sha256 | Source |
|---|---|---|---|
| `static/vendor/uPlot-1.6.32.iife.min.js` | uPlot 1.6.32 (MIT) | `19c8d4c6ad88929a79f4ae49d6f7161566dfd0ba3d15cc495e974f787eb78f1f` | npm `uplot@1.6.32` `dist/uPlot.iife.min.js` |
| `static/vendor/uPlot-1.6.32.min.css` | uPlot 1.6.32 (MIT) | `df630c6a8d6f8eeaff264b50f73ce5b114f646ffd9a0bb74f049b0a00135fa04` | npm `uplot@1.6.32` `dist/uPlot.min.css` |
| `static/vendor/htmx-2.0.11.min.js` | htmx 2.0.11 (0BSD) | `d6fdc75f204e6bdefa99b69bf1e6d4ac69b8a364f77929f45c13476b4000f717` | npm `htmx.org@2.0.11` `dist/htmx.min.js` |
| `static/vendor/uPlot.LICENSE` | | `8f989229699b4fe2f1a0432d0e9edc338a8a911e250e2d1b01ecd770a5f5b1bd` | npm `uplot@1.6.32` `LICENSE` |
| `static/vendor/htmx.LICENSE` | | `d3d2456f76414f2456104660ebd65aff1c04cd7966b942bdabd63f3cdb316a38` | npm `htmx.org@2.0.11` `LICENSE` |

The npm tarballs matched their registry integrity hashes
(`uplot-1.6.32.tgz` `sha512-KIMVnG68zvu5XXUbC4LQEPnhwOxBuLyW1AHtpm6IKTXImkbLgkMy+jabjLgSLMasNuGGzQm/ep3tOkyTxpiQIw==`,
`htmx.org-2.0.11.tgz` `sha512-Thx/WtpeOQqSrqBCw/A1cwGJGg4UrVa3+sW0GmrM3p4gJgO89ecH4qtbnyzDDWFvBTqjnIMCgELTNt636dtamA==`).
To check the vendored files: `sha256sum crates/dashboard/static/vendor/*`.

Our own files: `static/app.css`, `static/app.js` (draws the two uPlot charts
from JSON the server embeds; all values and axis labels come from the
server), `static/favicon.svg`. Icons are an inline SVG sprite in
`templates/base.html`.

## Templates

askama 0.16, compiled in: `templates/base.html` (frame, toolbar, icons),
`overview.html`, `habit.html`, `score_card.html` and `bar_card.html` (also
the htmx fragments), `error.html`.

## Tests

`cargo nextest run -p habits-dashboard` (part of T1 `nix flake check`):

- Unit tests for formatting, colours, the SVG ports and the axis labels.
- `tests/router.rs` drives the router with `tower::ServiceExt::oneshot` over
  a `MemoryData` built from `habits_sync` changes (`tests/support`), using
  `habits_domain::testing::HabitFixtures` and a fixed clock (2026-11-30).
  It checks display order, archived and deleted habits, 404/500s, the viewer,
  buckets and fragments, asset caching, and that the rendered numbers equal
  `habits_domain::cards` values (overview, target rows, score and bar series,
  calendar squares, streaks).
- insta snapshots of the overview and of three detail pages (yes/no,
  numerical AT_LEAST, numerical AT_MOST) in `tests/snapshots/`; asset hashes
  are redacted. Review changes with `cargo insta review`.

## Demo and screenshots

```sh
# Serve two users (idan, mia) with about a year of generated history.
nix run .#dashboard-demo -- --port 8080 [--today 2026-11-30] [--viewer idan]
# or, in the dev shell:
cargo run -p habits-dashboard --example demo -- --port 8080
```

`--today` pins "today" (the data is generated relative to it); `--viewer ''`
shows the page without a signed-in viewer.

```sh
nix run .#dashboard-shots [-- OUT_DIR]
```

starts the demo with `--today 2026-11-30` and runs Playwright (Chromium from
nixpkgs `playwright-driver.browsers`, Python bindings) over the overview and
two detail pages (Meditate, yes/no; Read books, numerical), at 1280px and
390px wide, light and dark: 12 full-page PNGs in
`~/.cache/habits-clone/dashboard-shots/<checkout>/` (or `OUT_DIR`; `<checkout>`
is the first 12 hex digits of the SHA-256 of the checkout's path, so worktrees
don't overwrite each other's shots; the run prints the directory). It fails on any page
error, console error, failed, off-origin or ≥400 request, on horizontal
overflow, and on a calendar or punchcard that shows a cut column at its left
edge, and it switches a score bucket to exercise the htmx swap. This is
the dashboard's T2 step (`verify.t2` in `nix/dashboard.nix`), so
`nix run .#verify` runs it.
