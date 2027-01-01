---
name: dotnet-re
description: Method for analysing .NET assemblies. Use when the target is managed code (C#, VB.NET, F#).
---
For .NET targets, prefer a managed decompiler (ILSpy, dnSpyEx) over native disassembly.
Check target framework, references, resources and obfuscator markers first.
Follow the entry point and public surface, then decompile types one at a time.
Look for P/Invoke declarations: native behaviour often hides there.
