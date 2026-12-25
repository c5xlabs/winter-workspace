---
id: context
title: The context command
---

`%program% context` prints the root of this version's guidance, and `%program% context <TOPIC>` prints one
topic. `%program% context topics` lists the guides with their titles. The `topics` index does not list itself.
A TOPIC is an id matched exactly, as in
`env/index`; an unknown id exits 1 and prints nothing on stdout. A close match appears as a suggestion on stderr.
The command reads no workspace and no file, so it runs the same in any directory.

Commands in the guidance, help, and messages name the program as it was invoked: the launcher sets
`WINTER_INVOKED_AS`, as in `winter workspace`, and without it they name the `winter-workspace` executable. Only that
text follows the name: what a command passes through, such as exported values, diffs, and a child's output, is
written as it is.

With `--json` the topic is one document: its id, title, text, and the ids it references in order.
For `topics`, the text now contains the same plain rows as the terminal listing, without the former Markdown
bullets or a row for the index itself.

Other documents cite a topic as `winter:/workspace/<id>`; the `workspace` segment names this product and is never part
of the id, so read it with `%program% context <id>`.
