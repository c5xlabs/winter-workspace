---
kind: changed
---

`winter workspace setup` now keeps winter's untracked machine-local files out of `git status` in the workspace
repository: `.winter/config.local.toml`, `.winter/state.toml`, `.winter/process-compose/` and the root
`AGENTS.winter.md`, whatever `adopt_extensions` says. If you committed one of them, run `git rm --cached` on it to stop
tracking it.
