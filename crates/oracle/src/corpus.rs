//! Committed oracle cases (`fixtures/oracle/`): a scenario plus the harness's raw
//! responses, replayable without a JVM (tier T1).
//!
//! Layout: `fixtures/oracle/s<seed>/<index>.json.gz` (generated corpus, gzip'd
//! compact JSON), `fixtures/oracle/regressions/*.json` (minimised failures,
//! pretty JSON), `fixtures/oracle/upstream/*.json.gz` (hand-written scenarios that
//! replay upstream tests).

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use flate2::Compression;
use flate2::GzBuilder;
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::compare::{Report, Tolerance, compare_compute, compare_csv};
use crate::implementation::{Implementation, is_unimplemented};
use crate::schema::{Op, Response, SCHEMA_VERSION, Scenario};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Case {
    pub schema_version: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<u64>,
    /// Free text, e.g. the first mismatch that made this a regression case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub scenario: Scenario,
    /// Raw harness responses exactly as emitted, keyed by op name.
    pub expected: BTreeMap<String, Value>,
}

impl Case {
    pub fn new(name: String, scenario: Scenario) -> Self {
        Case {
            schema_version: SCHEMA_VERSION,
            name,
            seed: None,
            index: None,
            note: None,
            scenario,
            expected: BTreeMap::new(),
        }
    }

    /// The typed response for `op`, if recorded.
    pub fn response(&self, op: Op) -> Result<Option<Response>> {
        self.expected
            .get(op.as_str())
            .map(|raw| {
                serde_json::from_value::<Response>(raw.clone()).with_context(|| {
                    format!(
                        "case {}: {} response does not match the schema",
                        self.name,
                        op.as_str()
                    )
                })
            })
            .transpose()
    }

    pub fn read(path: &Path) -> Result<Case> {
        let bytes = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        let json = if is_gz(path) {
            let mut s = Vec::new();
            GzDecoder::new(&bytes[..])
                .read_to_end(&mut s)
                .with_context(|| format!("gunzip {}", path.display()))?;
            s
        } else {
            bytes
        };
        let case: Case =
            serde_json::from_slice(&json).with_context(|| format!("parsing {}", path.display()))?;
        if case.schema_version != SCHEMA_VERSION {
            bail!(
                "{}: schema {} but this runner speaks {SCHEMA_VERSION}; regenerate the corpus",
                path.display(),
                case.schema_version
            );
        }
        Ok(case)
    }

    /// Writes gzip'd compact JSON for `*.gz`, pretty JSON otherwise. Output is a
    /// pure function of the case (gzip mtime 0, fixed level).
    pub fn write(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let bytes = if is_gz(path) {
            let json = serde_json::to_vec(self)?;
            let mut gz = GzBuilder::new()
                .mtime(0)
                .write(Vec::new(), Compression::best());
            gz.write_all(&json)?;
            gz.finish()?
        } else {
            let mut json = serde_json::to_vec_pretty(self)?;
            json.push(b'\n');
            json
        };
        fs::write(path, bytes).with_context(|| format!("writing {}", path.display()))
    }
}

fn is_gz(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "gz")
}

/// Every case file (`*.json`, `*.json.gz`) under `dir`, recursively, sorted.
pub fn case_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d).with_context(|| format!("listing {}", d.display()))? {
            let path = entry?.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.to_string_lossy().ends_with(".json")
                || path.to_string_lossy().ends_with(".json.gz")
            {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Outcome of comparing one op of one case.
#[derive(Debug)]
pub enum Outcome {
    Match,
    Mismatch(Report),
    Unimplemented,
    Error(anyhow::Error),
}

impl Outcome {
    pub fn label(&self) -> &'static str {
        match self {
            Outcome::Match => "match",
            Outcome::Mismatch(_) => "mismatch",
            Outcome::Unimplemented => "unimplemented",
            Outcome::Error(_) => "error",
        }
    }
}

fn outcome<T>(result: Result<T>, compare: impl FnOnce(T) -> Report) -> Outcome {
    match result {
        Ok(actual) => {
            let report = compare(actual);
            if report.is_empty() {
                Outcome::Match
            } else {
                Outcome::Mismatch(report)
            }
        }
        Err(e) if is_unimplemented(&e) => Outcome::Unimplemented,
        Err(e) => Outcome::Error(e),
    }
}

/// Compares `imp` against an expected `compute` response.
pub fn check_compute(
    imp: &dyn Implementation,
    scenario: &Scenario,
    expected: &Response,
    tol: Tolerance,
) -> Outcome {
    let Some(expected) = expected.compute.as_ref() else {
        return Outcome::Error(anyhow::anyhow!("expected response has no compute payload"));
    };
    outcome(imp.compute(scenario), |actual| {
        compare_compute(expected, &actual, tol)
    })
}

/// Compares `imp` against an expected `csvExport` response.
pub fn check_csv(imp: &dyn Implementation, scenario: &Scenario, expected: &Response) -> Outcome {
    let Some(expected) = expected.csv_export.as_ref() else {
        return Outcome::Error(anyhow::anyhow!(
            "expected response has no csvExport payload"
        ));
    };
    outcome(imp.csv_export(scenario), |actual| {
        compare_csv(expected, &actual)
    })
}

/// Replays one recorded case: every recorded op the runner knows how to check.
pub fn replay_case(
    imp: &dyn Implementation,
    case: &Case,
    tol: Tolerance,
) -> Result<Vec<(Op, Outcome)>> {
    let mut out = Vec::new();
    if let Some(expected) = case.response(Op::Compute)? {
        out.push((
            Op::Compute,
            check_compute(imp, &case.scenario, &expected, tol),
        ));
    }
    if let Some(expected) = case.response(Op::CsvExport)? {
        out.push((Op::CsvExport, check_csv(imp, &case.scenario, &expected)));
    }
    Ok(out)
}
