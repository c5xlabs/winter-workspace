# Changelog

See the [Workspace installation instructions](README.md#-installation).

## 0.1.1

### Added

- `winter workspace` suggests close matches for mistyped commands, options, values and guides and includes more examples
  and a `context variables` guide. Use `--yes` on `env clean`, `env destroy`, `prune`, `reset` and `provision clean` to
  skip confirmation without overriding safety checks. `context topics` prints plain rows without the index itself.
- In the dashboard, `yy` copies the path of what is under the cursor, `yb` its branch, `yc` its latest commit id, `ye` the
  environment's name, `yr` the repository's web address, `yu` a service's local address, and `yl` the visible log lines.
  Copying works with the desktop's clipboard, in tmux, and over SSH in a terminal that accepts it. `[keybindings]` can
  rebind each.
- In the dashboard, `gg` and `G` go to the first and last row of the list or text that has the focus. `[keybindings]` can
  rebind them.
- In the dashboard, `?` lists every key that works on the current screen, with those of your plugins.
- In the dashboard, `[c` and `]c` go to the previous and next repository with changes, and `[f` and `]f` to the previous
  and next failed service. `gs` opens the services of the environment under the cursor, and `ge` returns from a service to
  its environment. `[keybindings]` can rebind each, and a plugin action's key takes precedence over them.
- On the Services page of the dashboard, `U` starts every service of the selected service's environment.
- On the Services page of the dashboard, `X` stops every service of the selected service's environment, once you confirm
  it with `y`.
- On macOS 15 or newer, `service down`, `service restart`, and the startup retry of `service up` now stop tmux services as
  on Linux. Each process is signalled by the pid version read while walking down from its pane, so a reused pid is never
  reached. `uptime` health probes and the doctor's `process inspection` check work there too.

### Changed

- The bottom row of the dashboard names a few main keys of each screen and stays the same while you type a longer key. The
  other keys, those of plugins included, are in the list that `?` opens.
- `winter workspace --help` lists `help` and `context` under `Help:` and leaves out the tracing and log-level variables,
  which `context tracing` and `context logging` cover. `-V` prints the version beside `--version`. Every command's help
  puts its description before `Usage:`, lists and describes each argument and option, groups the options that choose where
  it acts under `Target options:`, ends with a pointer to the `context` guide that covers it, and fits 100 columns. `help
  <topic>` for a guide names the `context` command that prints it.

### Installing

See [Installation](https://github.com/c5xlabs/winter-workspace#-installation).

<details><summary>Commits</summary>

<!-- dprint-ignore -->
- `docs: distinguish manual and automatic Mac checks at branch selection` (666cd5d6)
- `ci: check topic branches through PRs and reserve Macs for releases and manual runs` (fd16a949)
- `docs(release): publish the documentation with each release` (b02205d8)
- `docs(readme): link the documentation at winter.c5xlabs.com` (ea6cde08)
- `docs(cli): document dashboard clipboard environment variables` (53c76b59)
- `fix(cli): preserve repository selectors in environment typo corrections` (a5c0007d)
- `fix(cli): suggest eligible reset directories and pin stricter usage checks` (7ffa4a00)
- `fix(setup): preserve released safety block bytes and clarify the index in root help` (bd73f8ad)
- `fix(cli): suggest eligible lookup values and preserve typed example failures` (67b8911f)
- `fix(cli): suggest registered scopes and removable repository targets` (fbb008b1)
- `fix(cli): preserve Markdown topic payloads and pin strict compatibility checks` (69026e8e)
- `fix(cli): suggest complete repository targets and refs for mistyped components` (d76cdee1)
- `fix(cli): suggest complete provisioning selectors for mistyped scopes` (ff6a2338)
- `fix(cli): pin safe typo probes and document managed scope inputs` (2dd8d8c7)
- `fix(cli): validate restack chains and report confirmation retries as tips` (04f7d1e0)
- `fix(cli): share literal target validation and exercise the pinned gate path` (f7120dd7)
- `fix(cli): restrict help corrections to isolated flags and expose repo exclude patterns` (159f3cdb)
- `fix(cli): pin history-safe examples and suppress unrelated short option tips` (22530650)
- `fix(cli): give usable named-help advice and pin expansion-safe example checks` (f63201fc)
- `fix(cli): validate named help targets before interpreting help flags` (0e88dcaf)
- `test(cli): pin comment-aware checker and verify the following example reaches checkout validation` (a1579498)
- `fix(cli): verify bare groups and operand grammar and restore named help errors` (be91b4fc)
- `fix(cli): validate repository examples against catalog rules before dispatch` (32746d7f)
- `fix(cli): validate selector, reference and name grammar before accepting examples` (40a21691)
- `fix(cli): report the selected command path to the pinned example checker` (1e47db06)
- `fix(cli): validate operand shapes and named help without dispatch` (a0c00d9b)
- `fix(cli): share prune and lint request validation with the example checker` (3315e4c4)
- `fix(cli): validate complete examples without dispatch and clarify confirmation and help errors` (93f78973)
- `test(cli): check merge examples against scope rules and pin selector validation` (9054629c)
- `test(cli): enforce active dry runs and pin whole-line example checks` (03fd8da1)
- `docs(cli): cover tls trust and terminal settings and pin stricter example checks` (91c1a6b0)
- `feat(cli): suggest close names and separate confirmation from safety overrides` (d937a81f)
- `feat(dashboard): list the keys of the current screen` (5aa27589)
- `feat(dashboard): stop every service of an environment` (6740bc19)
- `feat(dashboard): go to the ends of a list with gg and G` (f1ff9b98)
- `feat(dashboard): start every service of an environment` (b62bd2a7)
- `feat(dashboard): copy what is under the cursor` (3441f4a2)
- `feat(dashboard): jump between changes, failures, and services` (ae885f40)
- `fix(tmux): prove another user's process with two identifier reads, and probe the versioned signal` (7194c008)
- `fix(tmux): read another user's process by version on macOS, and restart running services in the real test` (08e1fc08)
- `test(tmux): lay out the second pane and record each service's own pid` (cb304c6d)
- `test(tmux): service down, restart, and whole down against a real tmux on macOS` (a03fd17e)
- `ci(macos): run only the macOS tests on the Mac` (e37767cb)
- `fix(tmux): warn for another user's process and refuse a failed listing on macOS` (2126e578)
- `docs(tmux): tmux services stop on macOS 15 or newer` (f5dba12c)
- `docs(tmux): tmux services stop on macOS 15 or newer` (bbc0550e)
- `fix(ci): quote-free test filters in the macos job` (e0b464ad)
- `feat(tmux): stop and restart tmux services on macOS by pid version` (6743ce28)
- `test(tmux): probe the versioned macOS signal on macos-15` (3b33e6ba)
- `docs(release): allow a rerun of the release page job` (21ae6800)
- `chore(release): bring back 0.1.0` (777f479d)
- `docs(release): allow a rerun of jobs that never started before publication` (ddea7466)
- `docs(release): rerun the job from the run's page` (99510d97)
- `docs(release): allow a rerun of an install job that never started` (d4bde4ad)
- `style(changes): wrap the help layout note as dprint formats it` (0809970c)
- `fix(help): list every argument, add guide pointers and target options` (b6485723)
- `feat(help): bring the workspace help to the shared layout` (affcd34f)
- `fix(tmux): end a slow dependency status read when service down stops the scope` (f519e1fa)
- `fix(tmux): end a waiting service up when service down stops its scope` (4678e6d1)
- `docs(testing): wrap the real-tmux exception as dprint does` (6db84a9d)
- `test(tmux): kill the real tmux server the test starts` (308b3c13)
- `fix(tmux): start a service whatever the length of its command` (790c29f3)
- `fix(tmux): end the walk of a process tree that holds a cycle` (375dcf13)
- `fix(tmux): launch a service once when service up is repeated` (5053d187)

</details>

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
