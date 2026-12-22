# Winter workspace

We are working in a multi-repository, multi-worktree development workspace: several project repositories are cloned into
it, and the **winter** framework manages its worktrees, service orchestration, and agent tooling. All feature
development happens in feature environments, each composed of per-project worktrees — never in the source checkouts — so
multiple agents can work in parallel in different feature environments without interfering with one another. The project
repositories carry no knowledge of winter; every piece of workspace configuration lives in the workspace itself.

Each of the following files declares fundamental pieces pertinent to every task and is imported eagerly:

- IMPORTANT: @context/project.md — what this workspace develops, working across its repos, and running an environment
- IMPORTANT: @AGENTS.winter.md — the winter-generated declaration of installed winter extensions
- IMPORTANT: @AGENTS.local.md — the workspace's local settings

Before any call to the Blizzard fleet, read [context/blizzard-binding.md](./context/blizzard-binding.md): it selects
this workspace's target and establishes your authority.

## Winter CLI

Run every workspace command as `winter workspace <command>`; `winter` starts the version pinned in
`.winter/config.toml`. Multi-repo operations — status, fetch, pull, connect, push, diff — go through it; single-repo
work — staging, committing, resolving conflicts, interactive rebase — uses raw git. Its built-in guidance names the
binary directly: read `winter-workspace <command>` there as `winter workspace <command>`.

<!-- dprint-ignore-start -->

<!-- >>> winter-workspace/safety (managed by winter) -->

## Workspace safety

- Bring a feature environment up in order: `winter-workspace env create <env>`, then `winter-workspace provision <env>`,
  then `winter-workspace service up <env>`. Never run or exercise an environment that has not been provisioned.
- Never run a destructive command against a live environment you do not intend to change. Commands such as `checkout`,
  `reset --hard`, `restack`, `prune`, `env reset`, `env clean`, `env destroy`, `provision clean`, and `provision --destroy`
  can discard changes, delete data, or run configured commands. Check which targets match and try a scratch environment
  first. `env destroy` can also stop services, remove service state, and tear down nested environments and services.
- `winter-workspace context` prints this Workspace version's guidance, `winter-workspace context topics` lists every
  topic, and `winter-workspace context <group>/<command>`, as in `env/create`, gives a command's details. Other documents
  cite a topic as `winter:/workspace/<topic>`.
<!-- <<< winter-workspace/safety -->

<!-- dprint-ignore-end -->
