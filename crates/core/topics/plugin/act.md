---
id: plugin/act
title: Run a plugin's action from the command line
---

`%program% plugin act <plugin>/<action> <subject>` runs one action of an enabled plugin for one subject, as the
dashboard runs it when its key is pressed. Plugins are resolved and trusted as for the `plugin observe` command; an
ungranted, invalid, or duplicate plugin is refused with the inventory's reason and nothing runs. The subject is named as
there, and one outside the action's scopes is refused, naming them.

The selection is captured from disk as the dashboard captures it, and the request is the dashboard's
request for that selection, as `%program% context dashboard` describes under The request. For an action with `requires`, its
observation is run first for the same subject, and the `target` it returns is added to the request; without a target,
the action does not run and the outcome says why. An action whose `requires` the dashboard would leave unbound is
refused. Just before the launch, the plugin directory and the selection are checked again.

A `background` action's program gets the request on stdin with the dashboard's deadline and bounds. A `terminal`
action is handed the terminal, with the request on descriptor 3 and no deadline. The outcome prints as the dashboard's
notice does: `<title> succeeded`, `<title> failed: <reason>`, or `<title> was cancelled before it ended`.

Options:

- `--request-only` prints the request and runs nothing, not even a required observation; stderr notes that a run adds
  the observation's `target`.
- `--show-target` prints the target's value; otherwise only whether one was returned is shown, and in the observer's
  `reply` each item's `target` reads `true`; an observer reply that is not one `{"items": [...]}` object is null.
  The action program's own `reply` is always raw.
- `--json` prints one document with `action`, `subject`, `mode`, `observation` (the observer's batch, or null),
  `target`, `request` (without its target), `sent`, the raw `reply` of a background program, `outcome`, `reason`,
  and `summary`.

The command exits 0 when the action succeeded, 130 when an interrupt sent to the command stopped it, and 1 otherwise. An
interrupt sent to the command alone stops the program, whatever its mode. Ctrl-C at the terminal during a `terminal`
action reaches the program instead, as in the dashboard, and the command reports how the program ended.
