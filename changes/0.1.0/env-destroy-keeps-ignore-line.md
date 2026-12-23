---
kind: fixed
---

`winter workspace env destroy` keeps the workspace exclude block of an environment directory it keeps, so the files left
in it stay out of `git status`. Run the command again once they are deleted to remove the directory and the block.
