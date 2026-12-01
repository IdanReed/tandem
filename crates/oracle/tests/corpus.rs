//! Tier T1 (no JVM): every committed oracle case parses, its recorded harness
//! output round-trips exactly through the serde schema, and habits-domain
//! reproduces it.

use std::path::PathBuf;

use habits_oracle::compare::Tolerance;
use habits_oracle::corpus::{Case, Outcome, case_files, replay_case};
use habits_oracle::domain::Domain;
use habits_oracle::runner::CSV_EVERY;
use habits_oracle::schema::{Op, Response};
use habits_oracle::{Implementation, default_impl};

/// `gen-corpus --cases 200 --seed 1` writes this many; deleting cases must fail loudly.
const MIN_CASES: usize = 200;

fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/oracle")
}

fn cases() -> Vec<(PathBuf, Case)> {
    let files = case_files(&corpus_dir()).expect("fixtures/oracle exists");
    files
        .into_iter()
        .map(|f| {
            let case = Case::read(&f).unwrap_or_else(|e| panic!("{}: {e:#}", f.display()));
            (f, case)
        })
        .collect()
}

#[test]
fn every_case_parses_and_round_trips_the_harness_json() {
    let cases = cases();
    assert!(
        cases.len() >= MIN_CASES,
        "only {} oracle cases under fixtures/oracle",
        cases.len()
    );
    let mut responses = std::collections::BTreeMap::<String, usize>::new();
    for (file, case) in &cases {
        assert!(
            !case.expected.is_empty(),
            "{}: no recorded responses",
            file.display()
        );
        for (op_name, raw) in &case.expected {
            let typed: Response = serde_json::from_value(raw.clone())
                .unwrap_or_else(|e| panic!("{} {op_name}: {e}", file.display()));
            assert!(
                typed.ok,
                "{} {op_name}: recorded a failed response",
                file.display()
            );
            assert_eq!(typed.op.as_str(), op_name, "{}", file.display());
            // Through JSON text, like the harness: to_value would widen the f32
            // overview fields instead of printing their shortest f32 form.
            let back: serde_json::Value =
                serde_json::from_str(&serde_json::to_string(&typed).unwrap()).unwrap();
            assert_eq!(
                &back,
                raw,
                "{} {op_name}: schema does not round-trip the harness JSON",
                file.display()
            );
            *responses.entry(op_name.clone()).or_default() += 1;
        }
        let compute = case
            .response(Op::Compute)
            .unwrap()
            .expect("every case records compute");
        let result = compute.compute.expect("compute payload");
        assert_eq!(
            result.habits.len(),
            case.scenario.habits.len(),
            "{}",
            file.display()
        );
        for (habit, spec) in result.habits.iter().zip(&case.scenario.habits) {
            assert_eq!(habit.uuid, spec.uuid);
            // Upstream recomputes scores up to today + 30.
            assert_eq!(
                habit.scores.to,
                case.scenario.today + 30,
                "{}",
                file.display()
            );
            assert_eq!(
                habit.scores.values.len() as i32,
                habit.scores.to - habit.scores.from + 1
            );
        }
    }
    // Every case records compute; generated cases record csvExport for every
    // CSV_EVERY-th index.
    let count = |op: Op| responses.get(op.as_str()).copied().unwrap_or(0);
    assert!(count(Op::Compute) >= MIN_CASES, "{responses:?}");
    assert!(
        count(Op::CsvExport) >= MIN_CASES / CSV_EVERY as usize,
        "{responses:?}"
    );
}

/// Replays every recorded check through `imp`; returns (matched, failures).
fn replay_all(imp: &dyn Implementation) -> (usize, Vec<String>) {
    let tol = Tolerance::default();
    let mut failures = Vec::new();
    let mut compared = 0;
    for (file, case) in cases() {
        for (op, outcome) in replay_case(imp, &case, tol).unwrap() {
            match outcome {
                Outcome::Match => compared += 1,
                other => failures.push(format!(
                    "{} {}: {}",
                    file.display(),
                    op.as_str(),
                    describe(&other)
                )),
            }
        }
    }
    (compared, failures)
}

/// T1's oracle gate: habits-domain + habits-io reproduce every committed
/// upstream answer (compute for every case, csvExport where recorded),
/// without a JVM. Unimplemented counts as a failure.
#[test]
fn corpus_replays_through_habits_domain() {
    let (compared, failures) = replay_all(&Domain);
    assert!(
        failures.is_empty(),
        "{} of the replayed checks failed against habits-domain ({compared} matched):\n{}",
        failures.len(),
        failures
            .iter()
            .take(10)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(compared >= MIN_CASES + MIN_CASES / CSV_EVERY as usize);
}

#[test]
fn default_implementation_is_habits_domain() {
    let imp = default_impl();
    assert_eq!(imp.name(), Domain.name());
    assert!(!imp.is_stub());
}

fn describe(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Mismatch(report) => report.to_string(),
        Outcome::Error(e) => format!("error: {e:#}"),
        other => other.label().to_string(),
    }
}
