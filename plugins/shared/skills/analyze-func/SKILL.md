---
name: analyze-func
description: Explain one function, propose a name, and recover argument and structure types. Use for a specific address or symbol.
---
Analyze this function: $ARGUMENTS

1. Decompile only this function. Read the disassembly only where the pseudocode looks wrong.
2. Check callers and direct callees by name before opening any of them.
3. State what it does in two or three sentences, then give a proposed name, prototype and structure fields.
4. Mark each claim as observed (with an address) or inferred.
5. Apply renames or types only after the user agrees.
