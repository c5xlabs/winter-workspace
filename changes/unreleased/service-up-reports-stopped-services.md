---
kind: changed
breaking: true
---

`service up --wait` now fails, naming each service that is not running, when a service died right after its launch,
with or without a health check; a tmux service with an empty `cmd` and a process-compose process that ended with exit
code 0 still pass. With tmux, a repeated `service up` launches the services that are stopped instead of only saying
that the session is already running, and plain `service up` says that it launched services, not that it started them.

## Upgrade

`--wait` now requires each selected service to be running, apart from a tmux service with an empty `cmd` and a
process-compose process that ended with exit code 0: give a service that is expected to stop one of those forms, or
leave it out of the waited patterns. The first `service up` after the upgrade restarts the process-compose services.
