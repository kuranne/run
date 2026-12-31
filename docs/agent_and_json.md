# AI Agent & `--json` Integration Guide

`run --json` is designed for LLM agents, CI pipelines, and editor extensions that need deterministic, parseable results without ANSI codes or interactive prompts.

---

## 1. Self-Discovery (`--json-schema`)

An agent can inspect the exact Draft 2020-12 JSON Schema in one command:

```bash
run --json-schema
```

---

## 2. Guarantees of `--json`

- **Single JSON object on `stdout`**: Human logs, spinners, and banners are suppressed; child `stdout` and `stderr` are captured inside JSON fields so `json.loads()` / `jq` always succeeds.
- **Structured errors**: Even early failures (missing file, invalid `Run.toml`, unsupported extension) emit valid JSON with `"ok": false`, non-zero `"exit_code"`, and populated `"errors"`.
- **Strictly non-interactive**: Never spawns `fzf` or interactive stdin prompts.

---

## 3. Common Agent Recipes

```bash
# Compile & run with inline input
run --json main.c --stdin-text "5 10\n"

# Run filtered test suite and inspect failed cases
run --json --test-dir cases/ --filter "edge_*" main.c

# Micro-benchmark and inspect min/median/p95/max + peak RSS
run --json --bench 10 --warmup 2 main.c

# Differential fuzzing: get failing seed + saved counterexample paths in JSON
run --json sol.c --stress gen.py brute.py --runs 100

# Native compact single-line JSON (preserves standard RunJsonReport field names)
run --json --compact --max-output-chars 500 main.c

# Run a multi-level task DAG with per-stage reports in `stages`
run --json --compact --task verify-app

# Stream newline-delimited progress events live (`task_start`, `task_skip`, `task_done`, ..., `summary`)
run --jsonl --compact --task verify-app
```

---

## 4. Built-in `--compact`, `--jsonl` & Wrapper Script

- **Native `--json --compact [--max-output-chars <N>]`**: Emits single-line JSON using the standard `RunJsonReport` field names (including `stages` for task DAGs), stripping `null`/empty/`false` fields, collapsing passing outputs/cases to summaries and counts, and truncating failing outputs/diffs to `N` characters (default `500` under `--compact`).
- **Live `--jsonl`**: Emits NDJSON events (`task_start`, `task_skip`, `task_done`, `compile_done`, `run_done`, `test_case`, `bench_done`, `stress_done`, `warning`, `error`) flushed immediately as each stage finishes, concluding with a final `summary` event.
- **Agent skill**: [`.agents/skills/run-cli/SKILL.md`](../.agents/skills/run-cli/SKILL.md)
- **Legacy compact wrapper**: [`.agents/skills/run-cli/scripts/run_compact.py`](../.agents/skills/run-cli/scripts/run_compact.py)

Prefer built-in `run --json --compact --max-output-chars <N>` for zero extra process overhead. If you need the ultra-short legacy schema (`s`, `mem_mb`, `failures`), call `run_compact.py`:

```bash
python3 .agents/skills/run-cli/scripts/run_compact.py main.c --stdin-text "5 10\n"
python3 .agents/skills/run_cli/scripts/run_compact.py --max-chars 300 -- --test-dir cases/ main.c
```

---

## 5. MCP Server Mode (`--mcp`)

`run --mcp` starts a Model Context Protocol (MCP) stdio server powered by `rmcp`, allowing Antigravity, Claude Desktop, Cursor, VS Code, or Codex to invoke `run` natively without spawning shell commands.

### Exposed Tools & Resources

| Kind | Name / URI | Description |
|------|------------|-------------|
| Tool | `run_code` | Compile and run files, projects, tasks, or `PATH` commands (`--json`) |
| Tool | `run_tests` | Run a `--test-dir` suite with optional `--filter` globbing |
| Tool | `bench_code` | Micro-benchmark with `--bench` and `--warmup` |
| Tool | `stress_test` | Differential fuzzing with `--stress <GEN> <BRUTE>` |
| Tool | `doctor` | Inspect installed compilers, runtimes, debuggers, and sandboxes |
| Tool | `clean_cache` | Clear `run`'s persistent compilation cache |
| Tool | `init_project` | Initialize `Run.toml` (`--init`) or scaffold a template (`--new`) |
| Tool | `list_tasks` | List declared `[tasks]` in `Run.toml` (`--list`) |
| Tool | `run_task` | Execute a declared `[tasks.<name>]` entry (supports optional `compact`, `max_output_chars`, `parallel`) |
| Resource | `run://json-schema` | JSON Schema for `run --json` structured reports |

`run_code`, `run_tests`, and `run_task` also accept optional `compact` (`bool`) and `max_output_chars` (`integer`) parameters.

### Client Configuration (`mcpServers`)

```json
{
  "mcpServers": {
    "run": {
      "command": "run",
      "args": ["--mcp", "--mcp-root", "/path/to/workspace"]
    }
  }
}
```

Pass `--mcp-root <DIR>` to confine all `cwd` and file path arguments within a specific workspace directory. Built-in `SecurityManager` rules remain enforced (`--unsafe` and `--force` are omitted from MCP tool schemas).
