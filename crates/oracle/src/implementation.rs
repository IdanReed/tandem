//! What the oracle diffs against: [`Implementation`], implemented for
//! `habits-domain` in [`crate::domain`] and returned by [`default_impl`]; see
//! docs/oracle.md.

use std::fmt;
use std::path::Path;
use std::sync::Mutex;

use anyhow::{Context, Result};

use crate::harness::Harness;
use crate::schema::{ComputeResult, CsvExportResult, DbImportResult, Op, Scenario};

/// Returned by an implementation for operations it does not support yet. The
/// diff runner counts these separately from mismatches and errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unimplemented(pub &'static str);

impl fmt::Display for Unimplemented {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} is unimplemented", self.0)
    }
}

impl std::error::Error for Unimplemented {}

pub fn is_unimplemented(e: &anyhow::Error) -> bool {
    e.downcast_ref::<Unimplemented>().is_some()
}

/// An implementation of upstream behaviour, compared against the Kotlin harness.
///
/// Each method mirrors one harness op and must return exactly what the harness
/// returns for the same scenario (see `docs/oracle.md` for the meaning of every
/// field). Return [`Unimplemented`] (as an `anyhow::Error`) for ops not ported yet.
pub trait Implementation {
    fn name(&self) -> &str;

    /// True only for the placeholder stub, whose `Unimplemented` answers the
    /// corpus replay test tolerates. Real implementations keep the default.
    fn is_stub(&self) -> bool {
        false
    }

    /// Harness op `compute`.
    fn compute(&self, scenario: &Scenario) -> Result<ComputeResult>;

    /// Harness op `csvExport`.
    fn csv_export(&self, _scenario: &Scenario) -> Result<CsvExportResult> {
        Err(Unimplemented("csv_export").into())
    }

    /// Writes a Loop .db file holding `scenario`'s habits and entries, like
    /// harness op `dbExport`. Only the file's content is compared, by importing
    /// it with upstream's `LoopDBImporter`.
    fn db_export(&self, _scenario: &Scenario, _path: &Path) -> Result<()> {
        Err(Unimplemented("db_export").into())
    }

    /// Imports the Loop .db at `path` into an app that already holds `existing`'s
    /// habits, like harness op `dbImport`.
    fn db_import(&self, _existing: &Scenario, _path: &Path) -> Result<DbImportResult> {
        Err(Unimplemented("db_import").into())
    }
}

/// Every op unimplemented: the placeholder used before M1, kept to exercise
/// the "unimplemented" path.
#[derive(Debug, Default, Clone, Copy)]
pub struct Stub;

impl Implementation for Stub {
    fn name(&self) -> &str {
        "stub"
    }

    fn is_stub(&self) -> bool {
        true
    }

    fn compute(&self, _scenario: &Scenario) -> Result<ComputeResult> {
        Err(Unimplemented("compute").into())
    }
}

/// The implementation the corpus replay test (T1) and `oracle-diff` use by
/// default: `habits-domain` + `habits-io`.
pub fn default_impl() -> Box<dyn Implementation> {
    Box::new(crate::domain::Domain)
}

/// A second, independent harness process: diffing the oracle against itself
/// checks that the harness is deterministic and exercises the whole pipeline.
pub struct SelfOracle {
    harness: Mutex<Harness>,
    mutant: bool,
}

impl SelfOracle {
    pub fn spawn(program: &Path) -> Result<Self> {
        Ok(SelfOracle {
            harness: Mutex::new(Harness::spawn(program)?),
            mutant: false,
        })
    }

    /// The self oracle with one planted bug: computed YES_AUTO entries come back
    /// as NO. A self-test of mismatch reporting, minimisation and regressions.
    pub fn spawn_mutant(program: &Path) -> Result<Self> {
        Ok(SelfOracle {
            mutant: true,
            ..Self::spawn(program)?
        })
    }

    fn call(&self, request: crate::schema::Request) -> Result<crate::schema::Response> {
        let mut harness = self
            .harness
            .lock()
            .map_err(|_| anyhow::anyhow!("harness lock poisoned"))?;
        harness.call(&request)?.response.into_ok()
    }
}

impl Implementation for SelfOracle {
    fn name(&self) -> &str {
        if self.mutant { "self-mutant" } else { "self" }
    }

    fn compute(&self, scenario: &Scenario) -> Result<ComputeResult> {
        let mut result = self
            .call(scenario.request(Op::Compute, "self"))?
            .compute
            .context("compute response without payload")?;
        if self.mutant {
            for entry in result
                .habits
                .iter_mut()
                .flat_map(|h| &mut h.computed_entries)
            {
                if entry.value == crate::schema::value::YES_AUTO {
                    entry.value = crate::schema::value::NO;
                }
            }
        }
        Ok(result)
    }

    fn csv_export(&self, scenario: &Scenario) -> Result<CsvExportResult> {
        self.call(scenario.request(Op::CsvExport, "self"))?
            .csv_export
            .context("csvExport response without payload")
    }

    fn db_export(&self, scenario: &Scenario, path: &Path) -> Result<()> {
        let request = scenario
            .request(Op::DbExport, "self")
            .with_path(path.to_string_lossy());
        self.call(request).map(drop)
    }

    fn db_import(&self, existing: &Scenario, path: &Path) -> Result<DbImportResult> {
        let request = existing
            .request(Op::DbImport, "self")
            .with_path(path.to_string_lossy());
        self.call(request)?
            .db_import
            .context("dbImport response without payload")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_is_cleanly_unimplemented() {
        let s = crate::strategy::generate(1, 0);
        let stub = Stub;
        let e = stub.compute(&s).unwrap_err();
        assert!(is_unimplemented(&e));
        assert_eq!(e.to_string(), "compute is unimplemented");
        assert!(is_unimplemented(&stub.csv_export(&s).unwrap_err()));
        assert!(is_unimplemented(
            &stub.db_export(&s, Path::new("x")).unwrap_err()
        ));
        assert!(is_unimplemented(
            &stub.db_import(&s, Path::new("x")).unwrap_err()
        ));
        assert!(!is_unimplemented(&anyhow::anyhow!("boom")));
    }
}
