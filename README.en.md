# alsoRE

[Türkçe](README.md) · [Website](https://papiniz.github.io/alsoRE/) · [Download](https://github.com/papiniz/alsoRE/releases/latest/download/alsoRE-Setup.exe)

![App store](docs/img/store.png)

Reverse engineering without the chores: install tools and their plugins, triage a file, watch it run in Windows
Sandbox when you need to, and connect your coding agents and local models to the same setup. Interface in Turkish,
English, German and Russian.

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
| `crates/events/` | The log format the monitor and the app share |
| `crates/compact-mcp/` | The gateway, and `ctl` commands used by the IDE panel |
| `catalog/` | Applications, tool plugins, kits, MCP servers and the skill index |
| `plugins/shared/` | Our skill and slash command sources (`pnpm plugins` builds standalone packages) |
| `extensions/vscode/` | VSIX side panel for Antigravity IDE and VS Code |

## Watched runs in Windows Sandbox

"Analyze in Sandbox" copies the file and the monitor into a fresh sandbox and builds a report while it runs:
processes and command lines, PowerShell scripts, files and dropped copies (`dropped.zip`, password `infected`),
registry writes and autostart changes, connections, and what was sent to the network. It needs the Windows
Sandbox feature.

- The monitor uses Event Tracing for Windows and the Windows connection audit. It installs no driver of its own.
- With the fake internet the sandbox has no network card. A loopback adapter answers DNS, HTTP and HTTPS inside it.
- With the real internet the sample can reach other computers from your address, and HTTPS is not decrypted.
- Hiding the virtual machine changes registry names, computer name, MAC address and user files. The processor,
  WMI hardware data and the `WDAGUtilityAccount` user name still give it away.
- The sample runs with the same rights as the monitor and can tamper with it, so an empty report proves nothing.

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
