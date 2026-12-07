# English TUI labels, tabs, prompts, and modal titles for `run --tui`.

tui-state-running = RUNNING
tui-state-ready = READY
tui-sidebar-filter-title = Filter: /{ $query }▌
tui-sidebar-workspace-filter = Workspace (/{ $query })
tui-sidebar-workspace-marked = Workspace ({ $count } marked)
tui-sidebar-workspace = Workspace
tui-tab-output = 1 Output
tui-tab-diff = 2 Diff
tui-tab-tests = 3 Tests ({ $count })
tui-bench-title = Bench ({ $runs } runs, { $warmup } warmup) · min { $min } · med { $med } · mean { $mean } · p95 { $p95 } · max { $max }
tui-empty-output = Press 'r' to run or 'b' to benchmark the selected target.
tui-empty-diff = No --expect diff recorded.
tui-empty-tests = No batch test cases yet. Run with --test-dir <dir>.
tui-test-collapse-hint = [Ctrl+O collapse]
tui-test-expand-hint = [Ctrl+O expand]
tui-test-expected = Expected:
tui-test-actual = Actual:
tui-footer-keys = Space Multi · r Run · b Bench · a Args · / Filter · i Stdin · d TestDir · w Watch · p Preset · q Quit
tui-modal-stdin-title = Stdin Editor (Esc / Ctrl+S save · Ctrl+X clear)
tui-modal-stdin-placeholder = Type stdin lines here...▌
tui-modal-test-dir-title = Select --test-dir (Enter select · Esc cancel)
tui-modal-test-dir-none = [None / Disable --test-dir]
tui-modal-args-title = Runtime Args & Limits (Tab switch · Enter/Esc save)
tui-field-runtime-args = Runtime Args
tui-field-timeout = Timeout (s)
tui-field-mem-limit = Mem Limit
