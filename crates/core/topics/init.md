---
id: init
title: Create a workspace here
---

Start in a fresh scratch directory outside a real workspace or checkout. Check that no ancestor contains
`.winter/config.toml` before running the built binary by its absolute path.

Run `%program% init` in that directory to make a workspace there. It writes `.winter/config.toml` with this
binary's workspace version and places the safety rules in `AGENTS.md`, ending them with an `@AGENTS.winter.md` import
when that file exists and `AGENTS.md` does not import it already, as `%program% context setup` describes under Safety
block. `import_agents_winter = false` in an existing `.winter/config.local.toml` leaves the import out. It creates no
`CLAUDE.md` and never touches
one that exists. Existing user content is preserved; an `AGENTS.md` that cannot take the rules is reported as a warning. An existing configuration is
refused without changes. The command clones nothing, does not run git, and writes no
exclude: `%program% setup` keeps winter's machine-local files out of `git status`, as its Workspace excludes section
lists.

Declare repositories with `%program% repo add https://example.com/repo.git`, then reconcile them with
`%program% setup`. Read `%program% context guide` for the setup topics, or
`%program% context guide/walkthrough` to be led through setup step by step.
