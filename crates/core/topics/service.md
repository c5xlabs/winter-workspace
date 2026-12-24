---
id: service
title: Service commands
---

The `service` commands act on the services of a workspace, through the service providers its configuration activates. A
provider is active when `.winter/config/service-<backend>/config.toml` exists and this version has that provider built
in.

- Read `%program% context service/status` to report the state of the services.
- Read `%program% context service/up` to start services.
- Read `%program% context service/down` to stop services.
- Read `%program% context service/restart` to restart services.
- Read `%program% context service/logs` to print or follow the logs of services.

## Supported systems

Services run through the `tmux` provider are supported on Linux and on macOS 15 or newer. Services run through the
`process-compose` provider are supported on Linux only for now, so do not choose it for a workspace that is used on
macOS.

- `tmux` on any other system: `service down` and `service restart` exit 1 and stop nothing, and a `service up` that has
  to retry a start fails. On macOS the same happens when the system's process interfaces are missing or answer in a
  form Workspace does not expect; the doctor's `process inspection` check says which.
- `process-compose` on any system but Linux: Workspace does not recover from a crashed daemon. When the daemon leaves
  its socket behind, `service up` and `service down` exit 1 until you stop its processes and remove the socket file by
  hand. When the socket is gone too, neither looks for processes the daemon left running.
- Where a stop fails, `env destroy` warns and still destroys the environment, so those services can keep running.

The `docker` provider has no such known limit. A macOS CI job tests how the `tmux` provider stops processes, against
a real tmux server. No other automated test or release check starts or stops a service on macOS, with any provider.
