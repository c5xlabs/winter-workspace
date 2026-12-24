---
kind: fixed
---

`winter workspace env create` refuses a name that matches an existing environment when case is ignored, such as `Beta`
beside `beta`, and names the existing one; the exact name of an existing environment still reconciles it. The docker
provider runs no docker command for a compose project name, the prefix and the environment, with uppercase letters:
`service status` lists such an environment's docker services as stopped and its other `service` commands and `env
destroy` refuse them, so none of them stops or reports another project's containers.
