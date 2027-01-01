---
name: firmware-re
description: Extracting firmware images and finding architecture and load address. Use for raw or packed firmware.
---
Inspect entropy and known headers, extract file systems and compressed regions into a new empty folder.
Identify the CPU from vector tables, strings and instruction density; derive the load address from absolute pointers.
Record how each conclusion was reached. Never run extracted scripts or binaries on the host.
