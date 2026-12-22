---
kind: fixed
---

Help, `context` guidance, error remedies, warnings, service provider messages, dashboard messages and `doctor` results
name commands as the program was invoked, such as `winter workspace env create <env>` under the launcher, which sets
`WINTER_INVOKED_AS`; without it they name `winter-workspace`. Service messages no longer name `winter service`, which
does not exist, and `service status` warnings and remedies follow the invoked name too. Exported values, diffs, user
commands in dashboard failures, a probe's own remediation and other output passed through are written unchanged. The
safety block that `init` and `setup` write into `AGENTS.md` always says `winter workspace`, and `setup` refreshes a
block that said `winter-workspace`. The program reads `WINTER_INVOKED_AS` once and keeps it from every process it
starts.
