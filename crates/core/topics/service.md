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

Services run through the `tmux` and `process-compose` providers are supported on Linux only for now. Do not choose
either for a workspace that is used on macOS. On any system but Linux:

- `tmux`: `service down` and `service restart` exit 1 and stop nothing, and a `service up` that has to retry a start
  fails.
- `process-compose`: Workspace does not recover from a crashed daemon. When the daemon leaves its socket behind,
  `service up` and `service down` exit 1 until you stop its processes and remove the socket file by hand. When the
  socket is gone too, neither looks for processes the daemon left running.
- `env destroy` warns when stopping an environment's own services fails and still destroys the environment, so those
  services can keep running.

The `docker` provider has no such known limit. The automated tests of Workspace run on Linux only, and no release check
starts or stops a service on macOS, with any provider.
