---
kind: fixed
---

Two `winter workspace setup` runs in one workspace no longer fail each other: the second says once on stderr that it is
waiting, waits for the first to end, then does its own work. The dashboard's setup actions wait their turn too. The lock
is `.winter/setup.lock`, which setup keeps out of the root's `git status`.

## Upgrade

Install this version with `winter install workspace <version>`, set `workspace` under `[versions]` in
`.winter/config.toml`, then run `winter workspace setup`. Upgrade every user of a shared workspace together: 0.1.0-rc.2
and earlier do not wait for another setup.
