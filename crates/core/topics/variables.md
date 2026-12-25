---
id: variables
title: Environment variables and their defaults
---

## Commands and diagnostics

- `WINTER_LOG_LEVEL` sets the log threshold. The default is `WARNING`; `-v` overrides it with `DEBUG`.
  Any valid value, including `NOTSET`, switches log records to `LEVEL origin: message` and enables additional
  records at or above the threshold. Read `%program% context logging` for the accepted levels.
- `WINTER_GIT_TIMEOUT_S` limits each fetch or push attempt to 40 seconds by default. Workspace sets no time limit
  on clone.
- Workspace sets `LANGUAGE` and `LC_ALL` to `C` for Git, overriding both caller settings.
  `env clean` also sets `LC_MESSAGES` to `C` for `git clean`.
- `GIT_SSH_COMMAND` selects the SSH command for Git. If unset, children get
  `ssh -o ConnectTimeout=10 -o ServerAliveInterval=30 -o ServerAliveCountMax=3`.
- `PATH` lists directories to search for programs. If unset, the search uses `/bin:/usr/bin`.
- `HOME` supplies the current user's home for path expansion. If unset, the CLI looks up the user's account.
- `TMPDIR` selects the scratch directory, including for temporary Git indexes. Unset or empty means `/tmp`.
- For unexpected failures and panics on armed threads, `RUST_LIB_BACKTRACE` takes precedence over `RUST_BACKTRACE`.
  If `RUST_LIB_BACKTRACE` is unset, the CLI uses `RUST_BACKTRACE`. A value of `0` disables capture; any other
  value enables it. With neither set, capture is off.
- Panic reports held for later printing use only `RUST_BACKTRACE`. They include a backtrace unless it is unset
  or `0`.
- `NO_COLOR` disables dashboard ANSI colors when nonempty. By default the terminal backend can emit colors.
- `TZ` selects the local time zone used for dashboard timestamps. The default is the system time zone; if the
  local offset cannot be determined, the dashboard uses UTC.

## Dashboard clipboard

- Nonempty `SSH_CONNECTION` or `SSH_TTY` disables desktop clipboard programs. With both unset or empty, the
  dashboard can use `pbcopy` on macOS and can try programs for the displays below.
- Nonempty `WAYLAND_DISPLAY` enables `wl-copy`; nonempty `DISPLAY` enables `xclip` and `xsel`. An unset or empty
  display variable disables its clipboard programs.
- Nonempty `TMUX` enables a copy to the tmux buffer, even if a desktop copy succeeds. Unset or empty skips the tmux
  buffer. If no program accepts the copy, the dashboard tries the terminal clipboard.

## Launcher and nested workspaces

- `WINTER_INVOKED_AS` supplies the command name in help and messages. The default is `winter-workspace`.
  Children do not inherit it.
- `WINTER_INVOCATION_CWD` gives `lint` its starting directory. Unset or empty means the current directory.
- `WINTER_NESTED_CHAIN` lists enclosing workspace roots, outermost first, separated by `:`. By default the list is
  empty. Nested calls use it to detect cycles.
- `VIRTUAL_ENV` identifies the virtual environment to drop from nested calls, including its `bin` directory on
  `PATH`. If unset, no directory is dropped. Nested calls also clear inherited `WINTER_*` names except
  `WINTER_LOG_LEVEL` and `WINTER_OTEL_*`, then set their own chain.

## Git checkout isolation

When unset, the following variables need no Workspace defaults. Git discovers the checkout from the working
directory and uses its normal configuration, index, refs and object storage.

- `env show` and `env reset` remove `GIT_CONFIG` from checkout queries so an inherited file cannot replace the
  checkout's configuration.
- Repository-local safety checks, including clone checks before `prune`, ignore inherited repository locators:
  `GIT_DIR`, `GIT_WORK_TREE`, `GIT_IMPLICIT_WORK_TREE`, `GIT_COMMON_DIR`, `GIT_INDEX_FILE`, `GIT_OBJECT_DIRECTORY`,
  `GIT_ALTERNATE_OBJECT_DIRECTORIES`, `GIT_NAMESPACE`, `GIT_GRAFT_FILE`, `GIT_SHALLOW_FILE`, `GIT_REPLACE_REF_BASE`
  and `GIT_PREFIX`. A hook's environment must not redirect a removal decision to another repository.
- Read-only Git status probes set `GIT_OPTIONAL_LOCKS` to `0` to avoid optional writes. The dashboard sets
  `GIT_TERMINAL_PROMPT` to `0` to disable terminal questions. Otherwise Git's own defaults apply when unset.

## Managed scope variables

`%program% env export SCOPE` shows the scope's variables. Workspace generates these defaults before applying
configuration bands:

- `WINTER_ENV` is `workspace` or the feature environment's name.
- `WINTER_ENV_INDEX` is `0` for `workspace` or the feature's index recorded in `[env_index]` in `.winter/state.toml`.
- `WINTER_PORT_BASE` is `base_port + index * ports_per_env` for a feature, with a default stride of 20 ports per
  environment. The workspace scope omits it by default.
- `WINTER_WORKSPACE_PORT_BASE` is the configured `base_port` (default 4000) in both scopes.
- `WINTER_SERVICE_PREFIX` is the configured `service_prefix` (default `winter` if absent or empty) in both scopes.

The caller's shell cannot override either port base. Configured environment bands can override either value or any
other managed variable. Both scopes apply `[env.workspace.vars]`; features then apply `[env.feature.vars]` and
`[env.<name>.vars]`, in that order. Later bands win. A workspace entry can set `WINTER_PORT_BASE` explicitly but
cannot reference it in a template. Read `%program% context env/export` for lookup and export rules.

## Services

Docker, tmux and process-compose resolve status ports from the scope's generated environment. They use
`WINTER_PORT_BASE` for feature ports and `WINTER_WORKSPACE_PORT_BASE` for workspace ports. For tmux and
process-compose, declared port expressions add their offset to that base.

- Docker `up` and `down` generate `WSD_PORT_<NAME>` for Compose only from a decimal `WINTER_PORT_BASE`.
  By default this generates no workspace ports. Setting `WINTER_PORT_BASE` in `[env.workspace.vars]` enables
  generation for workspace services too. Docker `status` uses `WINTER_WORKSPACE_PORT_BASE` for workspace Compose
  interpolation even with that override. Read `%program% context guide/service-orchestration` for port order.
- By default the dashboard uses the caller's Docker client. If the service launch environment sets any
  `DOCKER_*` variable (including `DOCKER_HOST` for the daemon address), `PATH` or `HOME`, the dashboard treats
  the Docker client as scoped. It shows status but disables actions, logs and resource sampling for that service.
- `WSD_UP_POLL_INTERVAL` sets the seconds between Docker readiness checks during `service up`. The service launch
  environment takes precedence over the caller's value. The default is 2 seconds.
- `XDG_RUNTIME_DIR` holds the fallback socket when the process-compose socket path is too long. If unset or empty,
  the CLI tries the first writable directory among `TMPDIR`, `TEMP`, `TMP`, `/tmp`, `/var/tmp`, `/usr/tmp` and the
  current directory, skipping empty values.
- `TMUX_TMPDIR` sets the base directory for tmux socket lookup. Unset or empty means `/tmp`.
- `SHELL` selects the shell for the tmux doctor probe. The default is `/bin/sh`.
- The tmux server receives `HOME`, `USER`, `LOGNAME`, `SHELL`, `TERM`, `LANG`, `LC_*`, `TMPDIR`, `TMUX_TMPDIR`,
  `XDG_RUNTIME_DIR`, `SSH_AUTH_SOCK`, `SSH_AGENT_PID`, `SSH_ASKPASS`, `KRB5CCNAME`, `DISPLAY`, `XAUTHORITY`,
  `WAYLAND_DISPLAY`, `DBUS_SESSION_BUS_ADDRESS` and `__CF_USER_TEXT_ENCODING` only when set. It starts with a fixed
  `PATH`; login shells rebuild their own.

## TLS, proxies and tracing

- On Linux, `SSL_CERT_FILE` names a PEM file of trusted certificates and `SSL_CERT_DIR` lists certificate
  directories separated by colons. HTTPS requests, including trace exports, use the platform trust store by
  default. Setting `SSL_CERT_FILE` or listing at least one nonempty directory replaces that store with the
  specified file, directories or both. Empty directory entries are ignored: `SSL_CERT_DIR=:` alone keeps the
  platform store.
- `HTTP_PROXY` and `HTTPS_PROXY` route requests through a proxy, `ALL_PROXY` supplies a fallback for trace export,
  and `NO_PROXY` lists destinations to bypass. Lowercase `http_proxy`, `https_proxy`, `all_proxy` and `no_proxy`
  also work. By default there is no configured proxy or bypass list.
- Trace export prefers uppercase names. For tmux health checks, the CLI reads `<scheme>_proxy` for each
  protocol and prefers lowercase names. This distinction also applies to the bypass list.
  With `REQUEST_METHOD` set, these checks ignore `HTTP_PROXY` but still allow `http_proxy`. Trace export instead
  bypasses all environment proxies, including `HTTPS_PROXY` and `ALL_PROXY`, whenever `REQUEST_METHOD` is present.
  By default `REQUEST_METHOD` is unset and both consumers use the proxy settings above.
- `WINTER_OTEL_EXPORTER_OTLP_ENDPOINT` sets the collector URL. Unset or blank means tracing is off.
  Setting `OTEL_SDK_DISABLED` to `true` disables tracing even with an endpoint; by default it does not. Generic
  `OTEL_EXPORTER_OTLP_*` settings are ignored.
- `WINTER_OTEL_EXPORTER_OTLP_HEADERS` adds headers to trace requests. By default there are no extra headers.
- `OTEL_RESOURCE_ATTRIBUTES` adds resource attributes, none by default. `OTEL_SERVICE_NAME` sets the service name,
  falling back to the `service.name` attribute and then `winter-workspace`.
- `TRACEPARENT` supplies the parent trace and sampling decision. Without a valid parent the command starts a new
  trace. `TRACESTATE` does not select a parent; a propagated child context replaces or clears it.
- `WINTER_LAUNCH_TIME` gives the span start in seconds since the Unix epoch, with an optional decimal fraction
  (for example, `1700000000.125`). A dot or comma separates the fraction; only the first nine digits count.
  If unset, invalid, zero, too large or in the future, the span starts when the CLI creates it.

The tracing SDK reads `OTEL_TRACES_SAMPLER`, `OTEL_TRACES_SAMPLER_ARG`, `OTEL_SPAN_ATTRIBUTE_COUNT_LIMIT`,
`OTEL_SPAN_EVENT_COUNT_LIMIT` and `OTEL_SPAN_LINK_COUNT_LIMIT`, but the CLI overrides them. It follows the parent
sampling decision, samples new traces and allows 128 attributes, 128 events and 128 links per span.

Read `%program% context tracing` for what the CLI sends and when.
