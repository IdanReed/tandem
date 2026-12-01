//! A running `oracle-kotlin` process: one JVM, JSON Lines in and out.

use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use anyhow::{Context, Result, anyhow, bail, ensure};
use serde_json::Value;

use crate::schema::{Request, Response, SCHEMA_VERSION};

/// Environment variable naming the harness executable (`nix run .#oracle-diff`
/// sets it to the Nix-built `oracle-kotlin`).
pub const HARNESS_ENV: &str = "ORACLE_HARNESS";

/// Resolves the harness executable from `--harness` or `$ORACLE_HARNESS`.
pub fn harness_path(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(p) = explicit {
        return Ok(p.to_path_buf());
    }
    std::env::var_os(HARNESS_ENV).map(PathBuf::from).ok_or_else(|| {
        anyhow!("no harness: pass --harness PATH or set {HARNESS_ENV} (nix run .#oracle-diff does this)")
    })
}

/// A harness response together with the exact JSON it was parsed from.
#[derive(Debug, Clone)]
pub struct Reply {
    pub raw: Value,
    pub response: Response,
}

pub struct Harness {
    child: Child,
    stdin: Option<BufWriter<ChildStdin>>,
    stdout: BufReader<ChildStdout>,
}

impl Harness {
    /// Starts the harness and checks it speaks [`SCHEMA_VERSION`].
    pub fn spawn(program: &Path) -> Result<Self> {
        let mut child = Command::new(program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .with_context(|| format!("starting harness {}", program.display()))?;
        let stdin = BufWriter::new(child.stdin.take().context("harness stdin")?);
        let stdout = BufReader::new(child.stdout.take().context("harness stdout")?);
        let mut harness = Harness {
            child,
            stdin: Some(stdin),
            stdout,
        };
        let info = harness
            .call(&Request::info())?
            .response
            .into_ok()?
            .info
            .context("info response without payload")?;
        ensure!(
            info.schema_version == SCHEMA_VERSION,
            "harness speaks schema {}, this runner {}; rebuild one of them",
            info.schema_version,
            SCHEMA_VERSION
        );
        Ok(harness)
    }

    /// One request, one response.
    pub fn call(&mut self, request: &Request) -> Result<Reply> {
        let line = serde_json::to_string(request)?;
        let stdin = self.stdin.as_mut().context("harness stdin closed")?;
        writeln!(stdin, "{line}")?;
        stdin.flush()?;
        self.read_reply(request)
    }

    /// Many requests, pipelined: a writer thread feeds the JVM while this thread
    /// reads responses, so neither side blocks on a full pipe.
    pub fn batch(&mut self, requests: &[Request]) -> Result<Vec<Reply>> {
        let lines = requests
            .iter()
            .map(serde_json::to_string)
            .collect::<Result<Vec<_>, _>>()?;
        let mut stdin = self.stdin.take().context("harness stdin closed")?;
        let (replies, stdin) = std::thread::scope(|scope| {
            let writer = scope.spawn(move || -> std::io::Result<BufWriter<ChildStdin>> {
                for line in &lines {
                    writeln!(stdin, "{line}")?;
                }
                stdin.flush()?;
                Ok(stdin)
            });
            // Keep reading after a bad reply so the JVM never blocks on a full stdout
            // pipe while the writer is still feeding it.
            let mut replies = Vec::with_capacity(requests.len());
            let mut first_error = None;
            for request in requests {
                match self.read_reply(request) {
                    Ok(reply) => replies.push(reply),
                    Err(e) => {
                        first_error.get_or_insert(e);
                    }
                }
            }
            let replies = match first_error {
                Some(e) => Err(e),
                None => Ok(replies),
            };
            let stdin = writer
                .join()
                .map_err(|_| anyhow!("harness writer thread panicked"));
            (replies, stdin)
        });
        let stdin = stdin.and_then(|written| written.context("writing to the harness"));
        match (replies, stdin) {
            (Ok(replies), Ok(stdin)) => {
                self.stdin = Some(stdin);
                Ok(replies)
            }
            (Err(e), _) | (Ok(_), Err(e)) => Err(e),
        }
    }

    fn read_reply(&mut self, request: &Request) -> Result<Reply> {
        let mut line = String::new();
        let n = self
            .stdout
            .read_line(&mut line)
            .context("reading harness output")?;
        if n == 0 {
            bail!(
                "harness exited before answering {:?} ({:?})",
                request.op,
                request.id
            );
        }
        let raw: Value = serde_json::from_str(&line).context("harness printed invalid JSON")?;
        let response: Response = serde_json::from_value(raw.clone()).with_context(|| {
            format!(
                "harness response does not match the schema: {}",
                truncate(&line, 300)
            )
        })?;
        ensure!(
            response.id == request.id && response.op == request.op,
            "harness answered {:?}/{:?} to {:?}/{:?}",
            response.op,
            response.id,
            request.op,
            request.id
        );
        Ok(Reply { raw, response })
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        drop(self.stdin.take());
        let _ = self.child.wait();
    }
}

fn truncate(s: &str, max: usize) -> &str {
    match s.char_indices().nth(max) {
        Some((i, _)) => &s[..i],
        None => s,
    }
}
