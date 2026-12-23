---
id: plugin/observe
title: Run a plugin's observation from the command line
---

`%program% plugin observe <plugin>/<observation> <subject>...` resolves plugins exactly as the dashboard does at
launch and runs one observation over the named subjects as the dashboard would. Only an enabled plugin runs; one that
is `not granted`, `invalid`, `duplicate`, or `not adopted` is refused with the inventory's reason, and nothing runs.

A subject is `workspace`, a standalone's name, an environment's name for its header, or `<env>/<repo>` for a worktree.
A subject whose scope the observation does not declare is refused, naming the declared scopes. A subject the dashboard
could not send, such as an absent worktree or an environment whose worktrees cannot all be read, is refused with why.

The request is the one the dashboard sends for those subjects, in the order named, split into batches that fit the
request limit. Each batch is handed once to the observation's program in the plugin directory, with the invocation's
environment, a 10 second deadline, and 1 MiB bounds on request and reply, as in the dashboard.

Each item prints one line: `<subject>: spans [<tone>] <text>...` and whether a target was returned, `empty`,
`error: <reason>` for an error the observer reported, or `invalid: <reason>` for a result the dashboard marks failed:
`the reply has no result for this ref`, `the reply has more than one result for this ref`, or that the result is not
exactly one of spans, empty, or error, or a part of it (such as a tone) is invalid. A result for a ref that was not
sent is ignored, as in the dashboard. A batch that fails as a whole prints, for each subject, the reason the dashboard
records in Diagnostics, such as `its program did not end in time`, or that the reply is not one JSON
object with an `items` array. A subject too large to send even alone is reported.

Options:

- `--request-only` prints each request, byte for byte, one per line, and runs nothing.
- `--show-target` prints each target's value; otherwise only whether one was returned is shown, and in the `--json`
  `reply` each item's `target` reads `true`, so the reply is the program's own bytes only with `--show-target`. A reply that is not one
  `{"items": [...]}` object, such as one with a debug line around it, cannot be searched for targets and is null
  unless `--show-target` is given.
- `--json` prints one document: `observation`, `batches` (each with `request`, the raw `reply` or null, `subjects`,
  `error`, and `items` with `subject`, `result` of `spans`, `empty`, `error`, or `invalid`, and `spans`, `target`, or
  `reason`), and `oversized`. With `--request-only` it holds `requests` instead of `batches`.

The command exits 0 when every item has spans or is empty, 1 when any item or batch failed or a refusal ran
nothing, and 130 when an interrupt stopped the program; no later batch starts.
