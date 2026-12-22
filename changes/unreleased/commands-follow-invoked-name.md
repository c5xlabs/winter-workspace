---
kind: fixed
---

Help, `context` guidance, error remedies and `doctor` results name commands as the program was invoked, such as
`winter workspace env create <env>` under the launcher, which sets `WINTER_INVOKED_AS`; without it they name
`winter-workspace`. The safety block that `init` and `setup` write into `AGENTS.md` always says `winter workspace`, and
`setup` refreshes a block that said `winter-workspace`.
