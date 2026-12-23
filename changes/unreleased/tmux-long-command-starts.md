---
kind: fixed
---

With tmux, `winter workspace service up`, `service restart` and a startup retry start a service whatever the length of
its `cmd`, also in a workspace of a long path: the command is no longer cut off and left unrun in its pane. A line that
a pane still cannot take, longer than 4000 bytes, is refused before anything is sent, naming the service.
