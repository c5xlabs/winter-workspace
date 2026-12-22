---
id: inspect/plugins
title: List the dashboard's plugin declarations
---

`%program% inspect plugins` lists every `winter-plugin.toml` the dashboard would find at launch, for the current
workspace and home, resolved exactly as the dashboard resolves them. It reads files only: no plugin program runs, and
no command is ever printed.

The text starts with what reading the grant file found. Each declaration then has a headline `<id> [<source>] <label>`,
where the source is `personal`, `workspace`, or `extension <name>`, and the label is one of the inventory labels of
`%program% context dashboard`: `enabled`, `not granted`, `invalid`, `duplicate`, or `not adopted`. `Path` is the plugin
directory as found, `Links` the directory a link leads to, `Why` the reason for any label other than `enabled`, and
`Also` each other claimant of a duplicate id. An enabled declaration lists each `Action` with its key, scopes, mode, and
`requires`, and each observation with its scopes. A `Legacy` part lists each older `plugin.py` and each `plugin.`
keybinding that names no enabled action.

`--json` prints one document with `grants` (`status`: `absent`, `read` with `records`, or `malformed` with `reason`),
`plugins`, and `legacy`. Each plugin has `source`, `extension`, `id`, `directory`, `resolved`, `label`, `reason` (null
when enabled), `others`, `actions` (`id`, `title`, `key`, `scopes`, `mode`, `requires`), and `observations` (`id`,
`scopes`). A legacy entry has `kind` (`file` or `binding`), `label`, and `reason`, with `path` and
`beside_declaration` for a file, or `id` and `key` for a binding.

A configuration that does not load prints its error and exits 1.
