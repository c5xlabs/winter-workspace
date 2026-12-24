---
id: service/up
title: Start services
---

`%program% service up PATTERNS... [--wait] [--timeout SECONDS]` launches the services the patterns select. Plain `up`
promises only that each launch was made: a service that dies right after its launch still exits 0. `--wait` confirms
that the services are running.
`service start` is the same command. No other option is accepted, so a flag of a backend is a usage error.

## Patterns

A pattern is `<scope>/<service>`; a scope is a feature environment or `workspace`. A bare `<scope>` means every service
of it. At least one pattern is required. Either half may be a glob, but a glob never matches `workspace`. Quote a glob
so the shell does not expand it.

When no pattern is `workspace` or starts with `workspace/`, the workspace's shared services are started first, then the
given patterns. Both are attempted, whatever the first came to. So patterns that select nothing still start the
workspace. With several providers, none of which declares a workspace service, the workspace start selects nothing: the
patterns are still started, but the command exits 1, naming `'workspace'`, and no wait runs.

## Failures

Calls are made one at a time, and the first that fails ends the start it belongs to: one line on stderr names the
failure, and one more names the calls not attempted, when there are any; an interrupted start writes no such line.
What had started stays started. With tmux, `up` of a scope whose session runs launches the selected services that are
stopped and leaves the running ones alone; it says the session is already running only when there was nothing to
launch. Two of them for one scope take turns: the later one waits, saying so once, for at most `--timeout` seconds, and
launches nothing the first did. A `service down` of the scope ends an `up` that is waiting for a `depends_on`
service to become ready: it launches nothing more, says the scope was stopped while it waited, and exits 1, so the
next `up` starts at once. No provision state is read: `up` does not require an earlier `provision`.

With tmux, the command of a service is not typed into its pane: `up` writes the service's launch line to
`.winter/logs/<service>.launch` of its scope, where it stays, and types a short line that runs it, so `cmd` has no
length limit. That typed line names the scope's paths, and a pane takes at most 4000 bytes of it. The line of a service
with an empty `cmd` is typed whole, as is any line when its launch file cannot be written, and the same limit holds. A service whose line is longer, as in a workspace of a very long path, is refused
before anything is sent for its scope: `up` exits 1 and names the service and the length. `service restart` and a
startup retry type the same line.

## Waiting

`--wait` polls the status of the given patterns, not of the implicit workspace start, once every start succeeded. It
passes only when every selected service is running and none is unhealthy, with or without a probe. Two kinds of service
are not meant to keep running and pass while stopped: a tmux service with an empty `cmd`, which only declares a pane to
use by hand, and a process-compose process that ended with exit code 0, such as a setup job. One that ended with any
other code fails the wait. A passed wait does not say the workload is prepared. A provider's native startup gate, such
as a compose healthcheck dependency, is the provider's own and separate from `--wait`; neither grants nor implies the
other's guarantee.

`--timeout` is a number of seconds, `120.0` by default, that is not negative and not too large to hold. It is the time
each start call is given and the time the wait is given. At least one poll always runs. A wait that times out writes one
line naming the timeout, the patterns, the services that are not running, unhealthy, or absent, and the providers whose
status failed. What a start call does with its time is the provider's own: `%program% context
guide/service-orchestration` says, for each provider, what `--timeout` bounds and what it does not.

## Exit code

0 when every start, and the wait when asked for, succeeded. A failing provider gives its own exit code, the implicit
workspace start's before the patterns'; the variables of a scope that cannot be computed, and a wait that times out,
give 1. Patterns that select nothing exit 1. A usage error, such as a refused `--timeout`, exits 2.

An interrupt while a start call runs lets it return, makes no later one and no wait, and exits 1. An interrupt during
the wait exits 130. One at any other time exits 1, at once.

With no active provider it exits 1 and names the configuration files that would activate one. A configuration under the
old `winter-service-<backend>/` directory alone also exits 1, naming where to move it.

Docker, process-compose, and tmux are the providers built in: `.winter/config/service-docker/config.toml`,
`.winter/config/service-process-compose/config.toml`, or `.winter/config/service-tmux/config.toml` under the workspace
root activates one.
