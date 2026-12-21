# Changelog

See the [Workspace installation instructions](README.md#-installation).

## 0.1.0

### Added

- Install Winter Workspace with `winter install workspace <version>` and run it as `winter workspace …` or as
  `winter-workspace` directly. It manages a development workspace whose feature environments span all your repositories,
  each with its own services and data, so many agents can build and test in parallel; `winter workspace init`, `repo add`
  and `setup` create one from an empty directory.
- `doctor` and `lint` check the workspace against itself, `inspect` finds paths, dependencies and configuration, `--json`
  gives agents structured output, and `winter-workspace context` serves built-in guidance.
- `dashboard` shows the whole workspace live in your terminal: the git state of every repository in every environment, the
  running services, the agents and the diagnostics, with keys to act on them. Plugins in `~/.config/winter/plugins/` add
  actions and labels in every workspace you open.
- Standalone repositories contribute skills, agents, context and hooks, which the workspace projects into Claude Code,
  Codex and OpenCode without touching your application repositories.
- `env create <name>` adds a worktree of every project on a branch named for the environment and gives it a port window of
  its own; `env export` prints its variables for a shell, and `env destroy` tears it down, services included.
- `status`, `diff`, `fetch`, `pull`, `push` and `merge` act across every repository at once, targeted with `<env>/<repo>`
  patterns, and `checkout`, `connect`, `reset` and `restack` manage environment branches.
- `provision <env>` brings an environment to a working state in three re-runnable stages, `dependency`, `resource` and
  `data`, and `provision clean` takes it back down.
- `service up`, `down`, `restart`, `status` and `logs` drive Docker, process-compose or tmux through one interface, for
  one environment or the whole workspace.

### Installing

See [Installation](https://github.com/c5xlabs/winter-workspace#-installation).

The first release: see its [commit history](https://github.com/c5xlabs/winter-workspace/commits/e8f98fe7c64f6dcafa69acb183d9058a2948ee47).
