# Changelog

See the [Workspace installation instructions](README.md#-installation).

## 0.1.0

### Upgrade notes

Breaking: `winter workspace init` no longer creates `CLAUDE.md` or reports `claude_md` in its `--json` output. Stop
reading that field. An existing `CLAUDE.md` can stay or be deleted; if a tool you use reads only `CLAUDE.md`, create it
in new workspaces with the line `@AGENTS.md`.

<!-- -->

Breaking: `winter workspace service up --wait` now requires each selected service to be running, apart from a tmux
service with an empty `cmd` and a process-compose process that ended with exit code 0: give a service that is expected
to stop one of those forms, or leave it out of the waited patterns. The first `service up` of an environment after the
upgrade restarts its running process-compose services, and the shared ones, because each one loads its variables through
the version that started it.

<!-- -->

Install this version with `winter install workspace <version>`, set `workspace` under `[versions]` in
`.winter/config.toml`, then run `winter workspace setup`. Upgrade every user of a shared workspace together: 0.1.0-rc.2
and earlier do not wait for another setup.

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
- The `winter workspace dashboard` grid shows what a plugin observer reports as the plugin's own text, without its id in
  front, so more of the text fits. The failed and unavailable marks still name the plugin, as `github:!` and `github:?`,
  and environment detail still names it in the Contributions section.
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
- The README and `winter workspace context service` now state that services run through tmux or process-compose are
  supported on Linux only for now. On macOS, `service down` and `service restart` cannot stop tmux services, and a crashed
  process-compose daemon is not recovered; the Docker provider has no such known limit.
- `service up --wait` now fails, naming each service that is not running, when a service died right after its launch, with
  or without a health check; a tmux service with an empty `cmd` and a process-compose process that ended with exit code 0
  still pass. With tmux, a repeated `service up` launches the services that are stopped instead of only saying that the
  session is already running, and plain `service up` says that it launched services, not that it started them. A tmux
  service still running its launch prelude, such as its env file, reads `unknown` until it reaches its `cmd`, and the
  process-compose daemon stays up after its last process ends, until `service down`.

### Fixed

- Help, built-in guidance, error messages and `doctor` results now name commands the way you ran the program: `winter
  workspace env create <env>` through `winter`, or `winter-workspace env create <env>` when run directly. Service messages
  no longer suggest `winter service`, which does not exist. The safety block in `AGENTS.md` always says `winter
  workspace`, and `winter workspace setup` updates one that said `winter-workspace`.
- Two `winter workspace setup` runs at the same time no longer fail with `path exists and is not a symlink` or `is not a
  directory` when one installs a skill just before the other does.
- `winter workspace env create` refuses a name that matches an existing environment when case is ignored, such as `Beta`
  beside `beta`, and names the existing one; the exact name of an existing environment still reconciles it. The docker
  provider runs no docker command for a compose project name, the prefix and the environment, with uppercase letters:
  `service status` lists such an environment's docker services as stopped and its other `service` commands and `env
  destroy` refuse them, so none of them stops or reports another project's containers.
- `winter workspace env destroy` keeps the workspace exclude block of an environment directory it keeps, so the files left
  in it stay out of `git status`. Run the command again once they are deleted to remove the directory and the block.
- Nested workspaces work when `winter-workspace` is not on `PATH`, as in a `winter` launcher install: `winter workspace
  env create`, `status` and `env destroy` drive each nested workspace with the running executable, by its absolute path,
  and never start a `winter-workspace` found on `PATH`. Errors name a nested command as the program was invoked, such as
  `winter workspace status --json`.
- `winter workspace service up` now starts process-compose and tmux services in a workspace that has not enabled the
  legacy CLI. Each service loads its scope's variables through `env export <scope> --resolve` of the Workspace binary that
  started it, instead of the legacy `winter env`, and the tmux doctor check probes that same binary.
- Two `winter workspace setup` runs in one workspace no longer fail each other: the second says once on stderr that it is
  waiting, waits for the first to end, then does its own work. The dashboard's setup actions wait their turn too. The lock
  is `.winter/setup.lock`, which setup keeps out of the root's `git status`.
- `winter workspace setup` now clones a standalone whose path lies below `.winter/ext/`, and `winter workspace repo add
  --standalone --path` refuses a reserved location, anywhere in `projects/` or `.winter` outside `.winter/ext/`, before it
  writes the configuration.
- With tmux, `winter workspace service down` of a scope ends a `service up` of that scope that is waiting for a
  `depends_on` service to become ready: that `up` launches nothing more, says the scope was stopped while it waited, and
  exits 1. The next `service up` of the scope no longer waits for it and starts at once.
- With tmux, `winter workspace service up`, `service restart` and a startup retry start a service whatever the length of
  its `cmd`, also in a workspace of a long path: the command is no longer cut off and left unrun in its pane. A line that
  a pane still cannot take, longer than 4000 bytes, is refused before anything is sent, naming the service.
- With tmux, two `service up` of one scope at once, or one right after the other, launch each service once: the second no
  longer types the command into a pane that has not started it yet, which left services at `unknown` and failed `--wait`.
  An `up` that waits for another says so, counts the wait against `--timeout` and stops on Ctrl-C.
- The `init` and `guide/walkthrough` topics of `winter workspace context` tell you to run the commands as printed, instead
  of by the absolute path of a built binary.

### Installing

See [Installation](https://github.com/c5xlabs/winter-workspace#-installation).

The first release: see its [commit history](https://github.com/c5xlabs/winter-workspace/commits/b6aecdbb63dc1e00b73c29555ba0c28fd8d08fc6).
