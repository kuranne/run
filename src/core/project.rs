//! Generic project manifest detection and custom `[tasks]` execution.
//!
//! Adapted from Python's `src/runner/project_runner.py`. Uses POSIX-aware shell
//! tokenization via `shlex::split`, template expansion via
//! [`crate::util::substitutions::VariableSubstitutor`], and glob manifest
//! matching via [`crate::util::glob::find_matching_manifests`].

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Instant;

use sha2::{Digest, Sha256};

use crate::core::base::BaseRunner;
use crate::model::config::ResolvedTaskParam;
use crate::model::error::RunError;
use crate::model::report::last_non_empty_line;
use crate::util::cache::CacheManager;
use crate::util::config::{Config, ProjectConfig, TaskConfig, TaskTable};
use crate::util::glob::{compile_glob, find_matching_manifests, has_glob_wildcard};
use crate::util::i18n::{t, tf, FluentValue};
use crate::util::output::{Printer, TagColor, UiEvent, emit_tui_event};
use crate::util::substitutions::{VariableSubstitutor, shell_quote};

/// Split a compound shell command string on unquoted `&&` or `;` into individual
/// argument vectors, preserving single quotes, double quotes, and backslash escapes.
///
/// Each resulting command clause is tokenized with `shlex::split`. Returns
/// [`RunError::Config`] if any clause has unclosed quotes or invalid escaping.
pub fn split_compound_command(cmd_str: &str) -> Result<Vec<Vec<String>>, RunError> {
    if cmd_str.trim().is_empty() {
        return Ok(Vec::new());
    }

    let mut clauses = Vec::new();
    let mut current = String::new();
    let mut chars = cmd_str.chars().peekable();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    while let Some(ch) = chars.next() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }

        if in_single {
            current.push(ch);
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }

        if ch == '\\' {
            current.push(ch);
            escaped = true;
            continue;
        }

        if ch == '"' {
            in_double = !in_double;
            current.push(ch);
            continue;
        }

        if !in_double && ch == '\'' {
            in_single = true;
            current.push(ch);
            continue;
        }

        if !in_double && ch == ';' {
            clauses.push(std::mem::take(&mut current));
            continue;
        }

        if !in_double && ch == '&' && chars.peek() == Some(&'&') {
            chars.next();
            clauses.push(std::mem::take(&mut current));
            continue;
        }

        current.push(ch);
    }

    if in_single || in_double {
        return Err(RunError::config(tf(
            "core-proj-quoting-compound",
            &[("cmd", FluentValue::from(cmd_str))],
        )));
    }
    if !current.trim().is_empty() {
        clauses.push(current);
    }

    let mut subcommands = Vec::new();
    for clause in clauses {
        if clause.trim().is_empty() {
            continue;
        }
        let tokens = shlex::split(&clause).ok_or_else(|| {
            RunError::config(tf(
                "core-proj-quoting-clause",
                &[("clause", FluentValue::from(clause.as_str()))],
            ))
        })?;
        if !tokens.is_empty() {
            subcommands.push(tokens);
        }
    }

    Ok(subcommands)
}

/// Split `step_str` on `&&`/`;`, append `tail_args` onto the final subcommand,
/// and execute each sequentially via [`BaseRunner::run_command`].
fn run_step(
    step_str: &str,
    tail_args: &[String],
    runner: &mut BaseRunner,
    compiling: bool,
    captured_stdout: &mut String,
    captured_stderr: &mut String,
    peak_mem: &mut Option<u64>,
) -> Result<bool, RunError> {
    let subcmds = split_compound_command(step_str)?;
    if subcmds.is_empty() {
        return Ok(true);
    }
    let last_idx = subcmds.len() - 1;
    for (idx, mut cmd) in subcmds.into_iter().enumerate() {
        if idx == last_idx && !tail_args.is_empty() {
            cmd.extend(tail_args.iter().cloned());
        }
        if cmd.is_empty() {
            continue;
        }
        let res = runner.run_command(&cmd, false, compiling);
        if runner.capture_silent {
            if !runner.last_captured_stdout.is_empty() {
                captured_stdout.push_str(&runner.last_captured_stdout);
            }
            if !runner.last_captured_stderr.is_empty() {
                captured_stderr.push_str(&runner.last_captured_stderr);
            }
        }
        if let Some(m) = runner.last_memory_bytes {
            *peak_mem = Some(peak_mem.map_or(m, |prev| prev.max(m)));
        }
        if !res? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Executes custom tasks defined under `[tasks]` in `Run.toml`.
#[derive(Debug, Clone, Copy, Default)]
pub struct TaskRunner;

impl TaskRunner {
    /// Return `true` if `name` matches a defined task in `config`.
    pub fn is_task(name: &str, config: &Config) -> bool {
        config.get_tasks().contains_key(name)
    }

    /// Print all `[tasks]` defined in `config` with optional parameters and descriptions (`-l` / `--list`).
    pub fn list_tasks(config: &Config, printer: &Printer) -> i32 {
        let tasks = config.get_tasks();
        if tasks.is_empty() {
            printer.info(&t("core-proj-no-tasks"));
            return 0;
        }
        for (name, task_cfg) in tasks {
            let line = match task_cfg {
                TaskConfig::Simple(cmd) => format!("{name} -> {cmd}"),
                TaskConfig::Detailed(table) => {
                    let resolved_params = table.resolved_params();
                    let params = if resolved_params.is_empty() {
                        String::new()
                    } else {
                        format!(
                            " {}",
                            resolved_params
                                .iter()
                                .map(|p| {
                                    if p.required {
                                        format!("<{}>", p.name)
                                    } else if let Some(ref def) = p.default
                                        && !def.is_empty()
                                    {
                                        format!("[{}={def}]", p.name)
                                    } else {
                                        format!("[{}]", p.name)
                                    }
                                })
                                .collect::<Vec<_>>()
                                .join(" ")
                        )
                    };
                    match table.desc.as_deref() {
                        Some(d) if !d.is_empty() => format!("{name}{params} — {d}"),
                        _ => format!("{name}{params}"),
                    }
                }
            };
            if printer.has_tui_sink() {
                emit_tui_event(UiEvent::OutputLine(line));
            } else {
                println!("{line}");
            }
        }
        0
    }

    /// Substitute template variables, resolve the full multi-level DAG (`deps` / `depends_on`),
    /// run ready stages in parallel (bounded by `-j`/`--jobs`, toggleable via `--no-parallel`
    /// or `parallel = false`), check OS `platforms`/overrides and SHA-256 `sources`/`generates`
    /// (`inputs`/`outputs`), validate `params`/`args`, and emit structured stage events.
    pub fn run_task(
        name: &str,
        config: &Config,
        extra_args: &[String],
        runner: &mut BaseRunner,
    ) -> Result<bool, RunError> {
        let dag = build_task_dag(name, config)?;
        let root_parallel = match config.get_tasks().get(name) {
            Some(TaskConfig::Detailed(t)) => t.parallel,
            _ => None,
        };
        let parallel_allowed = !runner.options.dry_run
            && runner.options.parallel != Some(false)
            && root_parallel != Some(false);
        let max_workers = if !parallel_allowed {
            1
        } else if let Some(j) = runner.options.jobs {
            j.max(1)
        } else {
            std::thread::available_parallelism()
                .map_or(4, |n| n.get())
                .clamp(1, 32)
        };

        let sink_active = runner.printer.has_tui_sink();

        // Fast path for single-node graphs or strictly sequential execution.
        if max_workers == 1 || dag.nodes.len() == 1 {
            let mut in_degree = dag.in_degree;
            let mut ready = dag.ready;
            while let Some(task_name) = ready.pop_front() {
                let task_args: &[String] = if task_name == name { extra_args } else { &[] };
                let res = Self::execute_single_task(&task_name, config, task_args, runner);
                match res.outcome {
                    Ok(true) => {
                        if let Some(deps) = dag.dependents.get(&task_name) {
                            for next in deps {
                                if let Some(deg) = in_degree.get_mut(next) {
                                    *deg = deg.saturating_sub(1);
                                    if *deg == 0 {
                                        ready.push_back(next.clone());
                                    }
                                }
                            }
                        }
                    }
                    Ok(false) => return Ok(false),
                    Err(err) => return Err(err),
                }
            }
            return Ok(true);
        }

        // Topological ready-queue scheduler with immediate downstream dispatch.
        let mut in_degree = dag.in_degree;
        let mut ready = dag.ready;
        let mut in_flight = 0usize;
        let mut failed = false;
        let mut first_err: Option<RunError> = None;

        std::thread::scope(|scope| {
            let (tx, rx) = mpsc::channel::<StageOutcome>();

            while !ready.is_empty() || in_flight > 0 {
                // Single bottleneck stage with nothing else running executes directly on `runner`.
                if !failed && in_flight == 0 && ready.len() == 1 {
                    let task_name = ready.pop_front().expect("checked non-empty");
                    let task_args: &[String] = if task_name == name { extra_args } else { &[] };
                    let res = Self::execute_single_task(&task_name, config, task_args, runner);
                    match res.outcome {
                        Ok(true) => {
                            if let Some(deps) = dag.dependents.get(&task_name) {
                                for next in deps {
                                    if let Some(deg) = in_degree.get_mut(next) {
                                        *deg = deg.saturating_sub(1);
                                        if *deg == 0 {
                                            ready.push_back(next.clone());
                                        }
                                    }
                                }
                            }
                        }
                        Ok(false) => {
                            failed = true;
                        }
                        Err(err) => {
                            failed = true;
                            if first_err.is_none() {
                                first_err = Some(err);
                            }
                        }
                    }
                    continue;
                }

                while !failed && in_flight < max_workers {
                    let Some(task_name) = ready.pop_front() else {
                        break;
                    };
                    let task_args: Vec<String> = if task_name == name {
                        extra_args.to_vec()
                    } else {
                        Vec::new()
                    };
                    let tx_clone = tx.clone();
                    let mut sub_runner = match runner.clone_for_parallel_task(config) {
                        Ok(r) => r,
                        Err(err) => {
                            failed = true;
                            if first_err.is_none() {
                                first_err = Some(err);
                            }
                            break;
                        }
                    };
                    sub_runner.capture_silent = true;
                    in_flight += 1;
                    scope.spawn(move || {
                        let out = Self::execute_single_task(&task_name, config, &task_args, &mut sub_runner);
                        let _ = tx_clone.send(out);
                    });
                }

                if in_flight > 0 {
                    let finish = rx.recv().unwrap_or_else(|_| StageOutcome {
                        name: String::new(),
                        stdout: String::new(),
                        stderr: String::new(),
                        outcome: Err(RunError::execution(t("core-proj-parallel-panic"))),
                    });
                    in_flight -= 1;

                    if !sink_active {
                        if !finish.stdout.is_empty() {
                            print!("{}", finish.stdout);
                        }
                        if !finish.stderr.is_empty() {
                            eprint!("{}", finish.stderr);
                        }
                    }

                    match finish.outcome {
                        Ok(true) => {
                            if !failed
                                && let Some(deps) = dag.dependents.get(&finish.name)
                            {
                                for next in deps {
                                    if let Some(deg) = in_degree.get_mut(next) {
                                        *deg = deg.saturating_sub(1);
                                        if *deg == 0 {
                                            ready.push_back(next.clone());
                                        }
                                    }
                                }
                            }
                        }
                        Ok(false) => {
                            failed = true;
                        }
                        Err(err) => {
                            failed = true;
                            if first_err.is_none() {
                                first_err = Some(err);
                            }
                        }
                    }
                }
            }
        });

        if let Some(err) = first_err {
            return Err(err);
        }
        Ok(!failed)
    }

    /// Collect source files matching `sources`/`inputs` globs of task `name` (and its `deps`)
    /// plus `Run.toml` for `run --watch <task>`.
    pub fn collect_watch_files(name: &str, config: &Config, cwd: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut seen_tasks = HashSet::new();
        let mut stack = vec![name.to_string()];
        while let Some(task_name) = stack.pop() {
            if !seen_tasks.insert(task_name.clone()) {
                continue;
            }
            if let Some(TaskConfig::Detailed(table)) = config.get_tasks().get(&task_name) {
                for dep in &table.deps {
                    stack.push(dep.clone());
                }
                for pat in &table.sources {
                    out.extend(collect_glob_matches(cwd, pat));
                }
            }
        }
        if let Some(ref cfg_path) = config.path
            && cfg_path.exists()
        {
            out.push(cfg_path.clone());
        }
        out.sort();
        out.dedup();
        out
    }

    /// Execute a single task node (without recursively running its deps), emitting
    /// `TaskStart`, `TaskSkip`, and `TaskDone` events cleanly.
    fn execute_single_task(
        name: &str,
        config: &Config,
        extra_args: &[String],
        runner: &mut BaseRunner,
    ) -> StageOutcome {
        let sink_active = runner.printer.has_tui_sink();
        let prev_capture_silent = runner.capture_silent;
        if sink_active {
            runner.capture_silent = true;
        }
        let started = Instant::now();
        let mut stage_stdout = String::new();
        let mut stage_stderr = String::new();
        let mut peak_mem: Option<u64> = None;

        let result = Self::execute_single_task_inner(
            name,
            config,
            extra_args,
            runner,
            &mut stage_stdout,
            &mut stage_stderr,
            &mut peak_mem,
        );

        runner.capture_silent = prev_capture_silent;
        let duration_secs = started.elapsed().as_secs_f64();

        match result {
            TaskRunStatus::Skipped(reason) => {
                emit_tui_event(UiEvent::TaskSkip {
                    name: name.to_string(),
                    reason,
                });
                StageOutcome {
                    name: name.to_string(),
                    stdout: String::new(),
                    stderr: String::new(),
                    outcome: Ok(true),
                }
            }
            TaskRunStatus::Finished(outcome) => {
                let (ok, error) = match &outcome {
                    Ok(true) => (true, None),
                    Ok(false) => (false, Some(format!("Task '{name}' failed."))),
                    Err(err) => (false, Some(err.to_string())),
                };
                let summary_src = if !stage_stdout.trim().is_empty() {
                    &stage_stdout
                } else {
                    &stage_stderr
                };
                let summary = last_non_empty_line(summary_src, 0);
                emit_tui_event(UiEvent::TaskDone {
                    name: name.to_string(),
                    ok,
                    duration_secs,
                    peak_memory_bytes: peak_mem,
                    stdout: stage_stdout.clone(),
                    stderr: stage_stderr.clone(),
                    summary,
                    error,
                });
                StageOutcome {
                    name: name.to_string(),
                    stdout: stage_stdout,
                    stderr: stage_stderr,
                    outcome,
                }
            }
        }
    }

    fn execute_single_task_inner(
        name: &str,
        config: &Config,
        extra_args: &[String],
        runner: &mut BaseRunner,
        stage_stdout: &mut String,
        stage_stderr: &mut String,
        peak_mem: &mut Option<u64>,
    ) -> TaskRunStatus {
        let Some(task_info) = config.get_tasks().get(name) else {
            return TaskRunStatus::Finished(Err(RunError::config(tf(
                "core-proj-task-missing",
                &[("name", FluentValue::from(name))],
            ))));
        };

        let out_dir = runner.options.out_dir.as_deref();
        let mut var_ctx = VariableSubstitutor::build_file_context(None, None, out_dir);
        for (k, v) in config.get_vars() {
            var_ctx.insert(format!("vars.{k}"), v.clone());
        }

        match task_info {
            TaskConfig::Simple(cmd) => {
                if cmd.trim().is_empty() {
                    return TaskRunStatus::Finished(Err(RunError::config(tf(
                        "core-proj-task-empty-cmd",
                        &[("name", FluentValue::from(name))],
                    ))));
                }
                let append_extra = match populate_arg_vars(&mut var_ctx, &[], extra_args, &[cmd.as_str()], name) {
                    Ok(v) => v,
                    Err(e) => return TaskRunStatus::Finished(Err(e)),
                };
                let task_cmd = VariableSubstitutor::substitute_string(cmd, &var_ctx, true);
                emit_tui_event(UiEvent::TaskStart {
                    name: name.to_string(),
                    deps: Vec::new(),
                });
                runner
                    .printer
                    .action("TASK", &format!("{name}: {task_cmd}"), TagColor::Cyan);
                let step_args: &[String] = if append_extra { extra_args } else { &[] };
                let res = run_step(&task_cmd, step_args, runner, false, stage_stdout, stage_stderr, peak_mem);
                TaskRunStatus::Finished(res)
            }
            TaskConfig::Detailed(raw_table) => {
                let table = &raw_table.resolve_for_current_os();
                if !table.matches_current_platform() {
                    if !table.silent {
                        runner.printer.status(
                            "SKIP",
                            &tf(
                                "core-proj-task-skip-os",
                                &[("name", FluentValue::from(name))],
                            ),
                            TagColor::Yellow,
                        );
                    }
                    return TaskRunStatus::Skipped("platform".to_string());
                }

                for (k, v) in &table.vars {
                    var_ctx.insert(format!("vars.{k}"), v.clone());
                }

                let raw_cmds = table.commands();
                if raw_cmds.is_empty() && table.deps.is_empty() {
                    return TaskRunStatus::Finished(Err(RunError::config(tf(
                        "core-proj-task-missing-keys",
                        &[("name", FluentValue::from(name))],
                    ))));
                }
                if raw_cmds.is_empty() {
                    emit_tui_event(UiEvent::TaskStart {
                        name: name.to_string(),
                        deps: table.deps.clone(),
                    });
                    return TaskRunStatus::Finished(Ok(true));
                }

                let resolved_params = table.resolved_params();
                let append_extra = match populate_arg_vars(
                    &mut var_ctx,
                    &resolved_params,
                    extra_args,
                    &raw_cmds,
                    name,
                ) {
                    Ok(v) => v,
                    Err(e) => return TaskRunStatus::Finished(Err(e)),
                };

                let resolved_cmds: Vec<String> = raw_cmds
                    .iter()
                    .map(|c| VariableSubstitutor::substitute_string(c, &var_ctx, true))
                    .collect();

                let base_cwd = runner
                    .cwd
                    .clone()
                    .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
                let task_cwd = if let Some(dir_tmpl) = table.dir.as_deref().or(table.cwd.as_deref()) {
                    let expanded = VariableSubstitutor::substitute_string(dir_tmpl, &var_ctx, false);
                    let p = PathBuf::from(&expanded);
                    let abs = if p.is_absolute() { p } else { base_cwd.join(p) };
                    if !abs.is_dir() {
                        return TaskRunStatus::Finished(Err(RunError::config(tf(
                            "core-proj-task-dir-missing",
                            &[
                                ("name", FluentValue::from(name)),
                                ("path", FluentValue::from(abs.display().to_string())),
                            ],
                        ))));
                    }
                    abs
                } else {
                    base_cwd.clone()
                };

                let mut expanded_env = std::collections::BTreeMap::new();
                for (ek, ev) in &table.env {
                    let expanded_ev = VariableSubstitutor::substitute_string(ev, &var_ctx, false);
                    expanded_env.insert(ek.clone(), expanded_ev);
                }

                let fingerprint_info = if !table.sources.is_empty() && !runner.options.force {
                    let fp = match compute_task_fingerprint(
                        name,
                        table,
                        &var_ctx,
                        &resolved_cmds,
                        &expanded_env,
                        &task_cwd,
                    ) {
                        Ok(fp) => fp,
                        Err(e) => return TaskRunStatus::Finished(Err(e)),
                    };
                    if fp.up_to_date {
                        if !table.silent {
                            runner.printer.info(&tf(
                                "core-proj-task-up-to-date",
                                &[("name", FluentValue::from(name))],
                            ));
                        }
                        return TaskRunStatus::Skipped("up_to_date".to_string());
                    }
                    Some(fp)
                } else {
                    None
                };

                emit_tui_event(UiEvent::TaskStart {
                    name: name.to_string(),
                    deps: table.deps.clone(),
                });

                let prev_cwd = runner.cwd.clone();
                let prev_task_env = runner.task_env.clone();
                let prev_timeout = runner.options.timeout;

                if table.sandbox {
                    runner.options.sandbox = true;
                }
                if table.sandbox_net {
                    runner.options.sandbox_net = true;
                }
                if table.restrict {
                    runner.options.restrict = true;
                }
                runner.cwd = Some(task_cwd);
                for (ek, ev) in expanded_env {
                    runner.task_env.insert(ek, ev);
                }
                if runner.options.timeout.is_none() && table.timeout_secs.is_some() {
                    runner.options.timeout = table.timeout_secs;
                }

                let mut all_ok = true;
                let mut fatal_err: Option<RunError> = None;
                let total_cmds = resolved_cmds.len();
                for (idx, cmd_str) in resolved_cmds.iter().enumerate() {
                    if !table.silent {
                        runner
                            .printer
                            .action("TASK", &format!("{name}: {cmd_str}"), TagColor::Cyan);
                    }
                    let step_args: &[String] =
                        if append_extra && idx + 1 == total_cmds {
                            extra_args
                        } else {
                            &[]
                        };
                    match run_step(
                        cmd_str,
                        step_args,
                        runner,
                        false,
                        stage_stdout,
                        stage_stderr,
                        peak_mem,
                    ) {
                        Ok(true) => {}
                        Ok(false) => {
                            if table.ignore_error {
                                runner.printer.warning(&tf(
                                    "core-proj-task-ignored",
                                    &[("name", FluentValue::from(name))],
                                ));
                            } else {
                                all_ok = false;
                                break;
                            }
                        }
                        Err(err) => {
                            if table.ignore_error {
                                runner.printer.warning(&tf(
                                    "core-proj-task-ignored-err",
                                    &[
                                        ("name", FluentValue::from(name)),
                                        ("err", FluentValue::from(err.to_string())),
                                    ],
                                ));
                            } else {
                                fatal_err = Some(err);
                                break;
                            }
                        }
                    }
                }

                runner.cwd = prev_cwd;
                runner.task_env = prev_task_env;
                runner.options.timeout = prev_timeout;

                if let Some(err) = fatal_err {
                    return TaskRunStatus::Finished(Err(err));
                }

                if all_ok && let Some(fp) = fingerprint_info {
                    let _ = fp.write_digest();
                }

                TaskRunStatus::Finished(Ok(all_ok))
            }
        }
    }
}

/// Result status returned from `execute_single_task_inner`.
enum TaskRunStatus {
    /// Task was skipped with the given reason (`"platform"` or `"up_to_date"`).
    Skipped(String),
    /// Task executed and returned `Ok(true)`, `Ok(false)`, or `Err(...)`.
    Finished(Result<bool, RunError>),
}

/// Completed task stage payload passed over the scheduler channel.
struct StageOutcome {
    /// Task name.
    name: String,
    /// Captured stdout accumulated across all commands in this stage.
    stdout: String,
    /// Captured stderr accumulated across all commands in this stage.
    stderr: String,
    /// Execution result (`Ok(true)` on success/skip, `Ok(false)` / `Err` on failure).
    outcome: Result<bool, RunError>,
}

/// Pre-validated DAG subgraph reachable from the requested root task.
struct TaskDag {
    /// All reachable task names in topological order.
    nodes: Vec<String>,
    /// Remaining unsatisfied dependency count per task.
    in_degree: HashMap<String, usize>,
    /// Reverse adjacency list (`dep -> tasks waiting on dep`).
    dependents: HashMap<String, Vec<String>>,
    /// Initial ready queue (`in_degree == 0`).
    ready: VecDeque<String>,
}

/// Validate all reachable dependencies, check for cycles (3-color DFS), and build a [`TaskDag`].
fn build_task_dag(root: &str, config: &Config) -> Result<TaskDag, RunError> {
    let tasks = config.get_tasks();
    let mut color: HashMap<String, u8> = HashMap::new(); // 0=unvisited, 1=visiting, 2=done
    let mut order: Vec<String> = Vec::new();
    let mut in_degree: HashMap<String, usize> = HashMap::new();
    let mut dependents: HashMap<String, Vec<String>> = HashMap::new();

    fn visit(
        name: &str,
        tasks: &std::collections::BTreeMap<String, TaskConfig>,
        color: &mut HashMap<String, u8>,
        order: &mut Vec<String>,
        in_degree: &mut HashMap<String, usize>,
        dependents: &mut HashMap<String, Vec<String>>,
    ) -> Result<(), RunError> {
        match color.get(name).copied().unwrap_or(0) {
            2 => return Ok(()),
            1 => {
                return Err(RunError::config(tf(
                    "core-proj-cycle",
                    &[("name", FluentValue::from(name))],
                )));
            }
            _ => {}
        }

        let task_cfg = tasks.get(name).ok_or_else(|| {
            RunError::config(tf(
                "core-proj-task-missing",
                &[("name", FluentValue::from(name))],
            ))
        })?;

        color.insert(name.to_string(), 1);
        let mut unique_deps = Vec::new();
        let mut seen = HashSet::new();
        if let TaskConfig::Detailed(table) = task_cfg {
            let resolved = table.resolve_for_current_os();
            if resolved.matches_current_platform() {
                for dep in &resolved.deps {
                    if seen.insert(dep.clone()) {
                        unique_deps.push(dep.clone());
                    }
                }
            }
        }

        for dep in &unique_deps {
            visit(dep, tasks, color, order, in_degree, dependents)?;
            dependents
                .entry(dep.clone())
                .or_default()
                .push(name.to_string());
        }

        in_degree.insert(name.to_string(), unique_deps.len());
        color.insert(name.to_string(), 2);
        order.push(name.to_string());
        Ok(())
    }

    visit(root, tasks, &mut color, &mut order, &mut in_degree, &mut dependents)?;

    let ready: VecDeque<String> = order
        .iter()
        .filter(|n| in_degree.get(*n).copied().unwrap_or(0) == 0)
        .cloned()
        .collect();

    Ok(TaskDag {
        nodes: order,
        in_degree,
        dependents,
        ready,
    })
}

/// Populate `${args}`, `${1}`..`${N}`, `${args.<i>}`, and declared `params` / `args`
/// into `var_ctx`, applying defaults and validating `choices` and `type` constraints.
///
/// Returns `true` when `extra_args` were not explicitly referenced by any command template
/// and should therefore be appended to the final command for backward compatibility.
fn populate_arg_vars(
    var_ctx: &mut HashMap<String, String>,
    params: &[ResolvedTaskParam],
    extra_args: &[String],
    raw_cmds: &[&str],
    task_name: &str,
) -> Result<bool, RunError> {
    let joined_args = extra_args
        .iter()
        .map(|a| shell_quote(a))
        .collect::<Vec<_>>()
        .join(" ");
    var_ctx.insert("args".to_string(), joined_args);

    for (idx, val) in extra_args.iter().enumerate() {
        var_ctx.insert((idx + 1).to_string(), val.clone());
        var_ctx.insert(format!("args.{idx}"), val.clone());
    }

    for (idx, param) in params.iter().enumerate() {
        let val = match extra_args.get(idx).cloned().or_else(|| param.default.clone()) {
            Some(v) => v,
            None if !param.required => String::new(),
            None => {
                return Err(RunError::config(tf(
                    "core-proj-task-missing-param",
                    &[
                        ("task", FluentValue::from(task_name)),
                        ("param", FluentValue::from(param.name.as_str())),
                        ("pos", FluentValue::from((idx + 1).to_string())),
                    ],
                )));
            }
        };

        if !param.choices.is_empty() && !param.choices.iter().any(|c| c == &val) {
            return Err(RunError::config(tf(
                "core-proj-task-invalid-choice",
                &[
                    ("task", FluentValue::from(task_name)),
                    ("param", FluentValue::from(param.name.as_str())),
                    ("val", FluentValue::from(val.as_str())),
                    ("choices", FluentValue::from(param.choices.join(", "))),
                ],
            )));
        }

        if let Some(ref kind) = param.arg_type {
            let valid = match kind.as_str() {
                "string" => true,
                "int" => val.parse::<i64>().is_ok(),
                "float" => val.parse::<f64>().is_ok_and(f64::is_finite),
                "bool" => matches!(
                    val.to_ascii_lowercase().as_str(),
                    "true" | "false" | "1" | "0" | "yes" | "no"
                ),
                _ => false,
            };
            if !valid {
                return Err(RunError::config(tf(
                    "core-proj-task-invalid-type",
                    &[
                        ("task", FluentValue::from(task_name)),
                        ("param", FluentValue::from(param.name.as_str())),
                        ("kind", FluentValue::from(kind.as_str())),
                        ("val", FluentValue::from(val.as_str())),
                    ],
                )));
            }
        }

        var_ctx.insert(param.name.clone(), val.clone());
        var_ctx.insert(format!("args.{}", param.name), val.clone());
        var_ctx.insert(format!("vars.{}", param.name), val);
    }

    if extra_args.is_empty() {
        return Ok(false);
    }

    let references_args = raw_cmds.iter().any(|cmd| {
        if cmd.contains("{args}") || cmd.contains("{args.") {
            return true;
        }
        if (1..=extra_args.len()).any(|i| cmd.contains(&format!("{{{i}}}"))) {
            return true;
        }
        params.iter().any(|p| {
            cmd.contains(&format!("{{{}}}", p.name))
                || cmd.contains(&format!("{{vars.{}}}", p.name))
                || cmd.contains(&format!("{{args.{}}}", p.name))
        })
    });

    Ok(!references_args)
}

/// SHA-256 task fingerprint state for `sources` / `generates` incremental skipping.
struct TaskFingerprint {
    stamp_file: PathBuf,
    digest: String,
    up_to_date: bool,
    cwd: PathBuf,
}

impl TaskFingerprint {
    fn write_digest(&self) -> Result<(), RunError> {
        if let Ok(cache) = CacheManager::new(&self.cwd) {
            return cache.with_file_lock(|| {
                crate::util::cache::atomic_write_bytes(&self.stamp_file, self.digest.as_bytes())
            });
        }
        crate::util::cache::atomic_write_bytes(&self.stamp_file, self.digest.as_bytes())
    }
}

fn compute_task_fingerprint(
    name: &str,
    table: &TaskTable,
    var_ctx: &HashMap<String, String>,
    resolved_cmds: &[String],
    resolved_env: &std::collections::BTreeMap<String, String>,
    cwd: &Path,
) -> Result<TaskFingerprint, RunError> {
    let mut generates_exist = true;
    for gen_pat in &table.generates {
        let expanded = VariableSubstitutor::substitute_string(gen_pat, var_ctx, false);
        let matched = collect_glob_matches(cwd, &expanded);
        if matched.is_empty() {
            generates_exist = false;
            break;
        }
    }

    let mut source_files = Vec::new();
    for src_pat in &table.sources {
        let expanded = VariableSubstitutor::substitute_string(src_pat, var_ctx, false);
        source_files.extend(collect_glob_matches(cwd, &expanded));
    }
    source_files.sort();
    source_files.dedup();

    let mut hasher = Sha256::new();
    for cmd in resolved_cmds {
        hasher.update(cmd.as_bytes());
        hasher.update(b"\0");
    }
    for (k, v) in resolved_env {
        hasher.update(k.as_bytes());
        hasher.update(b"=");
        hasher.update(v.as_bytes());
        hasher.update(b"\0");
    }
    for path in &source_files {
        let rel = path.strip_prefix(cwd).unwrap_or(path);
        hasher.update(rel.to_string_lossy().as_bytes());
        hasher.update(b"\0");
        if let Ok(bytes) = fs::read(path) {
            hasher.update((bytes.len() as u64).to_le_bytes());
            hasher.update(&bytes);
        }
    }
    let digest = format!("{:x}", hasher.finalize());

    let stamp_dir = CacheManager::new(cwd)
        .map(|c| c.cache_dir.join("tasks"))
        .unwrap_or_else(|_| cwd.join(".run_cache").join("tasks"));
    let safe_name: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let stamp_file = stamp_dir.join(format!("{safe_name}.sha256"));

    let up_to_date = generates_exist
        && !source_files.is_empty()
        && fs::read_to_string(&stamp_file)
            .is_ok_and(|prev| prev.trim() == digest);

    Ok(TaskFingerprint {
        stamp_file,
        digest,
        up_to_date,
        cwd: cwd.to_path_buf(),
    })
}

fn collect_glob_matches(root: &Path, pattern: &str) -> Vec<PathBuf> {
    if !has_glob_wildcard(pattern) {
        let p = Path::new(pattern);
        let candidate = if p.is_absolute() { p.to_path_buf() } else { root.join(p) };
        return if candidate.exists() { vec![candidate] } else { Vec::new() };
    }

    let norm_pat = pattern.replace('\\', "/");
    let Ok(re) = compile_glob(&norm_pat, !cfg!(windows)) else {
        return Vec::new();
    };

    // Walk from the longest literal directory prefix before the first glob wildcard
    // so patterns like `target/release/*.dylib` scan only `target/release`.
    let pat_components: Vec<&str> = norm_pat.split('/').collect();
    let mut walk_root = root.to_path_buf();
    for seg in &pat_components {
        if has_glob_wildcard(seg) {
            break;
        }
        if !seg.is_empty() && *seg != "." {
            let next = walk_root.join(seg);
            if next.is_dir() {
                walk_root = next;
            } else {
                break;
            }
        }
    }
    let skip_target = !pat_components.contains(&"target");
    let skip_node_modules = !pat_components.contains(&"node_modules");
    let skip_dot_build = !pat_components.contains(&".build");

    let mut matches = Vec::new();
    let mut stack = vec![walk_root];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if path.is_dir() {
                let fname = entry.file_name();
                if fname == ".git"
                    || (skip_target && fname == "target")
                    || (skip_node_modules && fname == "node_modules")
                    || (skip_dot_build && fname == ".build")
                {
                    continue;
                }
                stack.push(path);
            } else if re.is_match(&rel) {
                matches.push(path);
            }
        }
    }
    matches
}

/// Generic manifest-based project detector and runner driven by `[projects]` in `Run.toml`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProjectRunner;

impl ProjectRunner {
    /// Scan `start_dir` and up to 3 parent directories for known project manifests,
    /// stopping cleanly at `.git`, filesystem mount boundaries, or system temp roots.
    pub fn detect_project(
        start_dir: &Path,
        config: &Config,
        printer: Option<&Printer>,
    ) -> Option<(String, ProjectConfig, PathBuf)> {
        let projects = config.get_projects();
        let mut current = std::path::absolute(start_dir).unwrap_or_else(|_| start_dir.to_path_buf());

        for _ in 0..4 {
            for (proj_name, proj_cfg) in &projects {
                let Some(manifest_file) = proj_cfg.file.as_deref() else {
                    continue;
                };
                if has_glob_wildcard(manifest_file) {
                    let matches = find_matching_manifests(&current, manifest_file, true);
                    if let Some(first) = matches.first() {
                        if matches.len() > 1
                            && let Some(p) = printer
                        {
                            let names = matches
                                .iter()
                                .filter_map(|m| m.file_name())
                                .map(|n| format!("'{}'", n.to_string_lossy()))
                                .collect::<Vec<_>>()
                                .join(", ");
                            let chosen = first
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            p.info(&format!(
                                "Multiple manifest files matched '{manifest_file}' for project '{proj_name}': [{names}]. Using '{chosen}'."
                            ));
                        }
                        return Some((proj_name.clone(), proj_cfg.clone(), first.clone()));
                    }
                } else {
                    let manifest_path = current.join(manifest_file);
                    if manifest_path.exists() {
                        return Some((proj_name.clone(), proj_cfg.clone(), manifest_path));
                    }
                }
            }

            if current.join(".git").exists() {
                break;
            }
            let Some(parent) = current.parent() else {
                break;
            };
            if parent == current {
                break;
            }

            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                let Ok(cur_meta) = fs::metadata(&current) else {
                    break;
                };
                let Ok(par_meta) = fs::metadata(parent) else {
                    break;
                };
                if cur_meta.dev() != par_meta.dev() {
                    break;
                }
            }

            let cur_str = current.to_string_lossy();
            if matches!(cur_str.as_ref(), "/tmp" | "/var/tmp" | "/private/tmp") {
                break;
            }

            current = parent.to_path_buf();
        }

        None
    }

    /// Execute a detected project's two-step (`build` + `run`) or single-step (`command`) workflow.
    pub fn run_project(
        project_info: &(String, ProjectConfig, PathBuf),
        runner: &mut BaseRunner,
        extra_flags: &[String],
        run_args: &[String],
    ) -> Result<bool, RunError> {
        let (proj_name, proj_cfg, manifest_path) = project_info;
        let manifest_name = manifest_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| manifest_path.display().to_string());

        runner
            .printer
            .info(&format!("Detected project '{proj_name}' via {manifest_name}"));

        let out_dir = runner.options.out_dir.as_deref();
        let var_ctx =
            VariableSubstitutor::build_file_context(Some(manifest_path), None, out_dir);

        let build_step = proj_cfg
            .build
            .as_deref()
            .map(|s| VariableSubstitutor::substitute_string(s, &var_ctx, true));
        let run_step_cmd = proj_cfg
            .run
            .as_deref()
            .map(|s| VariableSubstitutor::substitute_string(s, &var_ctx, true));
        let command_step = proj_cfg
            .command
            .as_deref()
            .map(|s| VariableSubstitutor::substitute_string(s, &var_ctx, true));

        let mut dummy_out = String::new();
        let mut dummy_err = String::new();
        let mut dummy_mem = None;
        match (build_step, run_step_cmd, command_step) {
            (Some(build_cmd), Some(run_cmd), _) if !build_cmd.is_empty() && !run_cmd.is_empty() => {
                if !run_step(&build_cmd, extra_flags, runner, true, &mut dummy_out, &mut dummy_err, &mut dummy_mem)? {
                    return Ok(false);
                }
                run_step(&run_cmd, run_args, runner, false, &mut dummy_out, &mut dummy_err, &mut dummy_mem)
            }
            (_, _, Some(cmd)) if !cmd.is_empty() => {
                let mut combined = Vec::with_capacity(extra_flags.len() + run_args.len());
                combined.extend(extra_flags.iter().cloned());
                combined.extend(run_args.iter().cloned());
                run_step(&cmd, &combined, runner, false, &mut dummy_out, &mut dummy_err, &mut dummy_mem)
            }
            _ => Err(RunError::config(tf(
                "core-proj-missing-cmds",
                &[("name", FluentValue::from(proj_name))],
            ))),
        }
    }

    /// Collect the manifest file and any regular files under its sibling `src/` directory
    /// for watch-mode mtime tracking.
    pub fn get_watch_files(manifest_path: &Path) -> Vec<PathBuf> {
        let mut watch_list = vec![manifest_path.to_path_buf()];
        if let Some(proj_dir) = manifest_path.parent() {
            let src_dir = proj_dir.join("src");
            if src_dir.is_dir() {
                collect_files_recursive(&src_dir, &mut watch_list);
            }
        }
        watch_list
    }
}

/// Recursively append regular file paths beneath `dir` into `out`.
fn collect_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_files_recursive(&path, out);
        } else if path.is_file() {
            out.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::registry::RunnerOptions;
    use crate::core::test_support::TempDir;
    use crate::util::output::{Colors, Verbosity};

    fn make_base(opts: RunnerOptions) -> BaseRunner {
        let printer = Printer::with_colors(Verbosity::Info, Colors::new(false));
        BaseRunner::new(opts, None, None, &Config::default(), printer).expect("create BaseRunner")
    }

    #[test]
    fn test_split_compound_command_quotes_and_separators() {
        let cmds = split_compound_command(r#"echo "a && b"; echo 'c ; d' && true"#)
            .expect("split compound");
        assert_eq!(
            cmds,
            vec![
                vec!["echo".to_string(), "a && b".to_string()],
                vec!["echo".to_string(), "c ; d".to_string()],
                vec!["true".to_string()],
            ]
        );
        assert!(split_compound_command("   ").expect("empty").is_empty());
        assert!(split_compound_command("echo \"unclosed").is_err());
    }

    #[test]
    fn test_task_runner_is_task_and_dry_run_detailed() {
        let cfg = Config::from_toml_str(
            r#"
            [tasks.fmt]
            command = "echo formatting && echo done"
            sandbox = true
            restrict = true
            "#,
            None,
            None,
        )
        .expect("parse task config");

        assert!(TaskRunner::is_task("fmt", &cfg));
        assert!(!TaskRunner::is_task("missing", &cfg));

        let mut base = make_base(RunnerOptions {
            dry_run: true,
            ..RunnerOptions::default()
        });
        let ok = TaskRunner::run_task("fmt", &cfg, &["--check".to_string()], &mut base)
            .expect("run task");
        assert!(ok);
        assert!(base.options.sandbox);
        assert!(base.options.restrict);
    }

    #[test]
    fn test_project_runner_detect_and_watch_files() {
        let tmp = TempDir::new().expect("tempdir");
        let sub = tmp.path().join("a").join("b");
        fs::create_dir_all(&sub).unwrap();
        let src_dir = tmp.path().join("a").join("src");
        fs::create_dir_all(&src_dir).unwrap();
        let manifest = tmp.path().join("a").join("Cargo.toml");
        fs::write(&manifest, "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n").unwrap();
        let lib_rs = src_dir.join("lib.rs");
        fs::write(&lib_rs, "").unwrap();
        // Put .git in tmp root so walk finds Cargo.toml first
        fs::create_dir_all(tmp.path().join(".git")).unwrap();

        let cfg = Config::default();
        let printer = Printer::with_colors(Verbosity::Info, Colors::new(false));
        let detected = ProjectRunner::detect_project(&sub, &cfg, Some(&printer));
        let (name, _pcfg, path) = detected.expect("detect cargo project");
        assert_eq!(name, "cargo");
        assert_eq!(path, manifest);

        let watch = ProjectRunner::get_watch_files(&path);
        assert_eq!(watch.len(), 2);
        assert!(watch.contains(&manifest));
        assert!(watch.contains(&lib_rs));
    }

    #[test]
    fn test_project_runner_two_step_and_single_step_dry_run() {
        let tmp = TempDir::new().expect("tempdir");
        let manifest = tmp.path().join("Makefile");
        fs::write(&manifest, "all:\n\techo ok\n").unwrap();

        let cfg = Config::from_toml_str(
            r#"
            [projects.custom]
            file = "Makefile"
            build = "make {filename}"
            run = "./app"
            "#,
            Some(tmp.path().join("Run.toml")),
            Some(tmp.path()),
        )
        .expect("parse project config");

        let detected = ProjectRunner::detect_project(tmp.path(), &cfg, None).expect("detected");
        let mut base = make_base(RunnerOptions {
            dry_run: true,
            ..RunnerOptions::default()
        });
        let ok = ProjectRunner::run_project(
            &detected,
            &mut base,
            &["-j2".to_string()],
            &["--arg".to_string()],
        )
        .expect("run project");
        assert!(ok);
    }

    /// White-box test: `split_compound_command` handles escaped operators, empty clauses,
    /// and unclosed single quotes.
    #[test]
    fn test_split_compound_command_edge_cases() {
        let escaped = split_compound_command(r"echo a\&\&b \; c && echo ok").expect("escaped");
        assert_eq!(
            escaped,
            vec![
                vec!["echo", "a&&b", ";", "c"],
                vec!["echo", "ok"],
            ]
        );
        let empty_clauses = split_compound_command("echo 1 && ; echo 2 ; ").expect("empty");
        assert_eq!(empty_clauses, vec![vec!["echo", "1"], vec!["echo", "2"]]);
        assert!(split_compound_command("echo 'unclosed").is_err());
    }

    /// White-box test: `TaskRunner::run_task` short-circuits `&&` via `MockCommandExecutor`
    /// so the second command is never executed when the first fails.
    #[test]
    fn test_task_runner_short_circuits_and_via_mock() {
        use std::sync::Arc;
        use crate::model::options::MockCommandExecutor;
        use crate::core::base::ExecOutcome;

        let cfg = Config::from_toml_str(
            r#"
            [tasks]
            fail_chain = "cmd_one && cmd_two"
            "#,
            None,
            None,
        )
        .expect("cfg");
        let mut base = make_base(RunnerOptions::default());

        let mut mock = MockCommandExecutor::new();
        mock.expect_execute()
            .times(1)
            .withf(|spec| spec.cmd == vec!["cmd_one"])
            .returning(|_| Err(RunError::execution("exit 1")));
        base.set_executor(Arc::new(mock));

        let err = TaskRunner::run_task("fail_chain", &cfg, &[], &mut base).unwrap_err();
        assert!(err.to_string().contains("exit 1"));

        // Verify extra_args are appended ONLY to the final subcommand.
        let cfg2 = Config::from_toml_str(
            r#"
            [tasks]
            two = "step1 && step2"
            "#,
            None,
            None,
        )
        .expect("cfg2");
        let mut seq = mockall::Sequence::new();
        let mut mock2 = MockCommandExecutor::new();
        mock2
            .expect_execute()
            .times(1)
            .in_sequence(&mut seq)
            .withf(|spec| spec.cmd == vec!["step1"])
            .returning(|_| {
                Ok(ExecOutcome {
                    captured_stdout: String::new(),
                    elapsed_secs: 0.01,
                    memory_bytes: None,
                    ..Default::default()
                })
            });
        mock2
            .expect_execute()
            .times(1)
            .in_sequence(&mut seq)
            .withf(|spec| spec.cmd == vec!["step2", "--tail"])
            .returning(|_| {
                Ok(ExecOutcome {
                    captured_stdout: String::new(),
                    elapsed_secs: 0.01,
                    memory_bytes: None,
                    ..Default::default()
                })
            });
        base.set_executor(Arc::new(mock2));
        assert!(
            TaskRunner::run_task("two", &cfg2, &["--tail".to_string()], &mut base).unwrap()
        );
    }
}
