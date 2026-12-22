---
kind: added
---

The managed safety block of `AGENTS.md` now ends with an `@AGENTS.winter.md` import while that file exists: `winter
workspace init` places it and `winter workspace setup` keeps it current, adding none when `AGENTS.md` imports the file
already. Set `import_agents_winter = false` to leave it out, and `winter workspace doctor` warns when nothing imports
`AGENTS.winter.md`.
