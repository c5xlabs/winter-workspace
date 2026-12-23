---
kind: fixed
---

With tmux, two `service up` of one scope at once, or one right after the other, launch each service once: the second no
longer types the command into a pane that has not started it yet, which left services at `unknown` and failed `--wait`.
An `up` that waits for another says so, counts the wait against `--timeout` and stops on Ctrl-C.
