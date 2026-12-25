---
id: context
title: The context command
---

`%program% context` prints the root of this version's guidance, and `%program% context <TOPIC>` prints one
topic. `%program% context topics` lists the guides with their titles. The plain listing omits `topics`.
A TOPIC is an id matched exactly, as in
`env/index`; an unknown id exits 1 and prints nothing on stdout. A close match appears as a suggestion on stderr.
The command reads no workspace and no file, so it runs the same in any directory.

For command-name suggestions, put `help` first, as in `%program% help provision clean`.
Use `%program% context variables` for the variables guide.
The launcher form `winter help workspace <COMMAND>` forwards `<COMMAND> --help` instead. A runnable parent can
interpret a misspelled child as an operand and show the parent's help.

Commands in the guidance, help, and messages name the program as it was invoked: the launcher sets
`WINTER_INVOKED_AS`, as in `winter workspace`, and without it they name the `winter-workspace` executable. Only that
text follows the name: what a command passes through, such as exported values, diffs, and a child's output, is
written as it is.

With `--json` the topic is one document: its id, title, text, and the ids it references in order.
For `topics`, `text` is a Markdown list of all guides, including the index itself. `next` lists the other guide ids
in the same order.

Other documents cite a topic as `winter:/workspace/<id>`; the `workspace` segment names this product and is never part
of the id, so read it with `%program% context <id>`.
