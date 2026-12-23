---
kind: changed
breaking: true
---

`winter workspace init` no longer creates `CLAUDE.md` and never touches an existing one, and its `--json` document no
longer has a `claude_md` field. `winter workspace doctor` no longer requires `CLAUDE.md`; it only warns of one that is
not empty, has no line `@AGENTS.md` and is not a symbolic link to `AGENTS.md`.

## Upgrade

Breaking: `winter workspace init` no longer creates `CLAUDE.md` or reports `claude_md` in its `--json` output. Stop
reading that field. An existing `CLAUDE.md` can stay or be deleted; if a tool you use reads only `CLAUDE.md`, create it
in new workspaces with the line `@AGENTS.md`.
