---
kind: changed
---

`winter workspace --help` lists `help` and `context` under `Help:` and leaves out the tracing and log-level variables,
which `context tracing` and `context logging` cover. `-V` prints the version beside `--version`. Every command's help
puts its description before `Usage:`, lists and describes each argument and option, groups the options that choose where
it acts under `Target options:`, ends with a pointer to the `context` guide that covers it, and fits 100 columns. `help
<topic>` for a guide names the `context` command that prints it.
