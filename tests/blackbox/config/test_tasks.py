"""Black-box CLI [tasks] execution, compound operators, and argument forwarding tests."""

from __future__ import annotations

from pathlib import Path
from typing import Callable

from conftest import combined_output, strip_ansi


def test_tasks_simple_compound_and_quoted_operators(
    work_dir: Path, run_cli: Callable[..., object]
) -> None:
    (work_dir / "Run.toml").write_text(
        "[tasks]\n"
        'echo_args = "python3 -c \\"import sys; print(\'ARGS:\' + \'|\'.join(sys.argv[1:]))\\""\n'
        'chain_ok = "python3 -c \\"print(\'STEP1\')\\" && python3 -c \\"print(\'STEP2\')\\""\n'
        'chain_fail = "python3 -c \\"import sys; sys.exit(1)\\" && python3 -c \\"print(\'SKIPPED_STEP\')\\""\n'
        'semi_ok = "python3 -c \\"print(\'SEMI1\')\\" ; python3 -c \\"print(\'SEMI2\')\\""\n'
        "quoted = \"python3 -c \\\"import sys; print('Q:' + sys.argv[1])\\\" 'a && b ; c'\"\n",
        encoding="utf-8",
    )

    r_args = run_cli(["echo_args", "one", "two"])
    assert r_args.returncode == 0, combined_output(r_args)
    assert "ARGS:one|two" in r_args.stdout

    r_ok = run_cli(["chain_ok"])
    assert r_ok.returncode == 0, combined_output(r_ok)
    assert r_ok.stdout.index("STEP1") < r_ok.stdout.index("STEP2")

    r_fail = run_cli(["chain_fail"])
    assert r_fail.returncode == 1
    non_task = [l for l in strip_ansi(combined_output(r_fail)).splitlines() if "[ TASK ]" not in l]
    assert all("SKIPPED_STEP" not in l for l in non_task)

    r_semi = run_cli(["semi_ok"])
    assert r_semi.returncode == 0, combined_output(r_semi)
    assert r_semi.stdout.index("SEMI1") < r_semi.stdout.index("SEMI2")

    r_q = run_cli(["quoted"])
    assert r_q.returncode == 0, combined_output(r_q)
    assert "Q:a && b ; c" in r_q.stdout


def test_tasks_vars_deps_sha256_sources_params_and_list(
    work_dir: Path, run_cli: Callable[..., object]
) -> None:
    (work_dir / "src.txt").write_text("v1\n", encoding="utf-8")
    (work_dir / "Run.toml").write_text(
        "[vars]\n"
        'out_file = "artifact.txt"\n\n'
        "[tasks.base]\n"
        'desc = "base step"\n'
        'cmd = "python3 -c \\"from pathlib import Path; p=Path(\'base_count.txt\'); p.write_text(str(int(p.read_text())+1) if p.exists() else \'1\')\\""\n\n'
        "[tasks.build]\n"
        'desc = "compile artifact"\n'
        'deps = ["base"]\n'
        'sources = ["src.txt"]\n'
        'generates = ["${vars.out_file}"]\n'
        "cmds = [\n"
        '  "python3 -c \\"from pathlib import Path; Path(\'${vars.out_file}\').write_text(Path(\'src.txt\').read_text())\\""\n'
        "]\n\n"
        "[tasks.all]\n"
        'desc = "diamond dag"\n'
        'deps = ["base", "build"]\n\n'
        "[tasks.deploy]\n"
        'desc = "deploy with params"\n'
        'params = ["env", "tag"]\n'
        'cmd = "python3 -c \\"print(\'DEPLOY:${env}:${tag}\')\\""\n\n'
        "[tasks.cyc_a]\n"
        'deps = ["cyc_b"]\n'
        "[tasks.cyc_b]\n"
        'deps = ["cyc_a"]\n',
        encoding="utf-8",
    )

    # 1. --list shows tasks with params & descriptions
    r_list = run_cli(["--list"])
    assert r_list.returncode == 0, combined_output(r_list)
    assert "build — compile artifact" in r_list.stdout
    assert "deploy <env> <tag> — deploy with params" in r_list.stdout

    # 2. Diamond DAG runs `base` only once, and generates artifact.txt
    r_all1 = run_cli(["all"])
    assert r_all1.returncode == 0, combined_output(r_all1)
    assert (work_dir / "artifact.txt").read_text(encoding="utf-8") == "v1\n"
    assert (work_dir / "base_count.txt").read_text(encoding="utf-8") == "1"

    # 3. Second build skips because SHA-256 of sources + generates match
    r_b2 = run_cli(["build"])
    assert r_b2.returncode == 0, combined_output(r_b2)
    assert "Task 'build' is up to date." in strip_ansi(r_b2.stdout)

    # 4. Modifying source triggers rebuild
    (work_dir / "src.txt").write_text("v2\n", encoding="utf-8")
    r_b3 = run_cli(["build"])
    assert r_b3.returncode == 0, combined_output(r_b3)
    assert (work_dir / "artifact.txt").read_text(encoding="utf-8") == "v2\n"

    # 5. Justfile-style params via `-- <argv>` and missing param error
    r_dep = run_cli(["deploy", "--", "prod", "v1.0.0"])
    assert r_dep.returncode == 0, combined_output(r_dep)
    assert "DEPLOY:prod:v1.0.0" in r_dep.stdout

    r_dep_missing = run_cli(["deploy", "--", "prod"])
    assert r_dep_missing.returncode == 1
    assert "missing required parameter 'tag'" in strip_ansi(combined_output(r_dep_missing))

    # 6. Cycle detection
    r_cyc = run_cli(["cyc_a"])
    assert r_cyc.returncode == 1
    assert "Cyclic task dependency" in strip_ansi(combined_output(r_cyc))


def test_tasks_platforms_parallel_deps_and_cache_stats_gc(
    work_dir: Path, run_cli: Callable[..., subprocess.CompletedProcess[str]]
) -> None:
    """Verify OS-conditional tasks, parallel leaf deps, --cache-stats, and --cache-gc."""
    import sys

    other_os = "windows" if sys.platform != "win32" else "linux"
    host_os = "windows" if sys.platform == "win32" else ("macos" if sys.platform == "darwin" else "linux")
    (work_dir / "Run.toml").write_text(
        f"[tasks.dep_a]\n"
        f'cmd = "python3 -c \\"print(\'DEP_A\')\\""\n'
        f"[tasks.dep_b]\n"
        f'cmd = "python3 -c \\"print(\'DEP_B\')\\""\n'
        f"[tasks.par]\n"
        f'deps = ["dep_a", "dep_b"]\n'
        f'cmd = "python3 -c \\"print(\'PAR_DONE\')\\""\n'
        f"[tasks.skip_me]\n"
        f'platforms = ["{other_os}"]\n'
        f'cmd = "python3 -c \\"import sys; sys.exit(9)\\""\n'
        f"[tasks.os_override]\n"
        f'cmd = "python3 -c \\"print(\'BASE\')\\""\n'
        f"[tasks.os_override.{host_os}]\n"
        f'cmd = "python3 -c \\"print(\'HOST_OVERRIDE\')\\""\n',
        encoding="utf-8",
    )

    r_par = run_cli(["par"])
    assert r_par.returncode == 0, r_par.stdout + r_par.stderr
    assert "DEP_A" in r_par.stdout
    assert "DEP_B" in r_par.stdout
    assert "PAR_DONE" in r_par.stdout

    r_skip = run_cli(["skip_me"])
    assert r_skip.returncode == 0, r_skip.stdout + r_skip.stderr
    assert "[ SKIP ]" in r_skip.stdout

    r_ov = run_cli(["os_override"])
    assert r_ov.returncode == 0, r_ov.stdout + r_ov.stderr
    assert "HOST_OVERRIDE" in r_ov.stdout

    r_stats = run_cli(["--cache-stats", "--cache-gc"])
    assert r_stats.returncode == 0, r_stats.stdout + r_stats.stderr
    assert "Cache bucket:" in r_stats.stdout
    assert "Pruned " in r_stats.stdout


def test_tasks_multilevel_dag_json_timeout_cwd_env_args_and_target_cache(
    work_dir: Path, run_cli: Callable[..., object]
) -> None:
    """Verify multi-level parallel DAG (depends_on), --json stages purity, timeout_secs, cwd, RUSTFLAGS, args, and target/ outputs."""
    import json
    import time

    (work_dir / "sub_a").mkdir()
    (work_dir / "sub_b").mkdir()
    (work_dir / "target" / "release").mkdir(parents=True)
    (work_dir / "input.txt").write_text("v1\n", encoding="utf-8")
    (work_dir / "Run.toml").write_text(
        "[tasks.a]\n"
        'cwd = "sub_a"\n'
        'env = { RUSTFLAGS = "-D warnings", STAGE_TAG = "A" }\n'
        'cmd = "python3 -c \\"import os, time; time.sleep(0.25); print(os.path.basename(os.getcwd()) + \':\' + os.environ.get(\'RUSTFLAGS\', \'\') + \':\' + os.environ.get(\'STAGE_TAG\', \'\'))\\""\n\n'
        "[tasks.b]\n"
        'cwd = "sub_b"\n'
        'cmd = "python3 -c \\"import os, time; time.sleep(0.25); print(os.path.basename(os.getcwd()))\\""\n\n'
        "[tasks.mid]\n"
        'depends_on = ["a", "b"]\n'
        'cmd = "python3 -c \\"print(\'MID\')\\""\n\n'
        "[tasks.top_a]\n"
        'depends_on = ["mid"]\n'
        'cmd = "python3 -c \\"print(\'TOP_A\')\\""\n\n'
        "[tasks.top_b]\n"
        'depends_on = ["mid"]\n'
        'cmd = "python3 -c \\"print(\'TOP_B\')\\""\n\n'
        "[tasks.verify]\n"
        'depends_on = ["top_a", "top_b"]\n'
        'cmd = "python3 -c \\"print(\'VERIFY_OK\')\\""\n\n'
        "[tasks.slow]\n"
        "timeout_secs = 0.2\n"
        'cmd = "python3 -c \\"import time; time.sleep(5)\\""\n\n'
        "[tasks.bad_rustflags]\n"
        'env = { RUSTFLAGS = "-C link-arg=-Wl,-rpath,/tmp" }\n'
        'cmd = "python3 -c \\"print(\'SHOULD_NOT_RUN\')\\""\n\n'
        "[tasks.build_arg]\n"
        'cmd = "python3 -c \\"print(\'BUILD:\' + \'{profile}\' + \':\' + \'{workers}\')\\""\n'
        "[tasks.build_arg.args.profile]\n"
        'default = "debug"\n'
        'choices = ["debug", "release"]\n'
        "[tasks.build_arg.args.workers]\n"
        'default = "2"\n'
        'type = "int"\n\n'
        "[tasks.cached_target]\n"
        'inputs = ["input.txt"]\n'
        'outputs = ["target/release/*.artifact"]\n'
        'env = { MODE = "one" }\n'
        'cmd = "python3 -c \\"from pathlib import Path; Path(\'target/release/out.artifact\').write_text(\'ok\'); print(\'BUILT_TARGET\')\\""\n',
        encoding="utf-8",
    )

    # 1. Multi-level DAG under --json emits pure JSON with mode="task" and all stages.
    t0 = time.monotonic()
    r_dag = run_cli(["--json", "--task", "verify"])
    elapsed = time.monotonic() - t0
    assert r_dag.returncode == 0, combined_output(r_dag)
    data = json.loads(r_dag.stdout)
    assert data["ok"] is True
    assert data["mode"] == "task"
    stage_names = [s["name"] for s in data["stages"]]
    assert set(stage_names) == {"a", "b", "mid", "top_a", "top_b", "verify"}
    stage_a = next(s for s in data["stages"] if s["name"] == "a")
    assert "sub_a:-D warnings:A" in stage_a["stdout"]
    stage_b = next(s for s in data["stages"] if s["name"] == "b")
    assert "sub_b" in stage_b["stdout"]
    assert elapsed < 3.0

    # 2. Task-level timeout_secs aborts slow task cleanly.
    r_to = run_cli(["--json", "--task", "slow"])
    assert r_to.returncode == 1
    to_data = json.loads(r_to.stdout)
    assert to_data["ok"] is False
    assert "timed out" in combined_output(r_to).lower()

    # 3. Suspicious RUSTFLAGS in task env is rejected without --unsafe.
    r_bad_rf = run_cli(["--json", "--task", "bad_rustflags"])
    assert r_bad_rf.returncode == 1
    assert "SHOULD_NOT_RUN" not in r_bad_rf.stdout

    # 4. Parameterized args with defaults, choices, and int type validation.
    r_def = run_cli(["build_arg"])
    assert r_def.returncode == 0, combined_output(r_def)
    assert "BUILD:debug:2" in r_def.stdout

    r_ok = run_cli(["build_arg", "--", "release", "8"])
    assert r_ok.returncode == 0, combined_output(r_ok)
    assert "BUILD:release:8" in r_ok.stdout

    r_choice_err = run_cli(["build_arg", "--", "invalid"])
    assert r_choice_err.returncode == 1
    assert "expected one of: debug, release" in strip_ansi(combined_output(r_choice_err))

    r_type_err = run_cli(["build_arg", "--", "release", "notanint"])
    assert r_type_err.returncode == 1
    assert "expects type 'int'" in strip_ansi(combined_output(r_type_err))

    # 5. inputs/outputs aliases match files under target/release/.
    r_c1 = run_cli(["--json", "--task", "cached_target"])
    assert r_c1.returncode == 0, combined_output(r_c1)
    assert "BUILT_TARGET" in r_c1.stdout
    r_c2 = run_cli(["--json", "--task", "cached_target"])
    assert r_c2.returncode == 0, combined_output(r_c2)
    c2_data = json.loads(r_c2.stdout)
    assert c2_data["stages"][0]["skipped"] is True
    assert c2_data["stages"][0]["skip_reason"] == "up_to_date"
