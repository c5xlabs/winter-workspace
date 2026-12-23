---
kind: fixed
---

`winter workspace env create` refuses a name that matches an existing environment when case is ignored, such as `Beta`
beside `beta`, and names the existing one. The docker provider refuses every action for an environment whose name has
uppercase letters, so `env destroy` and `service` commands of such an environment no longer stop or report the
containers of its lowercase twin.
