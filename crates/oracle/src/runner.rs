//! `gen-corpus` and `diff`: generated scenarios streamed through one harness JVM.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::compare::{Tolerance, compare_db_import};
use crate::corpus::{Case, Outcome, check_compute, check_csv};
use crate::harness::{Harness, Reply};
use crate::implementation::{Implementation, is_unimplemented};
use crate::schema::{DbImportResult, Op, Request, Response, Scenario};
use crate::shrink::minimize;
use crate::strategy::generate;

/// Scenarios per pipelined harness batch.
pub const CHUNK: u64 = 32;

fn case_requests(scenario: &Scenario, index: u64) -> [Request; 2] {
    [
        scenario.request(Op::Compute, format!("{index}")),
        scenario.request(Op::CsvExport, format!("{index}")),
    ]
}

fn expect_ok(reply: &Reply, scenario_desc: &str) -> Result<()> {
    if !reply.response.ok {
        bail!(
            "upstream rejected {scenario_desc} ({}): {}",
            reply.response.op.as_str(),
            reply.response.error.as_deref().unwrap_or("?")
        );
    }
    Ok(())
}

/// Corpus cases record `csvExport` only when `index % CSV_EVERY == 0`, to keep
/// the committed corpus small (CSV files restate scores and entries); `diff`
/// still checks CSV on every case.
pub const CSV_EVERY: u64 = 4;

/// Writes `count` cases of `seed` to `<out>/s<seed>/<index>.json.gz`, replacing
/// whatever case files that directory held. Returns (cases, total bytes).
pub fn gen_corpus(harness: &mut Harness, seed: u64, count: u64, out: &Path) -> Result<(u64, u64)> {
    let dir = out.join(format!("s{seed}"));
    if dir.exists() {
        for entry in fs::read_dir(&dir)? {
            let path = entry?.path();
            if path.to_string_lossy().ends_with(".json.gz") {
                fs::remove_file(&path)?;
            }
        }
    }
    let mut bytes = 0u64;
    let mut start = 0u64;
    while start < count {
        let end = (start + CHUNK).min(count);
        let scenarios: Vec<(u64, Scenario)> =
            (start..end).map(|i| (i, generate(seed, i))).collect();
        let requests: Vec<Request> = scenarios
            .iter()
            .flat_map(|(i, s)| case_requests(s, *i))
            .collect();
        let replies = harness.batch(&requests)?;
        for ((index, scenario), pair) in scenarios.into_iter().zip(replies.chunks(2)) {
            for reply in pair {
                expect_ok(reply, &format!("seed {seed} case {index}"))?;
            }
            let mut case = Case::new(format!("s{seed}-{index:05}"), scenario);
            case.seed = Some(seed);
            case.index = Some(index);
            case.expected
                .insert(Op::Compute.as_str().into(), pair[0].raw.clone());
            if index % CSV_EVERY == 0 {
                case.expected
                    .insert(Op::CsvExport.as_str().into(), pair[1].raw.clone());
            }
            let path = dir.join(format!("{index:05}.json.gz"));
            case.write(&path)?;
            bytes += fs::metadata(&path)?.len();
        }
        eprintln!("gen-corpus: {end}/{count}");
        start = end;
    }
    Ok((count, bytes))
}

/// Runs a hand-written scenario through the harness and records it as a case.
pub fn record(
    harness: &mut Harness,
    name: &str,
    scenario: Scenario,
    note: Option<String>,
) -> Result<Case> {
    let replies = harness.batch(&case_requests(&scenario, 0))?;
    for reply in &replies {
        expect_ok(reply, name)?;
    }
    let mut case = Case::new(name.to_string(), scenario);
    case.note = note;
    case.expected
        .insert(Op::Compute.as_str().into(), replies[0].raw.clone());
    case.expected
        .insert(Op::CsvExport.as_str().into(), replies[1].raw.clone());
    Ok(case)
}

#[derive(Debug, Clone)]
pub struct DiffOptions {
    pub seed: u64,
    pub start: u64,
    pub cases: u64,
    pub tolerance: Tolerance,
    /// Run the .db round trips on every n-th case; 0 disables them.
    pub db_every: u64,
    /// Where minimised failing cases go; `None` disables minimisation.
    pub regressions: Option<PathBuf>,
    pub shrink_budget: usize,
    /// How many failing cases to print in full.
    pub show: usize,
}

/// Per-check counts. Checks: compute, csvExport, dbImport (upstream's export
/// read by the implementation), dbExport (the implementation's export read by
/// upstream).
#[derive(Debug, Default, Clone)]
pub struct Summary {
    pub counts: BTreeMap<&'static str, BTreeMap<&'static str, u64>>,
    pub regressions: Vec<PathBuf>,
}

impl Summary {
    pub fn add(&mut self, check: &'static str, outcome: &Outcome) {
        *self
            .counts
            .entry(check)
            .or_default()
            .entry(outcome.label())
            .or_default() += 1;
    }

    pub fn count(&self, label: &str) -> u64 {
        self.counts.values().filter_map(|m| m.get(label)).sum()
    }
}

impl fmt::Display for Summary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (check, m) in &self.counts {
            let n = |l: &str| m.get(l).copied().unwrap_or(0);
            writeln!(
                f,
                "  {check:<10} {:>6} match  {:>6} mismatch  {:>6} unimplemented  {:>6} error",
                n("match"),
                n("mismatch"),
                n("unimplemented"),
                n("error")
            )?;
        }
        for r in &self.regressions {
            writeln!(f, "  regression written: {}", r.display())?;
        }
        Ok(())
    }
}

pub fn diff(
    harness: &mut Harness,
    imp: &dyn Implementation,
    opts: &DiffOptions,
) -> Result<Summary> {
    let mut summary = Summary::default();
    let mut shown = 0usize;
    let end_all = opts.start + opts.cases;
    let mut start = opts.start;
    while start < end_all {
        let end = (start + CHUNK).min(end_all);
        let scenarios: Vec<(u64, Scenario)> =
            (start..end).map(|i| (i, generate(opts.seed, i))).collect();
        let requests: Vec<Request> = scenarios
            .iter()
            .flat_map(|(i, s)| case_requests(s, *i))
            .collect();
        let replies = harness.batch(&requests)?;
        for ((index, scenario), pair) in scenarios.iter().zip(replies.chunks(2)) {
            let desc = format!("seed {} case {index}", opts.seed);
            for reply in pair {
                expect_ok(reply, &desc)?;
            }
            let compute = check_compute(imp, scenario, &pair[0].response, opts.tolerance);
            let csv = check_csv(imp, scenario, &pair[1].response);
            for (check, outcome) in [("compute", &compute), ("csvExport", &csv)] {
                summary.add(check, outcome);
                report_outcome(&desc, check, outcome, &mut shown, opts.show);
            }
            if let Some(dir) = &opts.regressions {
                let failing = [(Op::Compute, &compute), (Op::CsvExport, &csv)]
                    .into_iter()
                    .find(|(_, o)| matches!(o, Outcome::Mismatch(_)));
                if let Some((op, Outcome::Mismatch(report))) = failing {
                    let path =
                        write_regression(harness, imp, opts, *index, scenario, op, report, dir)?;
                    summary.regressions.push(path);
                }
            }
            if opts.db_every > 0 && index % opts.db_every == 0 {
                for (check, outcome) in db_round_trips(harness, imp, scenario, *index)? {
                    summary.add(check, &outcome);
                    report_outcome(&desc, check, &outcome, &mut shown, opts.show);
                }
            }
        }
        eprintln!("diff: {}/{}", end - opts.start, opts.cases);
        start = end;
    }
    Ok(summary)
}

fn report_outcome(desc: &str, check: &str, outcome: &Outcome, shown: &mut usize, limit: usize) {
    match outcome {
        Outcome::Mismatch(report) if *shown < limit => {
            *shown += 1;
            eprintln!("MISMATCH {desc} {check}: {report}");
        }
        Outcome::Error(e) if *shown < limit => {
            *shown += 1;
            eprintln!("ERROR {desc} {check}: {e:#}");
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn write_regression(
    harness: &mut Harness,
    imp: &dyn Implementation,
    opts: &DiffOptions,
    index: u64,
    scenario: &Scenario,
    op: Op,
    report: &crate::compare::Report,
    dir: &Path,
) -> Result<PathBuf> {
    let still_fails = |harness: &mut Harness, s: &Scenario| -> Result<bool> {
        let reply = harness.call(&s.request(op, "shrink"))?;
        if !reply.response.ok {
            return Ok(false); // the candidate is not a valid upstream input
        }
        let outcome = match op {
            Op::Compute => check_compute(imp, s, &reply.response, opts.tolerance),
            _ => check_csv(imp, s, &reply.response),
        };
        Ok(matches!(outcome, Outcome::Mismatch(_)))
    };
    let (small, calls) = minimize(scenario, opts.shrink_budget, |s| still_fails(harness, s))?;
    let mut case = record(harness, "", small, None)?;
    let json = serde_json::to_string(&case.scenario)?;
    case.name = format!("{}-{:016x}", op.as_str(), fnv1a(json.as_bytes()));
    case.seed = Some(opts.seed);
    case.index = Some(index);
    case.note = Some(format!(
        "minimised in {calls} harness calls; first difference before minimising: {}",
        report.first().map(ToString::to_string).unwrap_or_default()
    ));
    let path = dir.join(format!("{}.json", case.name));
    case.write(&path)?;
    Ok(path)
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn temp_db(index: u64, who: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "oracle-diff-{}-{index}-{who}.db",
        std::process::id()
    ))
}

/// Both .db directions, each judged by upstream's LoopDBImporter:
/// - dbImport: upstream's export, imported by the implementation, must equal
///   upstream importing its own export;
/// - dbExport: the implementation's export, imported by upstream, must equal
///   the same.
fn db_round_trips(
    harness: &mut Harness,
    imp: &dyn Implementation,
    scenario: &Scenario,
    index: u64,
) -> Result<Vec<(&'static str, Outcome)>> {
    let empty = Scenario {
        habits: Vec::new(),
        ..scenario.clone()
    };
    let theirs = temp_db(index, "upstream");
    let ours = temp_db(index, "impl");
    let import_by_upstream = |harness: &mut Harness, path: &Path| -> Result<DbImportResult> {
        let reply = harness.call(
            &empty
                .request(Op::DbImport, "db")
                .with_path(path.to_string_lossy()),
        )?;
        reply
            .response
            .into_ok()?
            .db_import
            .context("dbImport without payload")
    };
    let result = (|| -> Result<Vec<(&'static str, Outcome)>> {
        let exported: Response = harness
            .call(
                &scenario
                    .request(Op::DbExport, "db")
                    .with_path(theirs.to_string_lossy()),
            )?
            .response
            .into_ok()?;
        exported.db_export.context("dbExport without payload")?;
        let expected = import_by_upstream(harness, &theirs)?;

        let import = match imp.db_import(&empty, &theirs) {
            Ok(actual) => as_outcome(compare_db_import(&expected, &actual)),
            Err(e) if is_unimplemented(&e) => Outcome::Unimplemented,
            Err(e) => Outcome::Error(e),
        };
        let export = match imp.db_export(scenario, &ours) {
            Ok(()) => match import_by_upstream(harness, &ours) {
                Ok(actual) => as_outcome(compare_db_import(&expected, &actual)),
                Err(e) => Outcome::Error(
                    e.context("upstream could not import the implementation's export"),
                ),
            },
            Err(e) if is_unimplemented(&e) => Outcome::Unimplemented,
            Err(e) => Outcome::Error(e),
        };
        Ok(vec![("dbImport", import), ("dbExport", export)])
    })();
    let _ = fs::remove_file(&theirs);
    let _ = fs::remove_file(&ours);
    result
}

fn as_outcome(report: crate::compare::Report) -> Outcome {
    if report.is_empty() {
        Outcome::Match
    } else {
        Outcome::Mismatch(report)
    }
}
