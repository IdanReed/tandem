//! The binary's log output: on stderr, plain when piped, colour or JSON on
//! request, nothing on stdout.

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::Value;

/// The server, started with `extra` on top of a minimal environment.
fn spawn(extra: &[(&str, &str)], dir: &tempfile::TempDir) -> Child {
    Command::new(env!("CARGO_BIN_EXE_habits-server"))
        .env_clear()
        .env("HABITS_DB", dir.path().join("server.db"))
        .env("HABITS_LISTEN", "127.0.0.1:0")
        .env(
            "HABITS_OIDC_ISSUER",
            "http://127.0.0.1:9/application/o/tandem/",
        )
        .env("HABITS_OIDC_AUDIENCE", "tandem")
        .envs(extra.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the server binary starts")
}

/// stderr up to the "listening" line, then the server is killed; and stdout.
fn startup_output(extra: &[(&str, &str)]) -> (Vec<String>, String) {
    let dir = tempfile::tempdir().unwrap();
    let mut child = spawn(extra, &dir);
    let stderr = child.stderr.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines() {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut lines = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(Ok(line)) => {
                let done = line.contains("listening");
                lines.push(line);
                if done {
                    break;
                }
            }
            _ => panic!("no \"listening\" line; stderr so far: {lines:#?}"),
        }
    }
    child.kill().unwrap();
    child.wait().unwrap();
    let mut stdout = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut stdout)
        .unwrap();
    (lines, stdout)
}

#[test]
fn piped_logs_are_plain_text_on_stderr() {
    let (lines, stdout) = startup_output(&[]);
    assert!(stdout.is_empty(), "logs on stdout: {stdout:?}");
    assert!(
        lines.iter().all(|l| !l.contains('\u{1b}')),
        "ANSI codes in piped logs: {lines:#?}"
    );
    assert!(lines.iter().any(|l| l.contains("database opened")));
    // NO_COLOR is honoured the same way.
    let (lines, _) = startup_output(&[("NO_COLOR", "1")]);
    assert!(lines.iter().all(|l| !l.contains('\u{1b}')));
}

#[test]
fn colour_can_be_forced() {
    let (lines, _) = startup_output(&[("HABITS_LOG_COLOR", "always")]);
    assert!(
        lines.iter().any(|l| l.contains("\u{1b}[")),
        "no ANSI codes: {lines:#?}"
    );
}

#[test]
fn json_logs_are_one_object_per_line() {
    let (lines, stdout) = startup_output(&[
        ("HABITS_LOG_FORMAT", "json"),
        ("HABITS_LOG_COLOR", "always"),
    ]);
    assert!(stdout.is_empty());
    let events: Vec<Value> = lines
        .iter()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{l:?}: {e}")))
        .collect();
    for e in &events {
        assert!(e["timestamp"].is_string() && e["level"].is_string(), "{e}");
    }
    let opened = events
        .iter()
        .find(|e| e["message"] == "database opened")
        .expect("the startup event");
    assert_eq!(opened["server_id"].as_str().map(str::len), Some(32));
    let listening = events.last().unwrap();
    assert_eq!(listening["message"], "habits-server listening");
    assert!(
        listening["addr"]
            .as_str()
            .unwrap()
            .starts_with("127.0.0.1:")
    );
}

#[test]
fn a_bad_log_setting_stops_the_server() {
    let dir = tempfile::tempdir().unwrap();
    for (var, value) in [("HABITS_LOG_FORMAT", "xml"), ("HABITS_LOG_COLOR", "yes")] {
        let out = spawn(&[(var, value)], &dir).wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{var}={value}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains(var), "{stderr}");
    }
}
