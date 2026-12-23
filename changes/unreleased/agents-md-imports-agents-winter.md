---
kind: added
---

The managed safety block of `AGENTS.md` now ends with an `@AGENTS.winter.md` import when that file exists and
`AGENTS.md` does not import it elsewhere. `winter workspace setup` adds it to an existing block, so expect a change to
`AGENTS.md`; without the block, add the line by hand, as `winter workspace doctor` now advises. Set
`import_agents_winter = false` in `.winter/config.toml` to leave it out of the block.
