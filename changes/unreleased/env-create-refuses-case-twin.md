---
kind: fixed
---

`winter workspace env create` refuses a name that matches an existing environment when case is ignored, such as `Beta`
beside `beta`, and names the existing one; the exact name of an existing environment still reconciles it. The docker
provider refuses every action whose compose project name, the prefix and the environment, has uppercase letters, so
such an environment's `env destroy` and `service` commands no longer stop or report another project's containers.
