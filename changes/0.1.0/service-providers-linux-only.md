---
kind: changed
---

The README and `winter workspace context service` now state that services run through tmux or process-compose are
supported on Linux only for now. On macOS, `service down` and `service restart` cannot stop tmux services, and a crashed
process-compose daemon is not recovered; the Docker provider has no such known limit.
