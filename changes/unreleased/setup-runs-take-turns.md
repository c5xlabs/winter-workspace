---
kind: fixed
---

Two `setup` runs in one workspace no longer fail each other: the second says once on stderr that it is waiting, waits
for the first to end, then does its own work. The lock is `.winter/setup.lock`, which setup keeps out of the root's `git
status`.
