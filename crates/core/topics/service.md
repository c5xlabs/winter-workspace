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
