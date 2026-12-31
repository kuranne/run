# English error, config, cache, process, and security/sandbox messages for `run`.

err-cache-no-user-dir = Unable to determine user cache directory from environment
err-cache-load-failed = Failed to load cache, starting fresh.

err-process-interrupted = Interrupted by signal
err-process-wait4-empty = Blocking wait4 returned without status

err-sec-root-warning = Running as root/administrator is dangerous for compiling/running arbitrary code.
err-sec-root-override = { err-sec-root-warning } Proceeding due to override.
err-sec-root-blocked = Execution as root is blocked. Use --unsafe to override.
err-sec-dangerous-env = Rejected dangerous custom environment variable: { $key }
err-sec-suspicious-task-env = Rejected suspicious compiler flag in task env '{ $key }': { $val }
err-sec-suspicious-flag = Suspicious flag detected: { $flag }

err-config-loaded = Loaded config: { $path }
err-config-deprecated-section = Deprecated configuration section '[{ $old }]' is no longer supported; use '{ $replacement }' instead.
err-config-section-must-be-table = '{ $section }' section must be a table (dict)
err-config-core-must-be-list = 'core.{ $key }' must be a list
err-config-core-must-be-bool = 'core.{ $key }' must be a boolean
err-config-core-locale-str = 'core.locale' must be a string
err-config-sandbox-must-be-nonempty = sandbox '{ $key }' must be a non-empty string
err-config-sandbox-invalid-image = Invalid sandbox image name '{ $image }'
err-config-sandbox-dockerfile-missing = Configured sandbox Dockerfile '{ $path }' not found
err-config-sandbox-compose-missing = Configured sandbox compose file '{ $path }' not found
err-config-sandbox-must-be-bool = sandbox '{ $key }' must be a boolean
err-config-languages-must-be-array = 'languages' section must be an array of tables ([[languages]])
err-config-lang-must-be-table = Language config must be a table
err-config-lang-missing-name = Language config missing required 'name' field
err-config-lang-empty-name = Language config 'name' must be a non-empty string
err-config-lang-missing-exts = Language '{ $name }' missing required 'extensions' list
err-config-lang-exts-must-be-list = Language '{ $name }' 'extensions' must be a list
err-config-lang-missing-exec = Language '{ $name }' missing required 'runner', 'compile', or 'command' definition
err-config-invalid-section = Invalid '[{ $section }]' section: { $err }
err-config-file-not-found = Config file '{ $path }' not found
err-config-read-failed = Failed to read { $path }: { $err }
err-config-parse-failed = Failed to parse { $loc }: { $err }
err-config-root-must-be-table = Root of Run.toml must be a TOML table
err-config-invalid-languages = Invalid '[[languages]]' section: { $err }
err-config-invalid-project = Invalid '[projects.{ $name }]' section: { $err }
err-config-task-timeout-invalid = Invalid timeout_secs for task '{ $name }': must be a positive finite number.
err-config-task-params-and-args = Task '{ $name }' cannot define both 'params' and 'args'.
err-config-task-arg-invalid-type = Task '{ $name }' argument '{ $param }' has unsupported type '{ $kind }' (expected string, int, float, or bool).
err-config-task-parallel-bool = Task '{ $name }' field 'parallel' must be a boolean.

err-sandbox-timeout = Command '{ $program }' timed out during sandbox operation
err-sandbox-bwrap-missing = Bubblewrap ('bwrap') binary not found in PATH. Please install bubblewrap (bwrap) or use --sandbox with Docker/Podman.
err-sandbox-restrict-macos = --restrict is only supported on Linux (via Bubblewrap). On macOS, please use --sandbox (Docker/Podman) for isolation.
err-sandbox-restrict-other = --restrict is only supported on Linux (via Bubblewrap). Use --sandbox instead.
err-sandbox-no-engine = No container engine (Docker/Podman) found. Please install one to use --sandbox.
err-sandbox-image-empty = Container image name cannot be empty.
err-sandbox-image-leading-dash = Invalid container image '{ $image }': Image name cannot start with '-'.
err-sandbox-image-invalid-chars = Invalid container image '{ $image }': Image name contains invalid characters.
err-sandbox-image-invalid-oci = Invalid container image '{ $image }': Must be a valid OCI container image reference.
err-sandbox-dockerfile-not-found = Dockerfile '{ $path }' not found.
err-sandbox-no-dockerignore = No .dockerignore found in build context '{ $dir }'. Sensitive or large files may be included in build context.
err-sandbox-building-image = Building sandbox image '{ $image }' from { $path }...
err-sandbox-dockerfile-build-failed = Failed to build Dockerfile '{ $path }'.
err-sandbox-compose-starting = Starting docker-compose from { $file }...
err-sandbox-compose-failed = Failed to start docker-compose using { $file }
err-sandbox-persist-starting = Starting persistent sandbox container ({ $image })...
err-sandbox-persist-start-failed = Failed to start persistent container: { $err }
err-sandbox-persist-stopping = Stopping persistent sandbox container...
err-sandbox-persist-not-running = Persistent container is not running.
