---
id: doctor
title: Check the workspace and report each result
---

`%program% doctor` checks the workspace and reports one result for each thing it checked. It repairs nothing: a
check only reads, and a remediation is text that names the command to run, never something doctor runs.

Each result has a source, a name, a status, a message, and a remediation that may be absent. The status is `pass`,
`warn`, or `fail`. Only a `fail` makes the command exit 1; warnings alone exit 0.

## What it checks

The sources run in this order, and the results of one source stay together:

1. `core`: the `git` binary, `.winter/config.toml`, each project and standalone repository, each env's worktrees, the
   extension symlinks, `CLAUDE.md`, and the import of `AGENTS.winter.md`.
2. `port`: the port configuration invariant and the registry against the env directories.
3. `env-vars`: each `[env.<name>.vars]` band that names an env that does not exist.
4. `project`: the `doctor` probe of the workspace, when it declares one.
5. Each adopted extension, under its prefix or name: its `doctor` probe and its manifest.
6. `service-<backend>` or `services`: the checks of each service provider.
7. `provision`: the manifest of each `[provision]` handler.
8. `skills`: whether each harness discovers the workspace and extension skills.
9. `agents`: the agent copies, the uniqueness of agent names, and the targets of agent model overrides.
10. `plugins`: the dashboard's plugin declarations, resolved as the dashboard resolves them at launch. An enabled one
    passes; an `invalid` or `duplicate` one fails; a `not granted` workspace or extension plugin, an older `plugin.py`,
    and an unresolved `plugin.` keybinding each warn. Each message carries the inventory's reason. A declaration whose
    extension is not adopted gives no row, nor does a workspace without plugins. No plugin program runs.

A missing `CLAUDE.md` is fine and gives no row: Claude Code reads `AGENTS.md` without one. A `CLAUDE.md` that holds a
line `@AGENTS.md`, is empty, or is `AGENTS.md` itself through a symbolic link passes; any other `CLAUDE.md`, or one that
cannot be read, is a warning, never a failure.

When `AGENTS.winter.md` exists and `AGENTS.md` does not import it, a warning says so; otherwise there is no such row.
An `@AGENTS.winter.md` or `@./AGENTS.winter.md` token anywhere in a line imports it, as in
`- IMPORTANT: @AGENTS.winter.md`, except inside a fenced code block or an inline code span. With
`import_agents_winter = false` in the configuration the import is the user's to make: the warning stays, and its
remedy names only the line to add by hand.

The core Git check covers general availability. A pass does not guarantee support for `env reset`, which needs
`--no-lazy-fetch` (Git 2.45 or newer).

Under `adopt_extensions = "none"` the extension probes and the agent rows are left out; the workspace skill rows and the
plugin rows remain.

## Report

The human report groups the results by source, one line each: a glyph, the name, and the message. A failed result with a
remediation prints it on the next line after `→`. A footer closes the report: `✓ <total> pass` or
`! <warns> warn / <total> total` on stdout, and `✗ <fails> fail / <warns> warn / <total> total` on stderr.

## Options

- `--json` prints one event per line instead of the report: `started`, then one `probe_result` for each result with
  `source`, `name`, `status`, `message`, and `remediation` (`null` when absent), then `finished` with `total`, `fails`,
  and `warns`. No footer is printed.

A configuration that does not load, or a directory outside a workspace, prints its error on stderr and nothing on stdout.
