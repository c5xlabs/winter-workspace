---
kind: added
---

On macOS 15 or newer, `service down`, `service restart`, and the startup retry of `service up` now stop tmux services
as on Linux. Each process is signalled by the pid version read while walking down from its pane, so a reused pid is
never reached. `uptime` health probes and the doctor's `process inspection` check work there too.
