---
kind: added
---

The managed safety block of `AGENTS.md` now ends with an `@AGENTS.winter.md` import while that file exists: `winter
workspace init` places it and `winter workspace setup` keeps it current, adding none when `AGENTS.md` imports the file
already, as an `@AGENTS.winter.md` token anywhere in a line outside code does. Set `import_agents_winter = false`,
`init` honouring one already in `.winter/config.local.toml`, to leave it out. `winter workspace doctor` warns when
nothing imports `AGENTS.winter.md`; when the import is opted out, its remedy names only the line to add by hand.
