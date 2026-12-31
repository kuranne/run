//! Machine-readable JSON report schema (`--json`), compact compaction, and NDJSON events (`--jsonl`).

use serde::Serialize;

use crate::model::options::BenchStats;
use crate::util::output::UiEvent;

/// Compilation step telemetry inside [`JsonReport`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CompileReport {
    /// Compilation wall-clock duration in seconds.
    pub duration_secs: f64,
    /// Peak resident memory in bytes during compilation, if harvested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peak_memory_bytes: Option<u64>,
    /// Whether a cached build artifact was reused.
    pub cached: bool,
}

/// Runtime execution telemetry and captured output inside [`JsonReport`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunReport {
    /// Execution wall-clock duration in seconds.
    pub duration_secs: f64,
    /// Peak resident memory in bytes during execution, if harvested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peak_memory_bytes: Option<u64>,
    /// Captured child standard output.
    pub stdout: String,
    /// Captured child standard error.
    pub stderr: String,
    /// Whether execution timed out.
    pub timed_out: bool,
    /// Whether execution exceeded `--mem-limit`.
    pub memory_limit_exceeded: bool,
    /// Whether captured stdout/stderr was truncated by `--max-output`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

/// Truncate `text` to at most `max_bytes` (preserving UTF-8 char boundaries) with head + tail preview.
pub fn truncate_head_tail(text: &str, max_bytes: usize) -> (String, bool) {
    if max_bytes == 0 || text.len() <= max_bytes {
        return (text.to_string(), false);
    }
    let omitted = text.len().saturating_sub(max_bytes);
    let half = max_bytes / 2;
    let mut head_end = half.min(text.len());
    while head_end > 0 && !text.is_char_boundary(head_end) {
        head_end -= 1;
    }
    let mut tail_start = text.len().saturating_sub(max_bytes - head_end);
    while tail_start < text.len() && !text.is_char_boundary(tail_start) {
        tail_start += 1;
    }
    if tail_start <= head_end {
        return (text.to_string(), false);
    }
    let out = format!(
        "{}\n... [truncated {omitted} bytes] ...\n{}",
        &text[..head_end],
        &text[tail_start..]
    );
    (out, true)
}

/// Single `--test-dir` case outcome inside [`TestSuiteReport`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TestCaseReport {
    /// Input file name (e.g. `1.in`).
    pub name: String,
    /// Whether the testcase passed.
    pub passed: bool,
    /// Elapsed wall-clock duration in seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<f64>,
    /// Peak resident memory in bytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peak_memory_bytes: Option<u64>,
    /// Expected output content.
    pub expected: String,
    /// Captured actual output content.
    pub actual: String,
}

/// Aggregated `--test-dir` suite report inside [`JsonReport`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TestSuiteReport {
    /// Total number of executed test cases.
    pub total: usize,
    /// Number of passing test cases.
    pub passed: usize,
    /// Number of failing test cases.
    pub failed: usize,
    /// Per-case results.
    pub cases: Vec<TestCaseReport>,
}

/// Differential fuzzing (`--stress`) summary inside [`JsonReport`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StressReport {
    /// Total requested iterations.
    pub runs: usize,
    /// Starting seed.
    pub start_seed: u64,
    /// Whether all iterations passed.
    pub passed: bool,
    /// 1-based failing iteration index, if failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed_iteration: Option<usize>,
    /// Failing seed, if failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed_seed: Option<u64>,
    /// Saved `fail.in` path, if failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fail_in: Option<String>,
    /// Saved `expected.out` path, if failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_out: Option<String>,
    /// Saved `actual.out` path, if failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual_out: Option<String>,
}

/// Truncate `text` to at most `max_chars` UTF-8 scalar values with head + tail preview.
pub fn truncate_chars_head_tail(text: &str, max_chars: usize) -> (String, bool) {
    if max_chars == 0 {
        return (text.to_string(), false);
    }
    let total_chars = text.chars().count();
    if total_chars <= max_chars {
        return (text.to_string(), false);
    }
    let omitted = total_chars.saturating_sub(max_chars);
    let half = max_chars / 2;
    let tail_chars = max_chars - half;
    let head_end = if half == 0 {
        0
    } else {
        text.char_indices()
            .nth(half)
            .map_or(text.len(), |(idx, _)| idx)
    };
    let tail_start = if tail_chars == 0 {
        text.len()
    } else {
        text.char_indices()
            .nth(total_chars.saturating_sub(tail_chars))
            .map_or(0, |(idx, _)| idx)
    };
    if tail_start <= head_end {
        return (text.to_string(), false);
    }
    let out = format!(
        "{}\n... [truncated {omitted} chars] ...\n{}",
        &text[..head_end],
        &text[tail_start..]
    );
    (out, true)
}

/// Extract a concise single-line summary (last non-empty line, optionally truncated).
pub fn last_non_empty_line(text: &str, max_chars: usize) -> Option<String> {
    let line = text.lines().rev().find(|l| !l.trim().is_empty())?.trim();
    if line.is_empty() {
        return None;
    }
    if max_chars > 0 {
        Some(truncate_chars_head_tail(line, max_chars).0)
    } else {
        Some(line.to_string())
    }
}

/// Per-stage execution telemetry emitted for `[tasks]` DAG runs inside [`JsonReport`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TaskStageReport {
    /// Task name as defined in `Run.toml`.
    pub name: String,
    /// `true` if the stage succeeded or was skipped.
    pub ok: bool,
    /// `true` if the stage was skipped (e.g. platform mismatch or up-to-date).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub skipped: bool,
    /// Skip reason (`"platform"` or `"up_to_date"`), when skipped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skip_reason: Option<String>,
    /// Stage wall-clock duration in seconds.
    pub duration_secs: f64,
    /// Peak resident memory observed during this stage, if harvested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peak_memory_bytes: Option<u64>,
    /// Concise single-line stage summary (last non-empty output line).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Captured standard output for this stage.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stdout: Option<String>,
    /// Captured standard error for this stage.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stderr: Option<String>,
    /// Error message when the stage failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Whether captured stdout/stderr was truncated.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

/// Streaming newline-delimited JSON event emitted when `--jsonl` is enabled.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum JsonlEvent {
    /// A DAG task stage began executing.
    TaskStart {
        /// Milliseconds since Unix epoch.
        ts_ms: u64,
        /// Task name.
        name: String,
        /// Direct dependency task names.
        deps: Vec<String>,
    },
    /// A DAG task stage was skipped.
    TaskSkip {
        /// Milliseconds since Unix epoch.
        ts_ms: u64,
        /// Task name.
        name: String,
        /// Reason for skipping (`"platform"` or `"up_to_date"`).
        reason: String,
    },
    /// A DAG task stage finished executing.
    TaskDone {
        /// Milliseconds since Unix epoch.
        ts_ms: u64,
        /// Task name.
        name: String,
        /// Whether the stage succeeded.
        ok: bool,
        /// Wall-clock duration in seconds.
        duration_secs: f64,
        /// Peak resident memory in bytes, if available.
        #[serde(skip_serializing_if = "Option::is_none")]
        peak_memory_bytes: Option<u64>,
        /// Single-line summary (last non-empty line), if available.
        #[serde(skip_serializing_if = "Option::is_none")]
        summary: Option<String>,
        /// Error message when the stage failed.
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    /// Compilation step completed.
    CompileDone {
        /// Milliseconds since Unix epoch.
        ts_ms: u64,
        /// Compilation duration in seconds.
        duration_secs: f64,
        /// Peak resident memory in bytes, if available.
        #[serde(skip_serializing_if = "Option::is_none")]
        peak_memory_bytes: Option<u64>,
        /// Whether a cached build artifact was reused.
        cached: bool,
    },
    /// Single runtime execution completed.
    RunDone {
        /// Milliseconds since Unix epoch.
        ts_ms: u64,
        /// Execution duration in seconds.
        duration_secs: f64,
        /// Peak resident memory in bytes, if available.
        #[serde(skip_serializing_if = "Option::is_none")]
        peak_memory_bytes: Option<u64>,
        /// Whether execution timed out.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        timed_out: bool,
        /// Whether execution exceeded `--mem-limit`.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        memory_limit_exceeded: bool,
        /// Optional summary or truncated stdout snippet.
        #[serde(skip_serializing_if = "Option::is_none")]
        summary: Option<String>,
    },
    /// Single `--test-dir` case completed.
    TestCase {
        /// Milliseconds since Unix epoch.
        ts_ms: u64,
        /// Testcase name.
        name: String,
        /// Whether the testcase passed.
        passed: bool,
        /// Elapsed duration in seconds, if recorded.
        #[serde(skip_serializing_if = "Option::is_none")]
        duration_secs: Option<f64>,
        /// Peak resident memory in bytes, if recorded.
        #[serde(skip_serializing_if = "Option::is_none")]
        peak_memory_bytes: Option<u64>,
    },
    /// Micro-benchmark suite finished.
    BenchDone {
        /// Milliseconds since Unix epoch.
        ts_ms: u64,
        /// Aggregated benchmark statistics.
        bench: BenchStats,
    },
    /// Differential stress testing finished.
    StressDone {
        /// Milliseconds since Unix epoch.
        ts_ms: u64,
        /// Stress test summary.
        stress: StressReport,
    },
    /// Non-fatal warning message.
    Warning {
        /// Milliseconds since Unix epoch.
        ts_ms: u64,
        /// Warning message text.
        message: String,
    },
    /// Fatal or execution error message.
    Error {
        /// Milliseconds since Unix epoch.
        ts_ms: u64,
        /// Error message text.
        message: String,
    },
    /// Final report summary emitted at process exit.
    Summary {
        /// Milliseconds since Unix epoch.
        ts_ms: u64,
        /// Final JSON report payload (compact or full depending on `--compact`).
        report: serde_json::Value,
    },
}

impl JsonlEvent {
    /// Convert a [`UiEvent`] into a streaming [`JsonlEvent`], if it maps to one.
    pub fn from_ui_event(
        ev: &UiEvent,
        ts_ms: u64,
        compact: bool,
        max_chars: Option<usize>,
    ) -> Option<Self> {
        let cap = max_chars.unwrap_or(if compact { 500 } else { 0 });
        let clip_opt = |s: &str| {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else if cap > 0 {
                Some(truncate_chars_head_tail(trimmed, cap).0)
            } else {
                Some(trimmed.to_string())
            }
        };

        match ev {
            UiEvent::TaskStart { name, deps } => Some(Self::TaskStart {
                ts_ms,
                name: name.clone(),
                deps: deps.clone(),
            }),
            UiEvent::TaskSkip { name, reason } => Some(Self::TaskSkip {
                ts_ms,
                name: name.clone(),
                reason: reason.clone(),
            }),
            UiEvent::TaskDone {
                name,
                ok,
                duration_secs,
                peak_memory_bytes,
                summary,
                error,
                ..
            } => Some(Self::TaskDone {
                ts_ms,
                name: name.clone(),
                ok: *ok,
                duration_secs: *duration_secs,
                peak_memory_bytes: *peak_memory_bytes,
                summary: summary.as_deref().and_then(clip_opt),
                error: error.as_deref().and_then(clip_opt),
            }),
            UiEvent::CompileResult {
                duration_secs,
                memory_bytes,
                cached,
            } => Some(Self::CompileDone {
                ts_ms,
                duration_secs: *duration_secs,
                peak_memory_bytes: *memory_bytes,
                cached: *cached,
            }),
            UiEvent::RunResult {
                duration_secs,
                memory_bytes,
                stdout,
                timed_out,
                memory_limit_exceeded,
            } => Some(Self::RunDone {
                ts_ms,
                duration_secs: *duration_secs,
                peak_memory_bytes: *memory_bytes,
                timed_out: *timed_out,
                memory_limit_exceeded: *memory_limit_exceeded,
                summary: last_non_empty_line(stdout, cap),
            }),
            UiEvent::TestCaseResult {
                name,
                passed,
                elapsed_secs,
                memory_bytes,
                ..
            } => Some(Self::TestCase {
                ts_ms,
                name: name.clone(),
                passed: *passed,
                duration_secs: *elapsed_secs,
                peak_memory_bytes: *memory_bytes,
            }),
            UiEvent::BenchSummary(stats) => Some(Self::BenchDone {
                ts_ms,
                bench: stats.clone(),
            }),
            UiEvent::StressResult {
                runs,
                start_seed,
                passed,
                failed_iteration,
                failed_seed,
                fail_in,
                expected_out,
                actual_out,
            } => Some(Self::StressDone {
                ts_ms,
                stress: StressReport {
                    runs: *runs,
                    start_seed: *start_seed,
                    passed: *passed,
                    failed_iteration: *failed_iteration,
                    failed_seed: *failed_seed,
                    fail_in: fail_in.clone(),
                    expected_out: expected_out.clone(),
                    actual_out: actual_out.clone(),
                },
            }),
            UiEvent::Log { tag, message, .. } => match tag.as_str() {
                "WARN" => Some(Self::Warning {
                    ts_ms,
                    message: if cap > 0 {
                        truncate_chars_head_tail(message, cap).0
                    } else {
                        message.clone()
                    },
                }),
                "ERROR" | "CRIT" => Some(Self::Error {
                    ts_ms,
                    message: if cap > 0 {
                        truncate_chars_head_tail(message, cap).0
                    } else {
                        message.clone()
                    },
                }),
                _ => None,
            },
            UiEvent::OutputLine(_) | UiEvent::Stderr(_) | UiEvent::Diff { .. } | UiEvent::Metrics { .. } => None,
        }
    }

    /// Construct the final [`JsonlEvent::Summary`] event.
    pub fn summary(ts_ms: u64, report: serde_json::Value) -> Self {
        Self::Summary { ts_ms, report }
    }
}

/// Top-level machine-readable execution report emitted by `run --json`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct JsonReport {
    /// Report schema version (currently `1`).
    pub schema_version: u32,
    /// `true` if the command completed with exit code `0`.
    pub ok: bool,
    /// Process exit status code.
    pub exit_code: i32,
    /// Execution mode (`"run"`, `"test"`, `"bench"`, `"stress"`, `"task"`, `"project"`).
    pub mode: String,
    /// Target files or commands passed to `run`.
    pub targets: Vec<String>,
    /// Compilation telemetry when a build step occurred.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compile: Option<CompileReport>,
    /// Runtime telemetry and captured output for single/command/task runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<RunReport>,
    /// Per-stage telemetry when executing a `[tasks]` DAG.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stages: Option<Vec<TaskStageReport>>,
    /// Unified diff lines when `--expect` or `--stress` detected a mismatch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff: Option<Vec<String>>,
    /// Batch testcase suite report when `--test-dir` ran.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tests: Option<TestSuiteReport>,
    /// Micro-benchmark statistics when `--bench` ran.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bench: Option<BenchStats>,
    /// Differential fuzzing summary when `--stress` ran.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stress: Option<StressReport>,
    /// Warning messages emitted during execution.
    pub warnings: Vec<String>,
    /// Error messages emitted during execution.
    pub errors: Vec<String>,
}

impl JsonReport {
    /// Assemble a [`JsonReport`] from captured [`UiEvent`]s and final exit status.
    pub fn from_events(
        mode: impl Into<String>,
        targets: Vec<String>,
        exit_code: i32,
        events: Vec<UiEvent>,
    ) -> Self {
        let mut compile: Option<CompileReport> = None;
        let mut run_report: Option<RunReport> = None;
        let mut stages: Vec<TaskStageReport> = Vec::new();
        let mut diff: Option<Vec<String>> = None;
        let mut cases: Vec<TestCaseReport> = Vec::new();
        let mut bench: Option<BenchStats> = None;
        let mut stress: Option<StressReport> = None;
        let mut warnings: Vec<String> = Vec::new();
        let mut errors: Vec<String> = Vec::new();
        let mut stderr_buf = String::new();
        let mut loose_stdout_lines: Vec<String> = Vec::new();

        for ev in events {
            match ev {
                UiEvent::Log { tag, message, .. } => match tag.as_str() {
                    "ERROR" | "CRIT" => errors.push(message),
                    "WARN" => warnings.push(message),
                    "INFO" if message.starts_with("Using cached binary:") => {
                        compile = Some(CompileReport {
                            duration_secs: 0.0,
                            peak_memory_bytes: None,
                            cached: true,
                        });
                    }
                    _ => {}
                },
                UiEvent::OutputLine(line) => loose_stdout_lines.push(line),
                UiEvent::Stderr(text) => {
                    if !text.is_empty() {
                        stderr_buf.push_str(&text);
                    }
                }
                UiEvent::Diff { lines, .. } => diff = Some(lines),
                UiEvent::Metrics { .. } | UiEvent::TaskStart { .. } => {}
                UiEvent::TaskSkip { name, reason } => {
                    stages.push(TaskStageReport {
                        name,
                        ok: true,
                        skipped: true,
                        skip_reason: Some(reason),
                        duration_secs: 0.0,
                        peak_memory_bytes: None,
                        summary: None,
                        stdout: None,
                        stderr: None,
                        error: None,
                        truncated: false,
                    });
                }
                UiEvent::TaskDone {
                    name,
                    ok,
                    duration_secs,
                    peak_memory_bytes,
                    stdout,
                    stderr,
                    summary,
                    error,
                } => {
                    stages.push(TaskStageReport {
                        name,
                        ok,
                        skipped: false,
                        skip_reason: None,
                        duration_secs,
                        peak_memory_bytes,
                        summary,
                        stdout: (!stdout.is_empty()).then_some(stdout),
                        stderr: (!stderr.is_empty()).then_some(stderr),
                        error,
                        truncated: false,
                    });
                }
                UiEvent::CompileResult {
                    duration_secs,
                    memory_bytes,
                    cached,
                } => {
                    compile = Some(CompileReport {
                        duration_secs,
                        peak_memory_bytes: memory_bytes,
                        cached,
                    });
                }
                UiEvent::RunResult {
                    duration_secs,
                    memory_bytes,
                    stdout,
                    timed_out,
                    memory_limit_exceeded,
                } => {
                    run_report = Some(RunReport {
                        duration_secs,
                        peak_memory_bytes: memory_bytes,
                        stdout,
                        stderr: String::new(),
                        timed_out,
                        memory_limit_exceeded,
                        truncated: false,
                    });
                }
                UiEvent::TestCaseResult {
                    name,
                    passed,
                    elapsed_secs,
                    memory_bytes,
                    actual_output,
                    expected_output,
                } => {
                    cases.push(TestCaseReport {
                        name,
                        passed,
                        duration_secs: elapsed_secs,
                        peak_memory_bytes: memory_bytes,
                        expected: expected_output,
                        actual: actual_output,
                    });
                }
                UiEvent::BenchSummary(stats) => bench = Some(stats),
                UiEvent::StressResult {
                    runs,
                    start_seed,
                    passed,
                    failed_iteration,
                    failed_seed,
                    fail_in,
                    expected_out,
                    actual_out,
                } => {
                    stress = Some(StressReport {
                        runs,
                        start_seed,
                        passed,
                        failed_iteration,
                        failed_seed,
                        fail_in,
                        expected_out,
                        actual_out,
                    });
                }
            }
        }

        if let Some(ref mut r) = run_report {
            if r.stderr.is_empty() && !stderr_buf.is_empty() {
                r.stderr = stderr_buf;
            }
        } else if !stderr_buf.is_empty() || !loose_stdout_lines.is_empty() {
            let stdout = if loose_stdout_lines.is_empty() {
                String::new()
            } else {
                format!("{}\n", loose_stdout_lines.join("\n"))
            };
            run_report = Some(RunReport {
                duration_secs: 0.0,
                peak_memory_bytes: None,
                stdout,
                stderr: stderr_buf,
                timed_out: false,
                memory_limit_exceeded: errors
                    .iter()
                    .any(|e| e.to_ascii_lowercase().contains("memory limit exceeded")),
                truncated: false,
            });
        }

        let tests = if cases.is_empty() {
            None
        } else {
            let total = cases.len();
            let passed = cases.iter().filter(|c| c.passed).count();
            Some(TestSuiteReport {
                total,
                passed,
                failed: total - passed,
                cases,
            })
        };

        let stages_opt = if stages.is_empty() {
            None
        } else {
            Some(stages)
        };

        Self {
            schema_version: 1,
            ok: exit_code == 0,
            exit_code,
            mode: mode.into(),
            targets,
            compile,
            run: run_report,
            stages: stages_opt,
            diff,
            tests,
            bench,
            stress,
            warnings,
            errors,
        }
    }

    /// Apply `--max-output` head/tail byte truncation to captured stdout/stderr, stage outputs, and testcase outputs.
    pub fn apply_max_output(&mut self, max_bytes: usize) {
        if max_bytes == 0 {
            return;
        }
        if let Some(ref mut run) = self.run {
            let (out, t1) = truncate_head_tail(&run.stdout, max_bytes);
            let (err, t2) = truncate_head_tail(&run.stderr, max_bytes);
            run.stdout = out;
            run.stderr = err;
            if t1 || t2 {
                run.truncated = true;
            }
        }
        if let Some(ref mut stages) = self.stages {
            for st in stages {
                let mut hit = false;
                if let Some(ref s) = st.stdout {
                    let (out, t) = truncate_head_tail(s, max_bytes);
                    st.stdout = Some(out);
                    hit |= t;
                }
                if let Some(ref s) = st.stderr {
                    let (err, t) = truncate_head_tail(s, max_bytes);
                    st.stderr = Some(err);
                    hit |= t;
                }
                if hit {
                    st.truncated = true;
                }
            }
        }
        if let Some(ref mut suite) = self.tests {
            for tc in &mut suite.cases {
                let (act, _) = truncate_head_tail(&tc.actual, max_bytes);
                tc.actual = act;
            }
        }
    }

    /// Apply `--max-output-chars` head/tail character truncation to `run`, `stages`, `tests`, and `diff`.
    pub fn apply_max_output_chars(&mut self, max_chars: usize) {
        if max_chars == 0 {
            return;
        }
        if let Some(ref mut run) = self.run {
            let (out, t1) = truncate_chars_head_tail(&run.stdout, max_chars);
            let (err, t2) = truncate_chars_head_tail(&run.stderr, max_chars);
            run.stdout = out;
            run.stderr = err;
            if t1 || t2 {
                run.truncated = true;
            }
        }
        if let Some(ref mut stages) = self.stages {
            for st in stages {
                let mut hit = false;
                if let Some(ref s) = st.stdout {
                    let (out, t) = truncate_chars_head_tail(s, max_chars);
                    st.stdout = Some(out);
                    hit |= t;
                }
                if let Some(ref s) = st.stderr {
                    let (err, t) = truncate_chars_head_tail(s, max_chars);
                    st.stderr = Some(err);
                    hit |= t;
                }
                if let Some(ref s) = st.summary {
                    let (sum, t) = truncate_chars_head_tail(s, max_chars);
                    st.summary = Some(sum);
                    hit |= t;
                }
                if let Some(ref s) = st.error {
                    let (e, t) = truncate_chars_head_tail(s, max_chars);
                    st.error = Some(e);
                    hit |= t;
                }
                if hit {
                    st.truncated = true;
                }
            }
        }
        if let Some(ref mut suite) = self.tests {
            for tc in &mut suite.cases {
                let (exp, _) = truncate_chars_head_tail(&tc.expected, max_chars);
                let (act, _) = truncate_chars_head_tail(&tc.actual, max_chars);
                tc.expected = exp;
                tc.actual = act;
            }
        }
        if let Some(ref mut lines) = self.diff {
            for line in lines.iter_mut() {
                *line = truncate_chars_head_tail(line, max_chars).0;
            }
        }
    }

    /// Serialize a token-efficient compact [`serde_json::Value`] preserving standard `RunJsonReport` field names.
    ///
    /// Strips null/empty/false fields; when `ok` is `true`, collapses `run.stdout`, passing
    /// `stages[*].stdout`/`stderr`, and `tests.cases` to summaries/counts only. When `ok` is
    /// `false`, preserves errors, diff (up to 40 lines), failing test cases (up to 10), and
    /// failing stage outputs truncated to `max_chars`.
    pub fn to_compact_value(&self, max_chars: usize) -> serde_json::Value {
        let mut obj = serde_json::Map::new();
        obj.insert("schema_version".to_string(), serde_json::json!(self.schema_version));
        obj.insert("ok".to_string(), serde_json::json!(self.ok));
        obj.insert("exit_code".to_string(), serde_json::json!(self.exit_code));
        obj.insert("mode".to_string(), serde_json::json!(self.mode));
        if !self.targets.is_empty() {
            obj.insert("targets".to_string(), serde_json::json!(self.targets));
        }

        if let Some(ref c) = self.compile {
            let mut cm = serde_json::Map::new();
            cm.insert("duration_secs".to_string(), serde_json::json!(c.duration_secs));
            if let Some(mem) = c.peak_memory_bytes {
                cm.insert("peak_memory_bytes".to_string(), serde_json::json!(mem));
            }
            if c.cached {
                cm.insert("cached".to_string(), serde_json::json!(true));
            }
            obj.insert("compile".to_string(), serde_json::Value::Object(cm));
        }

        if let Some(ref r) = self.run {
            let mut rm = serde_json::Map::new();
            rm.insert("duration_secs".to_string(), serde_json::json!(r.duration_secs));
            if let Some(mem) = r.peak_memory_bytes {
                rm.insert("peak_memory_bytes".to_string(), serde_json::json!(mem));
            }
            if r.timed_out {
                rm.insert("timed_out".to_string(), serde_json::json!(true));
            }
            if r.memory_limit_exceeded {
                rm.insert("memory_limit_exceeded".to_string(), serde_json::json!(true));
            }
            if self.ok {
                if let Some(sum) = last_non_empty_line(&r.stdout, max_chars) {
                    rm.insert("summary".to_string(), serde_json::json!(sum));
                }
                if r.truncated {
                    rm.insert("truncated".to_string(), serde_json::json!(true));
                }
            } else {
                let mut truncated = r.truncated;
                if !r.stdout.is_empty() {
                    let (out, t) = truncate_chars_head_tail(&r.stdout, max_chars);
                    rm.insert("stdout".to_string(), serde_json::json!(out));
                    truncated |= t;
                }
                if !r.stderr.is_empty() {
                    let (err, t) = truncate_chars_head_tail(&r.stderr, max_chars);
                    rm.insert("stderr".to_string(), serde_json::json!(err));
                    truncated |= t;
                }
                if truncated {
                    rm.insert("truncated".to_string(), serde_json::json!(true));
                }
            }
            obj.insert("run".to_string(), serde_json::Value::Object(rm));
        }

        if let Some(ref stages) = self.stages
            && !stages.is_empty()
        {
            let compact_stages: Vec<serde_json::Value> = stages
                .iter()
                .map(|st| {
                    let mut sm = serde_json::Map::new();
                    sm.insert("name".to_string(), serde_json::json!(st.name));
                    sm.insert("ok".to_string(), serde_json::json!(st.ok));
                    if st.skipped {
                        sm.insert("skipped".to_string(), serde_json::json!(true));
                    }
                    if let Some(ref reason) = st.skip_reason {
                        sm.insert("skip_reason".to_string(), serde_json::json!(reason));
                    }
                    sm.insert("duration_secs".to_string(), serde_json::json!(st.duration_secs));
                    if let Some(mem) = st.peak_memory_bytes {
                        sm.insert("peak_memory_bytes".to_string(), serde_json::json!(mem));
                    }
                    if let Some(ref sum) = st.summary
                        && !sum.trim().is_empty()
                    {
                        sm.insert(
                            "summary".to_string(),
                            serde_json::json!(truncate_chars_head_tail(sum, max_chars).0),
                        );
                    }
                    if !st.ok {
                        let mut truncated = st.truncated;
                        if let Some(ref out) = st.stdout
                            && !out.is_empty()
                        {
                            let (s, t) = truncate_chars_head_tail(out, max_chars);
                            sm.insert("stdout".to_string(), serde_json::json!(s));
                            truncated |= t;
                        }
                        if let Some(ref err) = st.stderr
                            && !err.is_empty()
                        {
                            let (s, t) = truncate_chars_head_tail(err, max_chars);
                            sm.insert("stderr".to_string(), serde_json::json!(s));
                            truncated |= t;
                        }
                        if let Some(ref e) = st.error
                            && !e.is_empty()
                        {
                            let (s, t) = truncate_chars_head_tail(e, max_chars);
                            sm.insert("error".to_string(), serde_json::json!(s));
                            truncated |= t;
                        }
                        if truncated {
                            sm.insert("truncated".to_string(), serde_json::json!(true));
                        }
                    }
                    serde_json::Value::Object(sm)
                })
                .collect();
            obj.insert("stages".to_string(), serde_json::Value::Array(compact_stages));
        }

        if let Some(ref suite) = self.tests {
            let mut tm = serde_json::Map::new();
            tm.insert("total".to_string(), serde_json::json!(suite.total));
            tm.insert("passed".to_string(), serde_json::json!(suite.passed));
            tm.insert("failed".to_string(), serde_json::json!(suite.failed));
            if !self.ok {
                let failing: Vec<serde_json::Value> = suite
                    .cases
                    .iter()
                    .filter(|tc| !tc.passed)
                    .take(10)
                    .map(|tc| {
                        let mut cm = serde_json::Map::new();
                        cm.insert("name".to_string(), serde_json::json!(tc.name));
                        cm.insert("passed".to_string(), serde_json::json!(false));
                        if let Some(d) = tc.duration_secs {
                            cm.insert("duration_secs".to_string(), serde_json::json!(d));
                        }
                        if let Some(m) = tc.peak_memory_bytes {
                            cm.insert("peak_memory_bytes".to_string(), serde_json::json!(m));
                        }
                        cm.insert(
                            "expected".to_string(),
                            serde_json::json!(truncate_chars_head_tail(&tc.expected, max_chars).0),
                        );
                        cm.insert(
                            "actual".to_string(),
                            serde_json::json!(truncate_chars_head_tail(&tc.actual, max_chars).0),
                        );
                        serde_json::Value::Object(cm)
                    })
                    .collect();
                if !failing.is_empty() {
                    tm.insert("cases".to_string(), serde_json::Value::Array(failing));
                }
            }
            obj.insert("tests".to_string(), serde_json::Value::Object(tm));
        }

        if let Some(ref b) = self.bench
            && let Ok(val) = serde_json::to_value(b)
        {
            obj.insert("bench".to_string(), val);
        }

        if let Some(ref s) = self.stress
            && let Ok(val) = serde_json::to_value(s)
        {
            obj.insert("stress".to_string(), val);
        }

        if let Some(ref diff) = self.diff
            && !diff.is_empty()
        {
            let clipped: Vec<String> = diff
                .iter()
                .take(40)
                .map(|l| truncate_chars_head_tail(l, max_chars).0)
                .collect();
            obj.insert("diff".to_string(), serde_json::json!(clipped));
        }

        if !self.warnings.is_empty() {
            obj.insert("warnings".to_string(), serde_json::json!(self.warnings));
        }
        if !self.errors.is_empty() {
            obj.insert("errors".to_string(), serde_json::json!(self.errors));
        }

        serde_json::Value::Object(obj)
    }

    /// Return a Draft 2020-12 JSON Schema describing [`JsonReport`] for `--json-schema`.
    pub fn json_schema() -> serde_json::Value {
        serde_json::json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "title": "RunJsonReport",
            "description": "Machine-readable execution report emitted by `run --json`.",
            "type": "object",
            "required": ["schema_version", "ok", "exit_code", "mode", "targets", "warnings", "errors"],
            "properties": {
                "schema_version": { "type": "integer", "const": 1 },
                "ok": { "type": "boolean" },
                "exit_code": { "type": "integer" },
                "mode": { "type": "string", "enum": ["run", "test", "bench", "stress", "task", "project"] },
                "targets": { "type": "array", "items": { "type": "string" } },
                "compile": {
                    "type": "object",
                    "properties": {
                        "duration_secs": { "type": "number" },
                        "peak_memory_bytes": { "type": "integer" },
                        "cached": { "type": "boolean" }
                    }
                },
                "run": {
                    "type": "object",
                    "properties": {
                        "duration_secs": { "type": "number" },
                        "peak_memory_bytes": { "type": "integer" },
                        "summary": { "type": "string" },
                        "stdout": { "type": "string" },
                        "stderr": { "type": "string" },
                        "timed_out": { "type": "boolean" },
                        "memory_limit_exceeded": { "type": "boolean" },
                        "truncated": { "type": "boolean" }
                    }
                },
                "stages": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["name", "ok", "duration_secs"],
                        "properties": {
                            "name": { "type": "string" },
                            "ok": { "type": "boolean" },
                            "skipped": { "type": "boolean" },
                            "skip_reason": { "type": "string" },
                            "duration_secs": { "type": "number" },
                            "peak_memory_bytes": { "type": "integer" },
                            "summary": { "type": "string" },
                            "stdout": { "type": "string" },
                            "stderr": { "type": "string" },
                            "error": { "type": "string" },
                            "truncated": { "type": "boolean" }
                        }
                    }
                },
                "diff": { "type": "array", "items": { "type": "string" } },
                "tests": {
                    "type": "object",
                    "properties": {
                        "total": { "type": "integer" },
                        "passed": { "type": "integer" },
                        "failed": { "type": "integer" },
                        "cases": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "name": { "type": "string" },
                                    "passed": { "type": "boolean" },
                                    "duration_secs": { "type": "number" },
                                    "peak_memory_bytes": { "type": "integer" },
                                    "expected": { "type": "string" },
                                    "actual": { "type": "string" }
                                }
                            }
                        }
                    }
                },
                "bench": {
                    "type": "object",
                    "properties": {
                        "runs": { "type": "integer" },
                        "warmup": { "type": "integer" },
                        "min_secs": { "type": "number" },
                        "median_secs": { "type": "number" },
                        "mean_secs": { "type": "number" },
                        "p95_secs": { "type": "number" },
                        "max_secs": { "type": "number" },
                        "peak_memory_bytes": { "type": "integer" }
                    }
                },
                "stress": {
                    "type": "object",
                    "properties": {
                        "runs": { "type": "integer" },
                        "start_seed": { "type": "integer" },
                        "passed": { "type": "boolean" },
                        "failed_iteration": { "type": "integer" },
                        "failed_seed": { "type": "integer" },
                        "fail_in": { "type": "string" },
                        "expected_out": { "type": "string" },
                        "actual_out": { "type": "string" }
                    }
                },
                "warnings": { "type": "array", "items": { "type": "string" } },
                "errors": { "type": "array", "items": { "type": "string" } }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::output::TagColor;

    /// Verify `JsonReport::from_events` aggregates compile, run, stderr, warnings, and errors cleanly.
    #[test]
    fn test_json_report_from_events_and_schema() {
        let events = vec![
            UiEvent::CompileResult {
                duration_secs: 0.12,
                memory_bytes: Some(8_000_000),
                cached: false,
            },
            UiEvent::RunResult {
                duration_secs: 0.005,
                memory_bytes: Some(2_000_000),
                stdout: "hello\n".to_string(),
                timed_out: false,
                memory_limit_exceeded: false,
            },
            UiEvent::Stderr("note\n".to_string()),
            UiEvent::Log {
                tag: "WARN".to_string(),
                message: "be careful".to_string(),
                color: TagColor::Yellow,
            },
        ];
        let report = JsonReport::from_events("run", vec!["main.c".to_string()], 0, events);
        assert_eq!(report.schema_version, 1);
        assert!(report.ok);
        assert_eq!(report.run.as_ref().unwrap().stdout, "hello\n");
        assert_eq!(report.run.as_ref().unwrap().stderr, "note\n");
        assert_eq!(report.warnings, vec!["be careful"]);

        let schema = JsonReport::json_schema();
        assert_eq!(schema["title"], "RunJsonReport");
        assert!(schema["properties"]["tests"].is_object());
        assert!(schema["properties"]["stages"].is_object());
    }

    #[test]
    fn test_truncate_chars_utf8_and_compact_modes() {
        let unicode = "กขคงจฉชซญฎฏฐฑฒณดตถทธนบปผฝพฟภมยรลวศษสหฬอฮ";
        let (clipped, did_truncate) = truncate_chars_head_tail(unicode, 10);
        assert!(did_truncate);
        assert!(clipped.starts_with("กขคงจ"));
        assert!(clipped.ends_with("สหฬอฮ"));
        assert!(clipped.contains("truncated"));

        // Passing task report compacts stages to metadata + summary only.
        let ok_events = vec![
            UiEvent::TaskSkip {
                name: "lint".to_string(),
                reason: "platform".to_string(),
            },
            UiEvent::TaskDone {
                name: "build".to_string(),
                ok: true,
                duration_secs: 0.42,
                peak_memory_bytes: Some(1024),
                stdout: "line1\nALL DONE\n".to_string(),
                stderr: "noisy warn\n".to_string(),
                summary: Some("ALL DONE".to_string()),
                error: None,
            },
        ];
        let ok_report = JsonReport::from_events("task", vec!["build".to_string()], 0, ok_events);
        let ok_compact = ok_report.to_compact_value(50);
        assert_eq!(ok_compact["ok"], true);
        assert!(ok_compact.get("errors").is_none());
        let stages = ok_compact["stages"].as_array().unwrap();
        assert_eq!(stages.len(), 2);
        assert_eq!(stages[0]["skipped"], true);
        assert_eq!(stages[1]["summary"], "ALL DONE");
        assert!(stages[1].get("stdout").is_none());
        assert!(stages[1].get("stderr").is_none());

        // Failing report preserves failing stage stderr/error and failing test cases only.
        let fail_events = vec![
            UiEvent::TaskDone {
                name: "bad".to_string(),
                ok: false,
                duration_secs: 0.2,
                peak_memory_bytes: None,
                stdout: "partial".to_string(),
                stderr: "boom!".to_string(),
                summary: Some("boom!".to_string()),
                error: Some("exit 1".to_string()),
            },
            UiEvent::TestCaseResult {
                name: "1.in".to_string(),
                passed: true,
                elapsed_secs: Some(0.01),
                memory_bytes: None,
                actual_output: "ok".to_string(),
                expected_output: "ok".to_string(),
            },
            UiEvent::TestCaseResult {
                name: "2.in".to_string(),
                passed: false,
                elapsed_secs: Some(0.01),
                memory_bytes: None,
                actual_output: "got".to_string(),
                expected_output: "want".to_string(),
            },
        ];
        let fail_report = JsonReport::from_events("task", vec!["bad".to_string()], 1, fail_events);
        let fail_compact = fail_report.to_compact_value(50);
        assert_eq!(fail_compact["stages"][0]["stderr"], "boom!");
        assert_eq!(fail_compact["stages"][0]["error"], "exit 1");
        let cases = fail_compact["tests"]["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0]["name"], "2.in");

        // JsonlEvent mapping.
        let start_ev = UiEvent::TaskStart {
            name: "build".to_string(),
            deps: vec!["lint".to_string()],
        };
        let jev = JsonlEvent::from_ui_event(&start_ev, 123, true, Some(50)).unwrap();
        let line = serde_json::to_string(&jev).unwrap();
        assert!(line.contains(r#""event":"task_start""#));
        assert!(line.contains(r#""ts_ms":123"#));
    }
}
