import { createInterface } from "node:readline";

const send = (m) => process.stdout.write(JSON.stringify(m) + "\n");
let calls = 0;
createInterface({ input: process.stdin }).on("line", (line) => {
  const { id, method, params } = JSON.parse(line);
  if (id === undefined) return;
  const reply = (result) => send({ jsonrpc: "2.0", id, result });
  if (method === "initialize") return reply({ protocolVersion: "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: "fake", version: "0" } });
  if (method === "tools/list") {
    return reply({
      tools: [
        { name: "decompile", description: "Decompile a function", inputSchema: { type: "object" }, annotations: { readOnlyHint: true } },
        { name: "rename", description: "Rename a function", inputSchema: { type: "object" } },
      ],
    });
  }
  if (method === "tools/call") {
    calls += 1;
    const body = params.name === "decompile" ? "nop\n".repeat(50) + Array.from({ length: 900 }, (_, i) => `line ${i}`).join("\n") : "ok";
    return reply({ content: [{ type: "text", text: `${body}\ncall ${calls}` }], structuredContent: { result: body } });
  }
  send({ jsonrpc: "2.0", id, error: { code: -32601, message: "no" } });
});
