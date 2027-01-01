---
name: apk-re
description: Method for reviewing Android packages. Use when the target is an APK or AAB.
---
Start with the manifest: permissions, exported components, deep links, debuggable and backup flags.
Then Java/Kotlin entry points, network configuration and stored secrets, then native libraries under lib/.
Decompile classes selectively. Check the signing certificate before drawing conclusions about origin.
Only test apps you own or are authorised to assess.
