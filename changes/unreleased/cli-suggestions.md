---
kind: added
---

`winter workspace` suggests close matches for mistyped commands, options, values and guides and includes more examples
and a `context variables` guide. Use `--yes` on `env clean`, `env destroy`, `prune`, `reset` and `provision clean` to
skip confirmation without overriding safety checks. In `context topics --json`, `text` now lists plain rows without the
index itself instead of Markdown bullets; scripts can read the unchanged `next` array for topic IDs.
