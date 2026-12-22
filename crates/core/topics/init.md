---
id: init
title: Create a workspace here
---

Start in a fresh scratch directory outside a real workspace or checkout. Check that no ancestor contains
`.winter/config.toml` before running the built binary by its absolute path.

Run `winter-workspace init` in that directory to make a workspace there. It writes `.winter/config.toml` with this
binary's workspace version and places the safety rules in `AGENTS.md`, ending them with an `@AGENTS.winter.md` import
when that file exists and no line of `AGENTS.md` imports it already. It creates no `CLAUDE.md` and never touches
one that exists. Existing user content is preserved; an `AGENTS.md` that cannot take the rules is reported as a warning. An existing configuration is
refused without changes. The command clones nothing and does not run git.

Declare repositories with `winter-workspace repo add https://example.com/repo.git`, then reconcile them with
`winter-workspace setup`. Read `winter-workspace context guide` for the setup topics, or
`winter-workspace context guide/walkthrough` to be led through setup step by step.
