---
kind: fixed
---

`winter workspace setup` now clones a standalone whose path lies below `.winter/ext/`, and `winter workspace repo add
--standalone --path` refuses a reserved location, anywhere in `projects/` or `.winter` outside `.winter/ext/`, before
it writes the configuration.
