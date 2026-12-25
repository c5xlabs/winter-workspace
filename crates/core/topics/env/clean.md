---
id: env/clean
title: Remove untracked files from worktrees
---

`%program% env clean <PATTERNS>...` removes the untracked files and directories of each worktree the patterns
select, as `git clean -fd` does. It is destructive and cannot be undone: nothing it removes can be brought back, so run
it with `--dry-run` first.

Ignored files stay, and so does a repository nested inside a worktree. Changes to tracked files are not touched.
See `%program% context provision/clean` for configured provisioning cleanup.

## Selection

Each pattern is `<env>/<repo>`, either half a glob, and a bare `<env>` takes every worktree of the environment. A pinned
worktree is never cleaned, even when a pattern names it. A matched worktree that is not there is warned about and
skipped. An environment named literally that does not exist is refused with exit 1.

## Confirmation and options

The command first checks every selected worktree for untracked paths. If all are empty, it stops after this
first listing. Otherwise, only the confirmation prompt shows the initial listing. It prints every untracked path,
says that this cannot be undone, and asks `Continue?`, even for one worktree, reading the answer from
stdin, a pipe included. `n`, `no` or an empty line exits 1 with `aborted`. If stdin closes before an answer, the
command exits 1 and suggests `--yes`. A read error reports its cause and exits 1. In each case nothing is changed.

When the first listing finds any paths, the command revisits every worktree, even one that had no untracked
paths. A file created after the listing can therefore be removed too. The final report says what was removed.

- `--yes` or `--force` skips the prompt and its preview, but still checks every worktree first.
- `--dry-run` skips the prompt and reports the second listing when there is one. It removes nothing.
- `--json` prints one event per line, as below. It cannot ask, so it needs `--yes`, `--force` or `--dry-run`.

## Results and recovery

Each path is written as git prints it: a directory ends with `/`, and a name that holds unusual characters is quoted.
Each worktree's paths are written as soon as it is cleaned. With no worktree left, the text says `No worktrees matched`;
with nothing untracked, `Nothing to clean`.

`--json` writes, in this order:

- `target_missing`, one per matched worktree that is not there, with `env`, `repo`, and `reason`.
- `clean_started` with `dry_run`.
- `repo_clean`, one per worktree reached, with `env`, `repo`, `count`, and `paths`, an empty one included.
- `clean_completed` with `success` and `total`, and, when the run stopped, `failure` with `env`, `repo`, `message`, and
  `unattempted`.

If git fails during the first listing, the command ends before reporting any events and removes nothing.

Worktrees are then cleaned one at a time. When git fails on one, the run stops there and reports it and the worktrees
not reached, which are not touched: the paths listed for it and for those before it are gone for good. Under
`--dry-run` a failure of the second listing stops the run the same way, and nothing is gone. Fix the cause, then run
again.

The exit code is 0 when every worktree was cleaned, or listed, and 1 on a failure or a declined question; unsupported
arguments exit 2.

Read `%program% context safety` before you run a destructive command.
