---
name: unpack-check
description: Judge whether a file is packed, protected or obfuscated, with evidence. Use before deeper static analysis.
---
Check for packing or obfuscation: $ARGUMENTS

Gather section names, sizes, permissions and entropy, import table size, entry point location, overlay and known packer signatures (Detect It Easy if available).
State a verdict with confidence, the evidence for it and against it, and how to obtain an analysable image.
If dynamic unpacking is needed, say so and remind the user to use an isolated VM. Do not run the file yourself.
