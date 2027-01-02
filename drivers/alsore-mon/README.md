# alsoRE monitor driver

A small kernel driver that runs only inside Windows Sandbox while a sample is watched. It reports what the kernel itself sees, so the report still holds when a sample blinds user-mode tracing.

It reports:

- process creation and exit, with the image and command line
- threads created in another process (injection)
- kernel drivers loaded while the sample runs, and user images loaded from outside `\Windows`
- writes to autorun, service, Winlogon, policy and Defender registry keys, with the data written

It does not hook anything, patch anything or touch the sample. It registers the standard notification callbacks, queues the events, and hands them to the agent through one read-only IOCTL on `\\.\AlsoreMon` (SYSTEM and Administrators only).

## Why it has to be signed by Microsoft

Windows Sandbox has no boot configuration store, so test signing cannot be turned on inside it, and a driver without a valid signature fails to load with error 577. A driver signed through Microsoft's attestation program loads there with no settings changed. Nothing in alsoRE turns off driver signature enforcement, and none will.

## Getting it signed

1. Buy an EV code signing certificate from a CA that Microsoft accepts.
2. Register the company in the Windows Hardware Program at https://partner.microsoft.com/dashboard/hardware and add the certificate.
3. Build and sign the submission: `powershell -File package.ps1 -Thumbprint <EV certificate thumbprint>`. It needs Visual Studio 2022 with the C++ build tools and the Windows Driver Kit 10.0.26100.
4. Upload `submission\alsore_mon.cab` as an attestation signing request for Windows 10 and 11 x64.
5. Download Microsoft's result and copy `alsore_mon.sys`, `alsore_mon.inf` and `alsore_mon.cat` into the folder the app shows under "Watch from the Windows kernel too".

Once those three files are there the option switches on by itself. If a run cannot load the driver, the report says why in its notes and the rest of the run carries on without it.

## Not tested against a real load

The driver compiles clean at warning level 4 and the agent side is covered by tests that feed it recorded driver output. It has not been loaded into a running kernel, because that needs the signature above. Expect to iterate on the first real run.
