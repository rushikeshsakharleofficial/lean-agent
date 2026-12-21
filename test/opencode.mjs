// usage: node test/opencode.mjs <repo root>, run inside a throwaway repo
import assert from "node:assert";
import { readFileSync } from "node:fs";

const plugin = (await import(`${process.argv[2]}/adapters/opencode/lean-agent.js`)).default;
assert.equal(plugin.id, "lean-agent");
const hooks = {};
const hook = async (name, fn) => void (hooks[name] = fn);
const cwd = process.cwd();
await plugin.setup({ location: { directory: cwd }, session: { hook }, tool: { hook } });

const event = { sessionID: "s1", system: [] };
hooks.context(event);
assert.equal(event.system[0].type, "text");
assert.match(event.system[0].text, /lean-agent rules/);

const secret = ".env";
assert.throws(() => hooks["execute.before"]({ tool: "read", input: { path: secret } }), /Secret file/);
assert.throws(() => hooks["execute.before"]({ tool: "shell", input: { command: `cat ${secret}` } }), /Secret file/);
hooks["execute.before"]({ tool: "read", input: { path: "README.md" } });

// the same failure in two sessions becomes a micro-skill
for (const sessionID of ["a", "b"])
  hooks["execute.after"]({
    tool: "shell",
    sessionID,
    input: { command: "nosuchtool -x" },
    result: { output: { exitCode: 127 }, content: [{ type: "text", text: "nosuchtool: not found" }] },
  });
assert.match(readFileSync(".claude/lean/microskills.md", "utf8"), /nosuchtool: not found/);

const v1 = await plugin.server({ directory: cwd });
await assert.rejects(v1["tool.execute.before"]({ tool: "read" }, { args: { filePath: secret } }), /Secret file/);
