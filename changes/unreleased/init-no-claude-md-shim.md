---
kind: changed
breaking: true
---

`winter workspace init` no longer creates `CLAUDE.md` and never touches an existing one, and its `--json` document no
longer has a `claude_md` field. `winter workspace doctor` no longer fails for a missing `CLAUDE.md`; it warns only of a
`CLAUDE.md` that neither imports `AGENTS.md`, links to it, nor is empty.

## Upgrade

Stop reading `claude_md` from the `init --json` document. Keep or delete an existing `CLAUDE.md` as you like.
