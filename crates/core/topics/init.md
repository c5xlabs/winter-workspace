---
id: init
title: Create a workspace here
---

Start in a fresh scratch directory outside a real workspace or checkout. Check that no ancestor contains
`.winter/config.toml` before running the built binary by its absolute path.

Run `%program% init` in that directory to make a workspace there. It writes `.winter/config.toml` with this
binary's workspace version and places the safety rules in `AGENTS.md`, ending them with an `@AGENTS.winter.md` import
when that file exists and no line of `AGENTS.md` outside a fenced code block imports it already;
`import_agents_winter = false` in the configuration leaves the import out. It creates no `CLAUDE.md` and never touches
one that exists. Existing user content is preserved; an `AGENTS.md` that cannot take the rules is reported as a warning. An existing configuration is
refused without changes. The command clones nothing and does not run git.

Declare repositories with `%program% repo add https://example.com/repo.git`, then reconcile them with
`%program% setup`. Read `%program% context guide` for the setup topics, or
`%program% context guide/walkthrough` to be led through setup step by step.
