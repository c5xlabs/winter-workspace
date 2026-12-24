---
kind: fixed
---

With tmux, `winter workspace service down` of a scope ends a `service up` of that scope that is waiting for a
`depends_on` service to become ready: that `up` launches nothing more, says the scope was stopped while it waited, and
exits 1. The next `service up` of the scope no longer waits for it and starts at once.
