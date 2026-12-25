---
id: root
title: Workspace guidance
---

Use `%program% -h` for command syntax, or `%program% help env reset` for a specific command. Help
accepts a group name alone too, as in `%program% help env`. The plain `%program% context topics` index lists
every topic except itself. Read `%program% context context` for how to read and cite topics.

## Set up and run a workspace

- Start with `%program% context guide` for onboarding and project documentation.
- Read `%program% context init` to create a workspace in the current directory.
- Read `%program% context repo` to manage the repository declarations.
- Read `%program% context setup` to reconcile checkouts and apply workspace configuration.
- Read `%program% context env` to create, inspect, reset, clean, or destroy feature environments.
- Read `%program% context provision` to provision them or run configured cleanup.
- Read `%program% context service` to manage and observe services.

## Work with Git across repositories

- Read `%program% context status` and `%program% context diff` to check worktree state and changes.
- Read `%program% context fetch`, `%program% context pull`, and `%program% context push` for remotes.
- Read `%program% context connect` and `%program% context disconnect` to change upstream tracking.
- Read `%program% context checkout` to adopt a branch in an environment.
- Read `%program% context merge` to integrate a local ref. Put the ref last, after the targets.
- Read `%program% context reset` to reset selected worktrees to a ref, or `%program% context restack`
  to replay a stack of environment branches.
- Read `%program% context standalone` to update and freeze standalone repository pins.
- Read `%program% context prune` to remove artifacts that configuration no longer declares.

## Inspect and check

- Read `%program% context inspect` to find checkouts, dependencies, agent configuration, plugins, and artifact paths.
- Read `%program% context plugin` to run a dashboard plugin's observation or action without the dashboard.
- Read `%program% context doctor` to check the workspace and report each result.
- Read `%program% context dashboard` for the terminal overview and its shortcuts.
- Read `%program% context lint` to run checks over projects, environments, or changed files.
- Read `%program% context exit-codes` for what each exit code and an interrupt mean.
- Read `%program% context variables` for the environment variables the CLI reads and their defaults.
- Read `%program% context logging` for log records and the `-v` and `WINTER_LOG_LEVEL` switches.
- Read `%program% context tracing` for what a command sends when tracing is on.
