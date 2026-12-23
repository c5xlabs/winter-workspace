---
kind: changed
breaking: true
---

`service up --wait` now fails, naming each service that is not running, when a service died right after its launch, with
or without a health check; a tmux service with an empty `cmd` and a process-compose process that ended with exit code 0
still pass. With tmux, a repeated `service up` launches the services that are stopped instead of only saying that the
session is already running, and plain `service up` says that it launched services, not that it started them. A tmux
service still running its launch prelude, such as its env file, reads `unknown` until it reaches its `cmd`, and the
process-compose daemon stays up after its last process ends, until `service down`.

## Upgrade

Breaking: `winter workspace service up --wait` now requires each selected service to be running, apart from a tmux
service with an empty `cmd` and a process-compose process that ended with exit code 0: give a service that is expected
to stop one of those forms, or leave it out of the waited patterns. The first `service up` of an environment after the
upgrade restarts its running process-compose services, and the shared ones, because each one loads its variables through
the version that started it.
