---
kind: changed
---

`winter workspace --help` lists `help` and `context` under `Help:` and leaves out the tracing and log-level variables,
which `context tracing` and `context logging` cover. `-V` prints the version beside `--version`. Every command's help
puts its description before `Usage:`, describes each argument and option, keeps notes under `Examples:` or in the
description, and fits 100 columns. `help <topic>` for a guide names the `context` command that prints it.
