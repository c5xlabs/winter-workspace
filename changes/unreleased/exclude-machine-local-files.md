---
kind: changed
---

`winter workspace setup` now keeps winter's machine-local files out of `git status` in the workspace repository: its
managed exclude blocks list `.winter/config.local.toml`, `.winter/state.toml`, `.winter/process-compose/`, and
`AGENTS.winter.md` at the workspace root, whatever `adopt_extensions` says.
