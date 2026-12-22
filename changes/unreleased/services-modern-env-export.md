---
kind: fixed
---

`winter workspace service up` now starts process-compose and tmux services in a workspace that has not enabled the
legacy CLI. Each service loads its scope's variables through `env export <scope> --resolve` of the Workspace binary that
started it, instead of the legacy `winter env`, and the tmux doctor check probes that same binary.
