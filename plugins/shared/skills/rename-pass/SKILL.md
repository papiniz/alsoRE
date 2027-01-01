---
name: rename-pass
description: Rename placeholder functions and variables in bulk based on evidence. Use after the main behaviour is understood.
---
Rename placeholder symbols in: $ARGUMENTS

1. Start from functions with strong evidence: imports used, strings referenced, clear data flow.
2. Work in batches of at most 20. Show a table of address, old name, new name and reason.
3. Apply a batch only after the user approves it. Use a `maybe_` prefix for weak guesses.
4. Never overwrite a name that a person chose.
