# Changelog

See the [Workspace installation instructions](README.md#-installation).

## 0.1.0

### Upgrade notes

Breaking: `winter workspace init` no longer creates `CLAUDE.md` or reports `claude_md` in its `--json` output. Stop
reading that field. An existing `CLAUDE.md` can stay or be deleted; if a tool you use reads only `CLAUDE.md`, create it
in new workspaces with the line `@AGENTS.md`.

### Added

- Install Winter Workspace with `winter install workspace <version>` and run it as `winter workspace …` or as
  `winter-workspace` directly. It manages a development workspace whose feature environments span all your repositories,
  each with its own services and data, so many agents can build and test in parallel; `winter workspace init`, `repo add`
  and `setup` create one from an empty directory.
- `doctor` and `lint` check the workspace against itself, `inspect` finds paths, dependencies and configuration, `--json`
  gives agents structured output, and `winter workspace context` serves built-in guidance.
- The managed safety block of `AGENTS.md` now ends with an `@AGENTS.winter.md` import when that file exists and
  `AGENTS.md` does not import it elsewhere. `winter workspace setup` adds it to an existing block, so expect a change to
  `AGENTS.md`; without the block, add the line by hand, as `winter workspace doctor` now advises. Set
  `import_agents_winter = false` in `.winter/config.toml` to leave it out of the block.
- `dashboard` shows the whole workspace live in your terminal: the git state of every repository in every environment, the
  running services, the agents and the diagnostics, with keys to act on them. Plugins in `~/.config/winter/plugins/` add
  actions and labels in every workspace you open.
- Standalone repositories contribute skills, agents, context and hooks, which the workspace projects into Claude Code,
  Codex and OpenCode without touching your application repositories.
- `env create <name>` adds a worktree of every project on a branch named for the environment and gives it a port window of
  its own; `env export` prints its variables for a shell, and `env destroy` tears it down, services included.
- `status`, `diff`, `fetch`, `pull`, `push` and `merge` act across every repository at once, targeted with `<env>/<repo>`
  patterns, and `checkout`, `connect`, `reset` and `restack` manage environment branches.
- `winter workspace inspect plugins` lists every dashboard plugin declaration and why each is or is not enabled. `winter
  workspace doctor` has a new `plugins` section for your personal plugins and those of the workspace and its adopted
  extensions; it now fails when one is invalid or a duplicate, and warns when one is not granted.
- `winter workspace plugin observe` runs a dashboard plugin's observation from the command line for one or more subjects,
  and `winter workspace plugin act` runs an action for one, exactly as the dashboard would. A subject is `workspace`, an
  environment, `<env>/<repo>` or a standalone repository. `--request-only` prints the request without running the plugin.
- `provision <env>` brings an environment to a working state in three re-runnable stages, `dependency`, `resource` and
  `data`, and `provision clean` takes it back down.
- `service up`, `down`, `restart`, `status` and `logs` drive Docker, process-compose or tmux through one interface, for
  one environment or the whole workspace.

### Changed

- `winter workspace lint` now explains a reference to an extension from a file outside any extension by naming the
  extension and what to do about it, instead of calling the file a core module with a layering violation.
- The `winter workspace dashboard` no longer draws `~` for an observer that has not answered yet. Instead, one spinner
  beside the refresh status counts the plugins still observing, as in `⠹ 2 plugins`, on the workspace overview and in the
  environment detail header.
- `winter workspace context dashboard` now lists the tones a plugin's observations may use, and the time and size limits
  on plugin programs.
- `winter workspace setup` now keeps winter's untracked machine-local files out of `git status` in the workspace
  repository: `.winter/config.local.toml`, `.winter/state.toml`, `.winter/process-compose/` and the root
  `AGENTS.winter.md`, whatever `adopt_extensions` says. If you committed one of them, run `git rm --cached` on it to stop
  tracking it.
- `winter workspace init` no longer creates `CLAUDE.md` and never touches an existing one, and its `--json` document no
  longer has a `claude_md` field. `winter workspace doctor` no longer requires `CLAUDE.md`; it only warns of one that is
  not empty, has no line `@AGENTS.md` and is not a symbolic link to `AGENTS.md`.

### Fixed

- Help, built-in guidance, error messages and `doctor` results now name commands the way you ran the program: `winter
  workspace env create <env>` through `winter`, or `winter-workspace env create <env>` when run directly. Service messages
  no longer suggest `winter service`, which does not exist. The safety block in `AGENTS.md` always says `winter
  workspace`, and `winter workspace setup` updates one that said `winter-workspace`.
- Two `winter workspace setup` runs at the same time no longer fail with `path exists and is not a symlink` or `is not a
  directory` when one installs a skill just before the other does.
- `winter workspace service up` now starts process-compose and tmux services in a workspace that has not enabled the
  legacy CLI. Each service loads its scope's variables through `env export <scope> --resolve` of the Workspace binary that
  started it, instead of the legacy `winter env`, and the tmux doctor check probes that same binary.
- `winter workspace setup` now clones a standalone whose path lies below `.winter/ext/`, and `winter workspace repo add
  --standalone --path` refuses a reserved location, anywhere in `projects/` or `.winter` outside `.winter/ext/`, before it
  writes the configuration.

### Installing

See [Installation](https://github.com/c5xlabs/winter-workspace#-installation).

The first release: see its [commit history](https://github.com/c5xlabs/winter-workspace/commits/650a3c1238ea7962f1390862b68ae8a27a71bd13).
