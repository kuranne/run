# English core execution, test runner, benchmark, stress, project, and language handler messages for `run`.

# BaseRunner
core-base-stdin-prefix = Failed to open stdin file
core-base-stdin-is-dir = Failed to open stdin file '{ $path }': Is a directory
core-base-stdin-open-failed = Failed to open stdin file '{ $path }': { $err }
core-base-cmd-not-found = Command '{ $prog }' not found.
core-base-compile-failed-code = Compilation failed with exit code { $code }
core-base-exec-failed-code = Execution failed with exit code { $code }
core-base-compile-timeout = Compilation timed out after { $secs } seconds.
core-base-exec-timeout = Execution timed out after { $secs } seconds.
core-base-mem-limit-exceeded = Memory limit exceeded ({ $used_mb } MB > { $limit_mb } MB).
core-base-stdin-read-failed = Failed to read from stdin: { $err }
core-base-invalid-flags-quoting = Invalid quoting in --flags: { $raw }
core-base-invalid-args-quoting = Invalid quoting in --argument: { $raw }
core-base-expect-outside = Access denied: Expectation file '{ $path }' is outside the workspace. Use -f / --force to override.
core-base-expect-force = Using expectation file outside workspace due to --force: { $path }
core-base-empty-cmd = Cannot execute an empty command.
core-base-suspicious-compile = Rejected suspicious flag in compilation command: { $cmd }
core-base-suspicious-run = Rejected suspicious flag in command: { $cmd }
core-base-compiling = Compiling ({ $label })
core-base-compile-spinner-failed = Compilation failed
core-base-compiled = Compiled
core-base-output-matches = Output matches { $path }
core-base-output-mismatch = Output mismatch with { $path }
core-base-expect-read-failed = Failed to read expectation file '{ $path }': { $err }
core-base-binary-generated = Binary generated successfully: { $path }

# CompilerRunner / Registry / REPL
core-engine-no-cache = Cache disabled via --no-cache
core-engine-suspicious-file-refuse = Refusing to process file with suspicious characters: { $path }. Use -f / --force to override.
core-engine-suspicious-file-force = Processing file with suspicious characters due to --force: { $path }
core-engine-skip-excluded-file = { $name } is in exclude files
core-engine-skip-excluded-ext = { $ext } file is exclude extensions
core-engine-unsupported-ext = Unsupported extension: { $ext }
core-engine-no-multi-files = No supported files found for multi-compile
core-engine-multi-failed = Multi-file compilation failed: { $err }
core-engine-process-failed = Failed to process { $path }: { $err }
core-registry-no-multi = { $name } does not support multi-file compilation.
core-repl-unsupported-lang = Unsupported --lang/--repl language '{ $lang }'. Supported: c, cpp, rs, py, go, js, sh.

# TestcasesRunner
core-test-none-matched = No test cases in '{ $dir }' matched --filter '{ $filter }'.
core-test-none-found = No matching test pairs found in '{ $dir }'. Expected *.in + *.out or in*.txt + out*.txt.
core-test-discovered = Discovered { $total } test case(s) in { $dir }
core-test-banner = === Running Test Suite ({ $total } cases) ===
core-test-read-input-failed = Test #{ $num } ({ $path }) failed to read input: { $err }
core-test-mismatch-case = Output mismatch with { $path } ({ $case })
core-test-case-exception = Test #{ $num } ({ $case }) failed with exception: { $err }
core-test-passed-ratio = Passed: { $passed }/{ $total }
core-test-summary-header = === Test Summary ===
core-test-passed-pct = Passed: { $passed }/{ $total } ({ $pct }%)

# BenchRunner
core-bench-no-targets = No target files provided for --bench.
core-bench-warmup-step = warmup { $step }/{ $warmup }
core-bench-run-step = run { $step }/{ $runs }
core-bench-abort-failed = Benchmark aborted: { $label } failed during { $step }
core-bench-abort-err = Benchmark aborted during { $step }: { $err }
core-bench-compare-faster = Compare: { $faster } is { $ratio }x faster than { $slower } (median { $fast_med } vs { $slow_med })
core-bench-compare-equal = Compare: { $a } and { $b } have equal median ({ $med })
core-bench-report-mem = Peak Memory: { $mem }
core-bench-modern-head = Bench { $label } ({ $runs } runs, { $warmup } warmup)
core-bench-modern-metrics = min { $min } · med { $med } · mean { $mean } · p95 { $p95 } · max { $max }{ $mem_part }
core-bench-plain-head = { $label } ({ $runs } runs, { $warmup } warmup)
core-bench-plain-metrics = min: { $min } | median: { $med } | mean: { $mean } | p95: { $p95 } | max: { $max }{ $mem_part }

# StressRunner
core-stress-no-sol = No solution file provided for --stress.
core-stress-gen-missing = Generator file not found: { $path }
core-stress-brute-missing = Brute/reference file not found: { $path }
core-stress-checker-missing = Checker file not found: { $path }
core-stress-preparing = Preparing stress test targets ({ $runs } runs, seed { $start }..={ $end })
core-stress-sol-build-failed = Solution build failed: { $msg }
core-stress-gen-build-failed = Generator build failed: { $msg }
core-stress-brute-build-failed = Brute build failed: { $msg }
core-stress-checker-build-failed = Checker build failed: { $msg }
core-stress-seed-label = seed { $seed }
core-stress-gen-failed = Generator failed on iteration #{ $iter } (seed { $seed })
core-stress-gen-error = Generator error on iteration #{ $iter } (seed { $seed }): { $err }
core-stress-brute-failed = Brute/reference failed on iteration #{ $iter } (seed { $seed }). Saved fail.in in { $dir }
core-stress-brute-error = Brute/reference error on iteration #{ $iter } (seed { $seed }): { $err }
core-stress-sol-nonzero = Solution exited non-zero on iteration #{ $iter } (seed { $seed }). Saved fail.in, expected.out, actual.out in { $dir }
core-stress-sol-error = Solution failed on iteration #{ $iter } (seed { $seed }): { $err }. Saved fail.in in { $dir }
core-stress-mismatch = Mismatch on iteration #{ $iter } (seed { $seed }). Saved fail.in, expected.out, actual.out in { $dir }
core-stress-all-passed = All { $runs } stress tests passed (seeds { $start }..={ $end })

# InteractiveRunner
core-inter-prep-failed = Failed to prepare interactor { $path }: { $err }
core-inter-session = Interactive session: { $target } <-> { $interactor }
core-inter-passed = Interactive judge passed in { $secs }s ({ $lines } exchange lines)
core-inter-failed = Interactive judge failed (target={ $target_exit }, interactor={ $interactor_exit })
core-inter-transcript = Transcript (recent exchanges):
core-inter-error = Interactive session error: { $err }
core-inter-no-target = No target file provided
core-inter-file-missing = File not found: { $path }
core-inter-no-artifact = No executable artifact produced for { $path }
core-inter-pipe-sol-in = Failed to open target stdin pipe
core-inter-pipe-sol-out = Failed to open target stdout pipe
core-inter-pipe-int-in = Failed to open interactor stdin pipe
core-inter-pipe-int-out = Failed to open interactor stdout pipe
core-inter-timeout = Interactive session timed out after { $secs } seconds.

# ProjectRunner / TaskRunner
core-proj-quoting-compound = Invalid quoting in compound command: { $cmd }
core-proj-quoting-clause = Invalid quoting in command clause: { $clause }
core-proj-no-tasks = No tasks defined in Run.toml.
core-proj-cycle = Cyclic task dependency detected involving '{ $name }'.
core-proj-task-missing = Task '{ $name }' not found in Run.toml.
core-proj-task-empty-cmd = Task '{ $name }' must define a non-empty command string.
core-proj-task-skip-os = Task '{ $name }' skipped on current platform.
core-proj-parallel-panic = Parallel task worker panicked
core-proj-task-missing-keys = Task '{ $name }' must define 'cmd', 'cmds', 'command', or 'deps'.
core-proj-task-dir-missing = Task '{ $name }' directory does not exist: { $path }
core-proj-task-up-to-date = Task '{ $name }' is up to date.
core-proj-task-ignored = Task '{ $name }' command failed (ignored via ignore_error).
core-proj-task-ignored-err = Task '{ $name }' command failed ({ $err }) (ignored via ignore_error).
core-proj-task-missing-param = Task '{ $task }' missing required parameter '{ $param }' (position { $pos }).
core-proj-task-invalid-choice = Task '{ $task }' parameter '{ $param }' got '{ $val }', expected one of: { $choices }.
core-proj-task-invalid-type = Task '{ $task }' parameter '{ $param }' expects type '{ $kind }', got '{ $val }'.
core-proj-missing-cmds = Project '{ $name }' must define 'command' or both 'build' and 'run'.

# Language Handlers
core-c-no-main = Could not find a 'main' function in any of the provided C/C++ files.
core-c-compiling-threads = Compiling { $count } files using { $threads } threads...
core-c-build-failed = Build failed during compilation phase.
core-custom-quoting-cmd = Invalid quoting in language command template: { $tmpl }
core-custom-empty-cmd = Language command template expanded to empty command.
core-custom-quoting-run = Invalid quoting in language run template: { $tmpl }
core-custom-missing-runner = No runner, compile, or command specified for language: { $lang }
core-custom-unknown-type = Unknown language type '{ $kind }' for { $lang }
core-custom-no-config = No custom configuration found for { $path }
core-java-no-main-class = Could not extract main class from { $path }
core-java-invalid-main-class = Invalid main class name: { $name }
core-java-built = Java classes compiled successfully for { $name }
core-java-no-sources = No Java source files provided for multi-compile.
core-py-venv-force = Using venv '{ $venv }' with non-matching owner UID { $uid } due to --force
core-py-venv-skip = Skipping venv '{ $venv }': python binary owned by UID { $owner_uid } (current UID is { $current_uid }). Use -f / --force to override.
core-py-using-venv = Using venv: { $venv }
core-py-not-found = Not found python runtime path.
core-rust-read-failed = Failed to read { $path }: { $err }
core-rust-invalid-pkg = Invalid cargo package name containing path traversal characters: '{ $pkg }'
core-rust-building = Building { $mode }...
core-rust-no-pkg = Could not parse package name from Cargo.toml
core-rust-target-escape = Target binary '{ $bin }' escapes target directory '{ $dir }'
core-rust-bin-missing = Binary not found at { $path }
core-script-empty-list = Interpreter candidate list is empty.
core-script-not-found = Interpreter not found. Tried: { $list }
core-script-unsupported = Unsupported script extension: { $ext }
