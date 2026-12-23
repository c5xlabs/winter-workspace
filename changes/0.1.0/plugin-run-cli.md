---
kind: added
---

`winter workspace plugin observe` runs a dashboard plugin's observation from the command line for one or more subjects,
and `winter workspace plugin act` runs an action for one, exactly as the dashboard would. A subject is `workspace`, an
environment, `<env>/<repo>` or a standalone repository. `--request-only` prints the request without running the plugin.
