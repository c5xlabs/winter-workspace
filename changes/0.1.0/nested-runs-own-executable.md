---
kind: fixed
---

Nested workspaces work when `winter-workspace` is not on `PATH`, as in a `winter` launcher install: `winter workspace
env create`, `status` and `env destroy` drive each nested workspace with the running executable, by its absolute path,
and never start a `winter-workspace` found on `PATH`. Errors name a nested command as the program was invoked, such as
`winter workspace status --json`.
