//! `oracle-diff`: generate the oracle corpus, diff an implementation against
//! upstream uhabits-core, replay committed cases. See docs/oracle.md.
//!
//! Exit codes: 0 everything compared equal; 1 mismatches or implementation
//! errors; 2 the run itself failed (harness, IO); 3 nothing mismatched but some
//! checks were unimplemented (pass --allow-unimplemented to accept that).

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};

use habits_oracle::compare::Tolerance;
use habits_oracle::corpus::{Case, Outcome, case_files, replay_case};
use habits_oracle::domain::Domain;
use habits_oracle::harness::{Harness, harness_path};
use habits_oracle::implementation::{Implementation, SelfOracle, Stub, default_impl};
use habits_oracle::runner::{self, DiffOptions, Summary};
use habits_oracle::schema::Scenario;

#[derive(Parser)]
#[command(
    name = "oracle-diff",
    about = "Differential oracle: habits-domain vs upstream uhabits-core"
)]
struct Cli {
    /// Harness executable (default: $ORACLE_HARNESS, set by `nix run .#oracle-diff`).
    #[arg(long, global = true)]
    harness: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Generate scenarios, record the harness's answers, write case files.
    GenCorpus {
        #[arg(long, default_value_t = 200)]
        cases: u64,
        #[arg(long, default_value_t = 1)]
        seed: u64,
        /// Cases go to <out>/s<seed>/<index>.json.gz (stale files there are removed).
        #[arg(long, default_value = "fixtures/oracle")]
        out: PathBuf,
    },
    /// Stream generated scenarios through the harness and diff an implementation.
    Diff {
        #[arg(long, default_value_t = 100)]
        cases: u64,
        /// Default: derived from the clock and printed, so a run can be repeated.
        #[arg(long)]
        seed: Option<u64>,
        /// First case index (cases are generated independently per index).
        #[arg(long, default_value_t = 0)]
        start: u64,
        /// default (= domain, what T1 replays), domain (habits-domain +
        /// habits-io), stub (nothing implemented), self (a second harness JVM),
        /// or self-mutant (self with a planted bug, to test the failure path).
        #[arg(long = "impl", default_value = "default")]
        implementation: String,
        /// Absolute tolerance for f64 scores; 0 demands bit-exact scores.
        #[arg(long, default_value_t = 1e-12)]
        score_tol: f64,
        /// Run the .db round trips on every n-th case (0 disables).
        #[arg(long, default_value_t = 10)]
        db_every: u64,
        /// Where minimised failing cases are written.
        #[arg(long, default_value = "fixtures/oracle/regressions")]
        regressions: PathBuf,
        /// Do not minimise or write failing cases.
        #[arg(long)]
        no_regressions: bool,
        /// Harness calls allowed per minimisation.
        #[arg(long, default_value_t = 300)]
        shrink_budget: usize,
        /// How many failing checks to print in full.
        #[arg(long, default_value_t = 3)]
        show: usize,
        /// Exit 0 even if some checks are unimplemented.
        #[arg(long)]
        allow_unimplemented: bool,
    },
    /// Replay committed cases against an implementation (no JVM needed).
    Replay {
        #[arg(default_value = "fixtures/oracle")]
        dir: PathBuf,
        #[arg(long = "impl", default_value = "default")]
        implementation: String,
        #[arg(long, default_value_t = 1e-12)]
        score_tol: f64,
        #[arg(long)]
        allow_unimplemented: bool,
    },
    /// Record a hand-written scenario (JSON file) as a case.
    Record {
        #[arg(long)]
        name: String,
        #[arg(long, default_value = "fixtures/oracle/upstream")]
        out: PathBuf,
        #[arg(long)]
        note: Option<String>,
        scenario: PathBuf,
    },
    /// Pretty-print a case file.
    Show { file: PathBuf },
}

fn main() -> ExitCode {
    // `oracle-diff --cases N` (PLAN.md's T4 spelling) means `oracle-diff diff --cases N`.
    let mut args: Vec<String> = std::env::args().collect();
    let subcommands = ["gen-corpus", "diff", "replay", "record", "show", "help"];
    let wants_help = args
        .iter()
        .skip(1)
        .any(|a| ["-h", "--help", "-V", "--version"].contains(&a.as_str()));
    if args.len() > 1 && !wants_help && !args.iter().any(|a| subcommands.contains(&a.as_str())) {
        args.insert(1, "diff".into());
    }
    let cli = Cli::parse_from(args);
    match run(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("oracle-diff: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn implementation(name: &str, harness: Option<&Path>) -> Result<Box<dyn Implementation>> {
    Ok(match name {
        "default" => default_impl(),
        "domain" => Box::new(Domain),
        "stub" => Box::new(Stub),
        "self" => Box::new(SelfOracle::spawn(&harness_path(harness)?)?),
        "self-mutant" => Box::new(SelfOracle::spawn_mutant(&harness_path(harness)?)?),
        other => {
            bail!("unknown implementation {other:?} (default, domain, stub, self, self-mutant)")
        }
    })
}

fn verdict(summary: &Summary, imp: &dyn Implementation, allow_unimplemented: bool) -> ExitCode {
    let (mismatch, error, unimplemented) = (
        summary.count("mismatch"),
        summary.count("error"),
        summary.count("unimplemented"),
    );
    if mismatch + error > 0 {
        println!("FAIL: {mismatch} mismatch(es), {error} error(s)");
        return ExitCode::from(1);
    }
    if unimplemented > 0 {
        let why = if imp.is_stub() {
            " (the stub implementation answers nothing)"
        } else {
            ""
        };
        println!("UNIMPLEMENTED: {unimplemented} check(s) not compared{why}");
        return if allow_unimplemented {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(3)
        };
    }
    println!("OK: every check matched");
    ExitCode::SUCCESS
}

fn run(cli: Cli) -> Result<ExitCode> {
    let harness_arg = cli.harness.as_deref();
    match cli.command {
        Command::GenCorpus { cases, seed, out } => {
            let mut harness = Harness::spawn(&harness_path(harness_arg)?)?;
            let (n, bytes) = runner::gen_corpus(&mut harness, seed, cases, &out)?;
            println!(
                "wrote {n} cases to {} ({:.1} KiB)",
                out.join(format!("s{seed}")).display(),
                bytes as f64 / 1024.0
            );
            Ok(ExitCode::SUCCESS)
        }
        Command::Diff {
            cases,
            seed,
            start,
            implementation: name,
            score_tol,
            db_every,
            regressions,
            no_regressions,
            shrink_budget,
            show,
            allow_unimplemented,
        } => {
            let seed = seed.unwrap_or_else(|| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0)
            });
            let imp = implementation(&name, harness_arg)?;
            let mut harness = Harness::spawn(&harness_path(harness_arg)?)?;
            println!(
                "oracle-diff: impl={} seed={seed} cases {start}..{} score_tol={score_tol:e} db_every={db_every}",
                imp.name(),
                start + cases
            );
            let opts = DiffOptions {
                seed,
                start,
                cases,
                tolerance: Tolerance { score: score_tol },
                db_every,
                regressions: (!no_regressions).then_some(regressions),
                shrink_budget,
                show,
            };
            let summary = runner::diff(&mut harness, imp.as_ref(), &opts)?;
            print!("{summary}");
            Ok(verdict(&summary, imp.as_ref(), allow_unimplemented))
        }
        Command::Replay {
            dir,
            implementation: name,
            score_tol,
            allow_unimplemented,
        } => {
            let imp = implementation(&name, harness_arg)?;
            let mut summary = Summary::default();
            let files = case_files(&dir)?;
            for file in &files {
                let case = Case::read(file)?;
                for (op, outcome) in
                    replay_case(imp.as_ref(), &case, Tolerance { score: score_tol })?
                {
                    if let Outcome::Mismatch(r) = &outcome {
                        eprintln!("MISMATCH {} {}: {r}", file.display(), op.as_str());
                    }
                    if let Outcome::Error(e) = &outcome {
                        eprintln!("ERROR {} {}: {e:#}", file.display(), op.as_str());
                    }
                    summary.add(op.as_str(), &outcome);
                }
            }
            println!(
                "replayed {} case files from {} against {}",
                files.len(),
                dir.display(),
                imp.name()
            );
            print!("{summary}");
            Ok(verdict(&summary, imp.as_ref(), allow_unimplemented))
        }
        Command::Record {
            name,
            out,
            note,
            scenario,
        } => {
            let text = std::fs::read_to_string(&scenario)
                .with_context(|| format!("reading {}", scenario.display()))?;
            let scenario: Scenario = serde_json::from_str(&text).context("parsing the scenario")?;
            let mut harness = Harness::spawn(&harness_path(harness_arg)?)?;
            let case = runner::record(&mut harness, &name, scenario, note)?;
            let path = out.join(format!("{name}.json.gz"));
            case.write(&path)?;
            println!("wrote {}", path.display());
            Ok(ExitCode::SUCCESS)
        }
        Command::Show { file } => {
            let case = Case::read(&file)?;
            println!("{}", serde_json::to_string_pretty(&case)?);
            Ok(ExitCode::SUCCESS)
        }
    }
}
