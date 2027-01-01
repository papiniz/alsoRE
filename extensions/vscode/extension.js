const vscode = require("vscode");
const fs = require("fs");
const os = require("os");
const path = require("path");
const { execFile } = require("child_process");

const DATA = process.env.RE_DATA_DIR || path.join(process.env.APPDATA || path.join(os.homedir(), "AppData", "Roaming"), "dev.alsore.app");
const EXE = path.join(DATA, "bin", "compact-mcp.exe");
const COMMANDS = ["/triage", "/analyze-func", "/strings", "/unpack-check", "/rename-pass", "/re-report"];
const ALLOWED = new Set(["overview", "quota", "pool", "pool-install", "pool-remove", "plugin-install", "plugin-remove", "rules-preview", "rules-apply", "memory-edit"]);

function ctl(command, args) {
  return new Promise((resolve, reject) => {
    if (!fs.existsSync(EXE)) return reject(new Error("no-app"));
    const child = execFile(EXE, ["ctl", command], { maxBuffer: 32 * 1024 * 1024, windowsHide: true, timeout: 300000 }, (error, stdout) => {
      if (error) return reject(error);
      try {
        const reply = JSON.parse(stdout);
        reply.ok ? resolve(reply.data) : reject(new Error(reply.error));
      } catch (e) {
        reject(e);
      }
    });
    child.stdin.end(JSON.stringify(args || {}));
  });
}

class Panel {
  constructor(context) {
    this.context = context;
  }

  resolveWebviewView(view) {
    const media = vscode.Uri.joinPath(this.context.extensionUri, "media");
    view.webview.options = { enableScripts: true, localResourceRoots: [media] };
    const uri = (name) => view.webview.asWebviewUri(vscode.Uri.joinPath(media, name));
    const nonce = [...Array(32)].map(() => Math.floor(Math.random() * 36).toString(36)).join("");
    view.webview.html = `<!doctype html><html><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src ${view.webview.cspSource}; style-src ${view.webview.cspSource}; script-src 'nonce-${nonce}';">
<link rel="stylesheet" href="${uri("panel.css")}"></head>
<body data-lang="${vscode.env.language.slice(0, 2)}" data-logo="${uri("icon.png")}">
<div id="root"></div><script nonce="${nonce}" src="${uri("panel.js")}"></script></body></html>`;

    view.webview.onDidReceiveMessage(async ({ id, command, args }) => {
      const reply = (ok, data) => view.webview.postMessage({ id, ok, data });
      try {
        if (command === "copy") {
          await vscode.env.clipboard.writeText(String(args.text));
          return reply(true, null);
        }
        if (command === "open-file") {
          const file = await ctl("memory-path", { path: args.path });
          await vscode.window.showTextDocument(vscode.Uri.file(file));
          return reply(true, null);
        }
        if (!ALLOWED.has(command)) throw new Error("unknown command");
        reply(true, await ctl(command, args));
      } catch (e) {
        reply(false, e.message);
      }
    });
  }
}

function activate(context) {
  context.subscriptions.push(
    vscode.window.registerWebviewViewProvider("alsore.panel", new Panel(context), { webviewOptions: { retainContextWhenHidden: true } }),
    vscode.commands.registerCommand("alsore.open", () => vscode.commands.executeCommand("workbench.view.extension.alsore")),
    vscode.commands.registerCommand("alsore.copyCommand", async () => {
      const pick = await vscode.window.showQuickPick(COMMANDS);
      if (pick) await vscode.env.clipboard.writeText(`${pick} `);
    }),
  );

  const bar = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Right, 50);
  bar.command = "alsore.open";
  bar.text = "$(pulse) alsoRE";
  bar.show();
  context.subscriptions.push(bar);

  if (vscode.lm?.registerMcpServerDefinitionProvider && vscode.McpStdioServerDefinition) {
    context.subscriptions.push(
      vscode.lm.registerMcpServerDefinitionProvider("alsore.gateway", {
        provideMcpServerDefinitions: () => (fs.existsSync(EXE) ? [new vscode.McpStdioServerDefinition("alsoRE gateway", EXE, [])] : []),
      }),
    );
  }
}

module.exports = { activate, deactivate() {} };
