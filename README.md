# alsoRE

**Reverse engineering, all on one bench.** Install your tools and their plugins, look into a file, run it in Windows
Sandbox when you need to, and connect your coding agents and local models to the same setup.

[Download for Windows](https://github.com/papiniz/alsoRE/releases/latest/download/alsoRE-Setup.exe) ·
[Portable zip](https://github.com/papiniz/alsoRE/releases/latest/download/alsoRE-Portable.zip) ·
[Website](https://papiniz.github.io/alsoRE/)

![App store](docs/img/store.png)

## What's inside

- **Store:** more than 1,400 tools, languages and compilers installed with winget, more than 1,300 plugins for tools
  such as x64dbg, IDA and Ghidra, and starter kits.
- **File triage:** hashes, sections, entropy, imports, strings, packer hints and VirusTotal; one click opens the file
  in IDA, Ghidra or x64dbg.
- **Sandbox analysis:** processes, commands, file and registry changes, and what was sent to the network.
- **Agents:** MCP servers, more than 1,600 skills, slash commands, memory, quota tracking and an IDE panel for
  Claude Code, Codex, OpenCode and Antigravity.
- **Models:** GGUF models from Hugging Face and a local chat.

The interface is available in Turkish, English, German and Russian.

| File triage | MCP servers and skills |
|---|---|
| ![File triage](docs/img/triage.png) | ![MCP and skill pool](docs/img/pool.png) |
| **Local models** | **Process tree** |
| ![Models](docs/img/models.png) | ![Process tree](docs/img/processes.png) |

## Watched runs in Windows Sandbox

**Analyze in Sandbox** copies the file and a monitor into a fresh Windows Sandbox and builds a report while the file
runs. The *Important* view lists findings such as persistence, data sent, hidden commands and dropped programs, with
MITRE ATT&CK codes. The other views show processes and command lines, PowerShell scripts, file and registry changes,
connections, and what was sent to the network. Dropped files are kept in `dropped.zip` (password `infected`).

| Important findings | Network |
|---|---|
| ![Behaviour report](docs/img/report.png) | ![Network view](docs/img/network.png) |

Screenshots show the Turkish interface with sample data.

Since 1.0.1 the run also:

- fingerprints each TLS handshake (JA3 and server name) and flags clients that reject our certificate, which usually
  means certificate pinning;
- answers SMTP and FTP well enough to capture mail bodies and logins, and writes a packet capture (`capture.pcapng`);
- plants decoy secrets (browser passwords and cookies, wallets, SSH and cloud keys, a clipboard address) from a chosen
  profile, and reports which ones left the machine, in plain text or base64, or inside a zip;
- can add a kernel driver that sees new processes, remote threads, driver loads and autorun writes (see
  `drivers/alsore-mon`; it only works once Microsoft has signed it).

## IDA Pro toolkit

`plugins/ida` holds **alsoRE Toolkit**, one dockable window for IDA Pro 9 (install it from the tool plugin list, or copy
both files to the IDA plugins folder). It finds and decodes XOR-hidden text, collects links and stack strings, finds
crypto constants and key candidates and checks them by decrypting, decrypts with RC4, AES, ChaCha20 and TEA, finds VM
dispatchers, stubs and handlers, and lifts bytecode of simple stack-based VMs to pseudo-C. Everything is a heuristic
and shows its guess so you can correct it.

## Things to know

- Watched runs need Windows Pro, Enterprise or Education with the Windows Sandbox feature turned on.
- The monitor uses Event Tracing for Windows and the Windows connection audit. The kernel driver is optional and only
  loads when you have put the Microsoft-signed package in the app's drivers folder.
- By default the sandbox has no network card: a loopback adapter answers DNS, HTTP and HTTPS inside it, and nothing
  leaves.
- With the real internet the file can reach other computers from your address, and HTTPS is not decrypted.
- Hiding the virtual machine changes registry names, computer name, MAC address and user files. The processor, WMI
  hardware data and the `WDAGUtilityAccount` user name still give it away.
- The sample runs with the same rights as the monitor and can tamper with it, so an empty report proves nothing.
- The setup file is not code signed yet, so Windows SmartScreen may warn.
- Use it only on software you are allowed to analyse.

## Build

Needs Rust (MSVC), Node 24, pnpm and the WebView2 runtime.

```powershell
pnpm install
```
```powershell
pnpm tauri dev
```
```powershell
pnpm tauri build
```

The installer is written to `target/release/bundle/nsis/`.

`pnpm setup` also builds `target/release/bundle/alsoRE-Setup_<version>_x64.exe`: the setup window in
`installer/`, which carries that installer and runs it silently. Give this one to people; the updater keeps
using the plain installer.

If bundling fails with a missing NSIS stub, another `makensis` on PATH (for example MSYS2's) is being used.
Remove it from PATH for the build.

## Test

```powershell
pnpm test
```
```powershell
cargo test -p re-core -p compact-mcp -p alsore-agent -p alsore-setup
```

To try installs and rules without touching real agent configs, set `RE_HOME` and `RE_DATA_DIR` to empty folders
before starting the app.

## Layout

| Path | Contents |
|---|---|
| `src/` | Interface (React). `pnpm dev` alone shows it in a browser with sample data |
| `src-tauri/` | Desktop shell and commands |
| `crates/core/` | Agent configs, installers, memory, quota, models, store, tool plugins, triage, kits, updates |
| `crates/agent/` | The monitor that runs inside Windows Sandbox |
| `drivers/alsore-mon/` | The optional kernel driver and the steps to get it signed |
| `plugins/ida/` | The IDA Pro toolkit |
| `crates/events/` | The log format the monitor and the app share |
| `crates/compact-mcp/` | The gateway, and `ctl` commands used by the IDE panel |
| `catalog/` | Applications, tool plugins, kits, MCP servers and the skill index |
| `plugins/shared/` | Our skill and slash command sources (`pnpm plugins` builds standalone packages) |
| `extensions/vscode/` | VSIX side panel for Antigravity IDE and VS Code |

## Catalogs

The catalogs are generated; edit the script or source list, then run it.

| File | Command | Source |
|---|---|---|
| `catalog/apps.json` | `node scripts/build-apps.mjs` | `catalog/apps.src.txt` plus winget packages picked by tag |
| `catalog/mcp.json` | `node scripts/build-mcp.mjs` | List in the script, versions from npm and PyPI |
| `catalog/plugins.json` | `node scripts/build-plugins-catalog.mjs` | Hex-Rays, Binary Ninja, BApp Store, ImHex and x64dbg wiki indexes |
| `catalog/skill-index.json` | `node scripts/index-skills.mjs <checkouts>` | Public repositories, see below |

The skill index holds names and descriptions only. Files are downloaded from the pinned commit at install time.

| Repository | License |
|---|---|
| mukul975/Anthropic-Cybersecurity-Skills | Apache-2.0 |
| github/awesome-copilot | MIT |
| wshobson/agents | MIT |
| trailofbits/skills | CC-BY-SA-4.0 |
| anthropics/skills | Apache-2.0 |
| obra/superpowers | MIT |
| ljagiello/ctf-skills | MIT |
| SimoneAvogadro/android-reverse-engineering-skill | Apache-2.0 |

## Releases

Push a tag such as `v1.0.1` and GitHub Actions builds and publishes the release.

The app's self update stays off until a signing key exists. To turn it on, run
`./scripts/setup-updater.ps1 -Repo papiniz/alsoRE` and follow the two commands it prints.

## License

[PolyForm Noncommercial 1.0.0](LICENSE.md). Personal, educational and research use is free; commercial use and
selling need permission. Third-party tools, plugins and skills listed in the catalogs keep their own licenses.
