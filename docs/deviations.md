# Deviations from upstream uhabits @ 82c1ff28

Each intentional behavioural divergence goes here, with the reason and the upstream test or oracle case it touches. If the list is empty, the port is exact.

| # | Area | Upstream behaviour | Ours | Reason |
|---|---|---|---|---|
| io-1 | Loop `.db` import | `ImportDataTask` commits whatever was imported before an exception (NULL `uuid` → NPE in `getByUUID`, invalid `type`/`target_type` → `IllegalStateException`, SQL errors), leaving a partial import. | `import_loop_db` returns an error and no plan, so nothing is applied. | A pure planner can't half-apply, and a partial import is a failure mode, not behaviour to copy. Tests: `loop_db_import.rs::null_uuid_fails_the_whole_import`, `::invalid_types_fail_the_whole_import`. |
| io-2 | Loop `.db` import | A NULL `category` reaches a non-null `String` via `getText` → NPE, so the import fails. | It reads as `""`. | Only hand-made files can hit this: v26's column is `not null default ''`. A blank category is upstream's own default. |
| io-3 | CSV export | `String.format("%.4f" / "%.1f" / "%03d")` uses the device's default locale, giving e.g. `0,2557` under de-DE or Arabic-Indic digits under ar. | Always `.` and ASCII digits. Rounding is still Java's: half up on the shortest round-trip digits. | Locale-dependent CSV is a bug (a `,` decimal collides with the delimiter). The golden `csv_export/` fixture is the en-US output. Test: `java_format.rs` unit tests. |
| io-4 | Loop `.db` export | The backup is a copy of the live Android database. It includes the framework's `android_metadata (locale TEXT)` table, and habit ids reflect creation history. | No `android_metadata`. Habit ids are `1..n` in list order. Schema, `user_version` 26 and rows are otherwise identical. | Android creates `android_metadata` itself whenever it opens a database. Ids only link `Repetitions` to `Habits` and don't survive an import. Test: `loop_db_export.rs::exported_file_is_a_v26_loop_database`. |
