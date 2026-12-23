---
id: setup
title: Reconcile the workspace and optionally all feature environments
---

Run `%program% setup` from an existing workspace to reconcile its declared source checkouts and standalone
repositories. `%program% setup --all` reconciles the workspace and then every environment it finds, as
[Every environment](#every-environment) describes. `--json` prints one event per line as it happens, rather than human rows.
To create or reconcile a single feature environment, read `%program% context env/create`.

## One run at a time

Once the configuration loads, both forms create `.winter/setup.lock` under the workspace root if it is missing and hold
an exclusive lock on it for the rest of the run; that file is the one thing written before the steps below. A second
`setup` of the same workspace says once on stderr that it is waiting, then waits for the first to end and does its own
work; Ctrl-C ends the wait. The lock goes with the process, however it ends, so a killed run leaves no wait behind. A
nested workspace has a lock of its own, so its `setup` never waits on its parent. The dashboard's setup and setup-all
actions take the same lock without this notice; `%program% context dashboard` says what they show. Other commands take
no lock. A configured `cmd` or hook that runs `setup` of its own workspace waits on the run that started it until that
run is ended, with Ctrl-C for a command.

## Order and effects

The command loads the workspace configuration before changing anything, then runs:

1. **Projects:** create `projects/`, maintain workspace exclude blocks, as [Workspace excludes](#workspace-excludes)
   describes, and reconcile each declared project there.
   After project reconciliation, project workspace-authored skills from the configured skills directory into
   `.claude/skills`, `.codex/skills`, and `.opencode/skill`, using the workspace prefix (`ws` by default). Claude and
   Codex receive relative links; OpenCode receives copies with installed frontmatter names. This runs under every
   extension-adoption mode, including disabled adoption. Then maintain the workspace skill exclude block.
2. **Standalones:** reconcile declared standalones at their configured locations, project each adopted extension's
   skills and agents, withdraw each opted-out repository's, then finalize workspace exclude ownership and `AGENTS.winter.md`, as
   [Extensions](#extensions) describes. This target is skipped when there are no standalones or qualifying projects;
   finalization still runs. When the target runs, after finalization, the entries
   of `[agent_model_overrides]` naming no installed agent are warned of on stdout; the warning does not change the
   target's success.
3. **Workspace hooks:** run each adopted extension's `on_workspace_reconcile` once, in extension order, with the
   workspace root as working directory, as [Workspace hooks](#workspace-hooks) describes.
4. **Safety rules:** refresh an existing managed safety block in `AGENTS.md`, as [Safety block](#safety-block)
   describes. An unowned file is not adopted or replaced; a conflicting block is reported without replacement.

For each repository, in order:

1. Clone a missing checkout from its declared URL, or verify that an existing location is a Git worktree root with the
   declared origin URL. A missing standalone is refused if its destination escapes the workspace, occupies a reserved
   location, or overlaps another declared repository. With symbolic links followed, `projects/` and `.winter` are
   reserved, except below `.winter/ext/`: a standalone may be cloned to `.winter/ext/<name>`, never to `.winter`
   itself, `.winter/ext`, `.winter/config/<name>`, or anywhere else under `.winter`.
2. Apply the configured Git identity.
3. Append configured Git excludes that are not already present.
4. Run each configured `cmd` through `/bin/sh` in declaration order, from the checkout, streaming its output.
5. For a standalone, materialize its configured pin.

At most four repositories run at once. Events from different repositories may interleave; each repository's steps stay
ordered. A failed step prevents that repository's later steps, not other repositories, finalization, or safety refresh.

## Workspace excludes

The workspace exclude file is `info/exclude` under the git directory of the workspace root; a root that is not a git
repository gets none. Setup keeps these blocks in it whatever `adopt_extensions` says, creating a missing one and
leaving an unchanged file unchanged:

- `winter-dir/projects`: `/projects/`.
- `winter-workspace/artifacts`: the machine-local files winter writes at the root, `/.winter/logs/`,
  `/.winter/setup.lock`, `/.winter/state.toml`, `/.winter/process-compose/`, and `/AGENTS.winter.md`.
- `winter-config`: `.winter/config/**/*.local.*` and `/.winter/config.local.toml`.
- `winter-workspace/workspace-skills`: the workspace skill projections of the prefix.

`AGENTS.winter.md` is excluded because setup regenerates it; the committed `AGENTS.md` imports it.
`.winter/config.lock` is deliberately not excluded: it records the pins every clone of the workspace shares, so it is
committed. Each extension's
block is described under [Extensions](#extensions). Lines outside the blocks, and blocks winter does not own, are left
as they are.

## Extensions

Legacy service entrypoints declared through `orchestrate_services`, `[provides]`, or `[implements]` are not run.
Legacy service registration suppresses all lifecycle hooks, including `on_workspace_reconcile` and `on_env_init`.
For the exact predicate and unaffected contributions, see `%program% context env/destroy`.

Each standalone adopted as an extension has its skills and then its agents projected once its checkout succeeds, and
each project adopted as an extension once every standalone has finished:

- Each skill directory of the extension is linked under `.claude/skills` and `.codex/skills`, and copied under
  `.opencode/skill`, named `<prefix>-<skill>`. An entry the prefix owns that no skill names any more is removed. A
  standalone whose checkout failed is not projected.
- Each agent of the extension, a `.md` file of its agents directory, is installed as `<prefix>-<name>` into
  `.claude/agents`, `.codex/agents` (as `.toml`), and `.opencode/agent`, a file rendered for that harness from its
  model tier. A link at a copy's path is replaced by the file, as an update. A copy the prefix owns that no agent
  names any more is removed. An agent that fails to parse or render is skipped with a warning, and its earlier copies
  are removed. A `tools` restriction a harness cannot express without its own `sandbox_mode` or `permission` is
  warned of, and the agent is installed.
- The agents of an extension fail its projection and the target, and remove no copy, when its `agents_dir` is no
  string, or an agent file cannot be read, is not UTF-8, or holds a value that cannot be built, or a copy cannot be
  written. A copy that cannot be removed, or an agent directory that cannot be read, also fails them; the agent
  directories of the later harnesses are then left as they are.
- The agents are not projected when the skills were refused outright, because the manifest's `skills_dir` is no
  string or a `SKILL.md` is not UTF-8; any other failure of the skills still projects the agents.
- Each repository opted out with `extension = false` then has every skill and agent copy its prefix owns removed from
  the three harnesses, unless that prefix equals, or extends after a hyphen, the prefix of an extension still adopted.
  A skill that cannot be removed, or a harness directory that cannot be read, fails the target without a message; an
  agent copy that cannot be removed stops the removal of agent copies and leaves the target's success as it was.
- Removing an extension's entry, or changing its prefix, withdraws nothing: the old artifacts stay until removed by
  hand.
- A manifest that does not load fails its extension's projection and the target, once for its skills and
  once for its agents; the skills and agent copies already projected stay.
  The manifest of an opted-out repository, or of an adopted one consulted for its prefix, whose `hooks` is no table is
  warned of on stderr, and that repository's prefix withdraws or shields nothing.
- The run reports each skill it creates, updates, or removes (`skill_created`, `skill_updated`, `skill_removed`) and
  each agent copy it creates, updates, or removes (`agent_created`, `agent_updated`, `agent_removed`). An artifact
  left as it is has no event. A skipped agent is reported as `agent_parse_warning` or `agent_render_warning` naming
  its file, a dropped `tools` restriction as `agent_render_warning` naming the agent and the harness; each warning is
  also one warning-level log record on stderr, written just before its event, and changes no success.
- With `adopt_extensions = "none"`, nothing is projected or withdrawn: every projected skill and agent copy stays as it
  is.

Finalization gives each declared standalone whose checkout exists, and each project adopted as an extension, a block of
its own in the workspace exclude file, named for the repository, and writes `AGENTS.winter.md` at the workspace root:

- A block holds the line of the repository's path, then, for an adopted extension, the skill and agent globs of its
  prefix under `.claude`, `.codex`, and `.opencode`, then the lines its `winter-ext.toml` declares under `[excludes]`:
  each path, and a rule for each space kind whose directory lies inside the workspace. A repository opted out with
  `extension = false` keeps its path line alone.
- A malformed `[excludes]` table, or a space kind whose directory is the workspace root, fails the run. Any other
  manifest failure is reported here without failing finalization, though the projection of an extension adopted for
  skills has already failed the run: the block keeps its path line alone, and `AGENTS.winter.md` keeps the repository's
  row at the defaults of its kind. The workspace hook step then reports the manifest again for an adopted extension,
  and that report fails the run.
- `AGENTS.winter.md` holds one row per repository that delivers context: an `@` import for an eager standalone, a link
  for a lazy one, and a `<env>/<name>/` path for a project. A harness reads it only where `AGENTS.md` imports it, as
  `@AGENTS.winter.md`; the safety refresh places that import, as [Safety block](#safety-block) describes.
- The run reports each exclude block it creates, updates, or removes (`exclude_block_created`, `exclude_block_updated`,
  `exclude_block_removed`) and the context file when it writes it (`agents_winter_updated`). A block or file left as it
  is has no event.
- With `adopt_extensions = "none"`, every extension's block and `AGENTS.winter.md` stay as they are.
- Withdrawing the last row leaves `AGENTS.winter.md` in place with its last rows, and `CLAUDE.winter.md` is never read,
  written, or removed: delete either by hand once it is no longer wanted.

## Safety block

The managed block `winter-workspace/safety` of `AGENTS.md` holds the safety rules and, while `AGENTS.winter.md` exists,
ends with the line `@AGENTS.winter.md`. Setup refreshes the block only where `AGENTS.md` already holds it; `init`
places it. Every line outside the markers stays byte for byte, and a repeat leaves an unchanged file unchanged. The file
is committed, so the block names commands as `winter workspace …`, however the program was invoked; a block that named
them otherwise is refreshed to it.

- An `@AGENTS.winter.md` or `@./AGENTS.winter.md` token anywhere in a line outside the markers already imports the
  file, as in `- IMPORTANT: @AGENTS.winter.md — generated`, so the block holds no second import. The token starts the
  line or follows whitespace, and ends the line or meets whitespace or punctuation, so `@AGENTS.winter.md.bak` is not
  one. A token inside a fenced code block or an inline code span is an example, not an import; a fence closes only
  on a run of its own character at least as long as the one that opened it.
- `import_agents_winter = false` in the configuration keeps the import out of the block and removes one placed
  earlier. The key is a boolean and defaults to `true`.
- With no `AGENTS.winter.md`, the block holds no import.

`%program% doctor` warns when `AGENTS.winter.md` exists and `AGENTS.md` does not import it. With
`import_agents_winter = false` its remedy names only the line to add by hand.

## Workspace hooks

After the standalone repositories and finalization, each eligible adopted extension that declares `on_workspace_reconcile` in
its `winter-ext.toml` runs that script once, from the workspace root, with stdin and the process group of the command.
The script gets `WINTER_WORKSPACE_DIR`, `WINTER_WORKSPACE_PORT_BASE`, `WINTER_EXT_DIR`, `WINTER_EXT_PREFIX`,
`WINTER_EXT_CONFIG_DIR`, and `WINTER_SERVICE_PREFIX` over the command's own environment, which it otherwise sees
unchanged: an ambient `WINTER_ENV`, `WINTER_ENV_INDEX`, or `WINTER_PORT_BASE` reaches it as it is. Its output streams
under the extension's name, and a success is reported as `hook_ran`. A hook that cannot start or exits non-zero is
reported as an error of its extension and fails the run without stopping the other hooks or the safety refresh. With
`adopt_extensions = "none"`, no hook runs. Both `setup` and `setup --all` run the workspace hooks.

## Every environment

With `--all`, the command loads the configuration and reads `.winter/state.toml` before changing anything, then:

1. Reconciles the workspace, as [Order and effects](#order-and-effects) describes.
2. Warns on stderr of each fault in the environment index registry: an index out of range; a name that is no alias on
   a reserved slot, which is an alias's or the buffer slot after them; an alias off its position; an index two
   environments share. A fault changes no exit code.
3. Finds the environments from the worktrees registered in the source checkout of the first declared project, each at
   `<root>/<env>/<dir>`. Without that project or checkout it finds none, and an environment that holds no worktree of it
   is not found. A registration whose environment directory `<root>/<env>` is gone is warned about and not recreated.
   One whose name no environment can have is warned about and skipped. Where `<root>/<env>` is there and a worktree
   directory in it is gone, there is no such warning: the environment is reconciled, and git refuses to add the
   worktree again while the old registration stands.
4. Reconciles each environment found, in name order, as the environment creation topic describes,
   recording an index for one that has none and running its `on_env_init` hooks with that environment's index. A
   failing hook fails only its environment.

Every environment found is attempted, whatever failed before it. The command exits 1 when the workspace part or any
environment failed. It removes no branch, worktree, or directory of an environment.

## Repeat and recover

A repeat verifies existing checkouts instead of cloning them again, keeps unchanged managed exclude files unchanged,
and uses recorded standalone pins. It reapplies Git identity and **runs every configured command again**: command
authors must make their effects repeatable. Repository excludes are append-only; removing an entry from configuration
does not remove an old appended line. Finalization can retract obsolete managed workspace blocks, but does not delete
checkouts.

Exit code 0 means reconciliation succeeded. A refused name and configuration, allocation, checkout, command, hook,
managed-content, or output failures exit 1; unsupported arguments exit 2. Human failures go to stderr. Ctrl-C exits 1
with `aborted`; after inspecting any partial checkout or command effects, rerun the same command to reconcile again.

No form creates a workspace, prunes checkouts, provisions resources, or starts services. Without `--all`, setup runs
the [workspace hooks](#workspace-hooks) and leaves feature environments and nested workspaces alone. It maintains workspace-owned skill
projections and their exclude block; removed workspace skills withdraw their owned projections.

Read `%program% context prune` to remove checkouts and links that no configuration declares any more.
