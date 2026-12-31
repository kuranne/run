//! One-shot local HTTP listener for the Competitive Companion browser extension.
//!
//! Binds strictly to loopback (`127.0.0.1:<port>`, default `10043`), parses one
//! Competitive Companion problem JSON payload, and saves `1.in`/`1.ans`,
//! `2.in`/`2.ans`, ... testcase pairs into `--test-dir` (default: `tests/`).

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::model::error::RunError;
use crate::util::i18n::{t, tf, FluentValue};
use crate::util::output::{Printer, TagColor};

/// Default loopback TCP port used by the Competitive Companion browser extension.
pub const DEFAULT_COMPANION_PORT: u16 = 10043;

/// Maximum accepted HTTP header size (64 KiB).
const MAX_HEADER_BYTES: usize = 64 * 1024;

/// Maximum accepted HTTP JSON body size (16 MiB).
const MAX_BODY_BYTES: usize = 16 * 1024 * 1024;

/// Single sample input/output pair from a Competitive Companion payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionTestCase {
    /// Sample standard input text.
    pub input: String,
    /// Expected sample standard output text.
    pub output: String,
}

/// JSON payload sent via HTTP POST by Competitive Companion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionPayload {
    /// Problem title reported by the judge parser.
    pub name: String,
    /// Contest or platform group (e.g. `Codeforces - Round 900`).
    #[serde(default)]
    pub group: Option<String>,
    /// Source problem URL.
    #[serde(default)]
    pub url: Option<String>,
    /// Problem time limit in milliseconds.
    #[serde(default, rename = "timeLimit")]
    pub time_limit_ms: Option<u64>,
    /// Problem memory limit in megabytes.
    #[serde(default, rename = "memoryLimit")]
    pub memory_limit_mb: Option<u64>,
    /// Sample testcases bundled with the problem statement.
    #[serde(default)]
    pub tests: Vec<CompanionTestCase>,
}

/// Structured summary returned after receiving and saving one problem payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListenSummary {
    /// Received problem name.
    pub problem: String,
    /// Contest/platform group, if provided.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Problem URL, if provided.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Time limit in milliseconds, if provided.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_limit_ms: Option<u64>,
    /// Memory limit in megabytes, if provided.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_limit_mb: Option<u64>,
    /// Destination testcase directory path.
    pub test_dir: String,
    /// Number of testcase pairs saved (`N.in` + `N.ans`).
    pub saved_cases: usize,
    /// Written file paths in natural case order.
    pub files: Vec<String>,
}

/// Read an HTTP request from `stream`, returning `(method, body_bytes)`.
pub fn parse_http_request(stream: &mut TcpStream) -> Result<(String, Vec<u8>), RunError> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;

    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_split = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buf.len() >= MAX_HEADER_BYTES {
            return Err(RunError::config(t("cli-listen-headers-too-large")));
        }
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Err(RunError::config(t("cli-listen-eof-headers")));
        }
        buf.extend_from_slice(&chunk[..n]);
    };

    let header_str = std::str::from_utf8(&buf[..header_split]).map_err(|err| {
        RunError::config(tf(
            "cli-listen-invalid-utf8-headers",
            &[("err", FluentValue::from(err.to_string()))],
        ))
    })?;
    let mut lines = header_str.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let method = request_line
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();

    let mut content_length: Option<usize> = None;
    for line in lines {
        if let Some((name, val)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            let parsed = val.trim().parse::<usize>().map_err(|err| {
                RunError::config(tf(
                    "cli-listen-invalid-content-length",
                    &[("err", FluentValue::from(err.to_string()))],
                ))
            })?;
            content_length = Some(parsed);
        }
    }

    if let Some(len) = content_length
        && len > MAX_BODY_BYTES
    {
        return Err(RunError::config(tf(
            "cli-listen-payload-too-large",
            &[("len", FluentValue::from(len.to_string()))],
        )));
    }

    let mut body = buf[header_split + 4..].to_vec();
    match content_length {
        Some(expected_len) => {
            while body.len() < expected_len {
                let n = stream.read(&mut chunk)?;
                if n == 0 {
                    break;
                }
                body.extend_from_slice(&chunk[..n]);
            }
            body.truncate(expected_len);
        }
        None => {
            while body.len() < MAX_BODY_BYTES {
                let n = stream.read(&mut chunk)?;
                if n == 0 {
                    break;
                }
                body.extend_from_slice(&chunk[..n]);
            }
            body.truncate(MAX_BODY_BYTES);
        }
    }

    Ok((method, body))
}

/// Write Competitive Companion sample testcases (`1.in`/`1.ans`, ...) into `test_dir`.
///
/// Refuses to overwrite existing testcase files unless `force` is `true` (checked
/// upfront before writing any files).
pub fn save_companion_tests(
    payload: &CompanionPayload,
    test_dir: &Path,
    force: bool,
) -> Result<ListenSummary, RunError> {
    if payload.tests.is_empty() {
        return Err(RunError::config(tf(
            "cli-listen-no-tests",
            &[("name", FluentValue::from(payload.name.as_str()))],
        )));
    }

    let mut targets = Vec::with_capacity(payload.tests.len());
    for idx in 1..=payload.tests.len() {
        let in_path = test_dir.join(format!("{idx}.in"));
        let ans_path = test_dir.join(format!("{idx}.ans"));
        if !force {
            for candidate in [&in_path, &ans_path] {
                if candidate.exists() {
                    let path_str = candidate.display().to_string();
                    return Err(RunError::config(tf(
                        "cli-listen-file-exists",
                        &[("path", FluentValue::from(path_str))],
                    )));
                }
            }
        }
        targets.push((in_path, ans_path));
    }

    fs::create_dir_all(test_dir)?;

    let mut files = Vec::with_capacity(targets.len() * 2);
    for (case, (in_path, ans_path)) in payload.tests.iter().zip(targets.iter()) {
        fs::write(in_path, &case.input)?;
        fs::write(ans_path, &case.output)?;
        files.push(in_path.display().to_string());
        files.push(ans_path.display().to_string());
    }

    Ok(ListenSummary {
        problem: payload.name.clone(),
        group: payload.group.clone(),
        url: payload.url.clone(),
        time_limit_ms: payload.time_limit_ms,
        memory_limit_mb: payload.memory_limit_mb,
        test_dir: test_dir.display().to_string(),
        saved_cases: payload.tests.len(),
        files,
    })
}

/// Send an HTTP status response with `Connection: close`.
fn write_http_response(stream: &mut TcpStream, status_line: &str) {
    let response = format!("{status_line}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

/// Accept connections on an already-bound `listener` until one Competitive Companion POST payload is saved.
pub fn listen_once_on_listener(
    listener: TcpListener,
    port: u16,
    test_dir: &Path,
    force: bool,
    printer: Printer,
    json_mode: bool,
) -> Result<ListenSummary, RunError> {
    if !json_mode {
        let port_str = port.to_string();
        let td_str = test_dir.display().to_string();
        printer.info(&tf(
            "cli-listen-listening",
            &[
                ("port", FluentValue::from(port_str)),
                ("test_dir", FluentValue::from(td_str)),
            ],
        ));
    }

    for incoming in listener.incoming() {
        let mut stream = incoming?;
        let (method, body) = parse_http_request(&mut stream)?;
        if method != "POST" {
            write_http_response(&mut stream, "HTTP/1.1 200 OK");
            continue;
        }

        let payload: CompanionPayload = match serde_json::from_slice(&body) {
            Ok(parsed) => parsed,
            Err(err) => {
                write_http_response(&mut stream, "HTTP/1.1 400 Bad Request");
                return Err(RunError::config(tf(
                    "cli-listen-invalid-json",
                    &[("err", FluentValue::from(err.to_string()))],
                )));
            }
        };

        write_http_response(&mut stream, "HTTP/1.1 200 OK");
        let summary = save_companion_tests(&payload, test_dir, force)?;

        if !json_mode {
            let title = match summary.group {
                Some(ref grp) if !grp.is_empty() => format!("{} ({grp})", summary.problem),
                _ => summary.problem.clone(),
            };
            printer.action("LISTEN", &title, TagColor::Cyan);

            let mut limits = Vec::new();
            if let Some(ms) = summary.time_limit_ms {
                limits.push(tf(
                    "cli-listen-time-limit",
                    &[("ms", FluentValue::from(ms.to_string()))],
                ));
            }
            if let Some(mb) = summary.memory_limit_mb {
                limits.push(tf(
                    "cli-listen-memory-limit",
                    &[("mb", FluentValue::from(mb.to_string()))],
                ));
            }
            if !limits.is_empty() {
                printer.info(&limits.join(" | "));
            }
            printer.status(
                "PASS",
                &tf(
                    "cli-listen-saved",
                    &[
                        ("count", FluentValue::from(summary.saved_cases.to_string())),
                        ("test_dir", FluentValue::from(summary.test_dir.as_str())),
                    ],
                ),
                TagColor::Green,
            );
        }

        return Ok(summary);
    }

    Err(RunError::config(t("cli-listen-closed")))
}

/// Bind `127.0.0.1:<port>` and listen for one Competitive Companion problem payload.
pub fn listen_once(
    port: u16,
    test_dir: &Path,
    force: bool,
    printer: Printer,
    json_mode: bool,
) -> Result<ListenSummary, RunError> {
    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|err| {
        RunError::config(tf(
            "cli-listen-bind-failed",
            &[
                ("port", FluentValue::from(port.to_string())),
                ("err", FluentValue::from(err.to_string())),
            ],
        ))
    })?;
    listen_once_on_listener(listener, port, test_dir, force, printer, json_mode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::output::{Colors, Verbosity};

    fn sample_payload() -> CompanionPayload {
        CompanionPayload {
            name: "A. Watermelon".to_string(),
            group: Some("Codeforces Beta Round 4".to_string()),
            url: Some("https://codeforces.com/problemset/problem/4/A".to_string()),
            time_limit_ms: Some(1000),
            memory_limit_mb: Some(64),
            tests: vec![
                CompanionTestCase {
                    input: "8\n".to_string(),
                    output: "YES\n".to_string(),
                },
                CompanionTestCase {
                    input: "3\n".to_string(),
                    output: "NO\n".to_string(),
                },
            ],
        }
    }

    #[test]
    fn test_save_companion_tests_creates_pairs_and_blocks_overwrite_without_force() {
        let dir = std::env::temp_dir().join(format!("run_listen_save_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        let payload = sample_payload();
        let summary = save_companion_tests(&payload, &dir, false).expect("save tests");
        assert_eq!(summary.saved_cases, 2);
        assert_eq!(fs::read_to_string(dir.join("1.in")).unwrap(), "8\n");
        assert_eq!(fs::read_to_string(dir.join("1.ans")).unwrap(), "YES\n");
        assert_eq!(fs::read_to_string(dir.join("2.in")).unwrap(), "3\n");
        assert_eq!(fs::read_to_string(dir.join("2.ans")).unwrap(), "NO\n");

        let err = save_companion_tests(&payload, &dir, false).unwrap_err();
        assert!(err.to_string().contains("--force"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_save_companion_tests_overwrites_with_force() {
        let dir = std::env::temp_dir().join(format!("run_listen_force_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("1.in"), "old\n").unwrap();

        let payload = sample_payload();
        let summary = save_companion_tests(&payload, &dir, true).expect("overwrite tests");
        assert_eq!(summary.saved_cases, 2);
        assert_eq!(fs::read_to_string(dir.join("1.in")).unwrap(), "8\n");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_listen_once_loopback_http_post() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        let dir = std::env::temp_dir().join(format!("run_listen_http_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        let body = serde_json::to_string(&sample_payload()).unwrap();
        let handle = std::thread::spawn(move || {
            let mut client = TcpStream::connect(("127.0.0.1", port)).expect("connect");
            let req = format!(
                "POST / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            client.write_all(req.as_bytes()).unwrap();
            client.flush().unwrap();
            let mut resp = String::new();
            client.read_to_string(&mut resp).unwrap();
            resp
        });

        let printer = Printer::with_colors(Verbosity::Quiet, Colors::new(false));
        let summary = listen_once_on_listener(listener, port, &dir, true, printer, true)
            .expect("listen_once_on_listener");
        let resp = handle.join().expect("client thread");

        assert!(resp.starts_with("HTTP/1.1 200 OK"));
        assert_eq!(summary.problem, "A. Watermelon");
        assert_eq!(summary.time_limit_ms, Some(1000));
        assert_eq!(summary.memory_limit_mb, Some(64));
        assert_eq!(fs::read_to_string(dir.join("1.in")).unwrap(), "8\n");
        assert_eq!(fs::read_to_string(dir.join("2.ans")).unwrap(), "NO\n");

        let _ = fs::remove_dir_all(&dir);
    }
}
