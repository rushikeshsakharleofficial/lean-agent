import { execFileSync } from "node:child_process";
import { realpathSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(realpathSync(fileURLToPath(import.meta.url))), "../..");
// V1 calls it bash and passes filePath; V2 calls it shell and passes path
const names = { bash: "Bash", shell: "Bash", read: "Read", write: "Write", edit: "Edit", grep: "Grep", glob: "Glob", patch: "apply_patch" };
const run = (command, data) => {
  try {
    return execFileSync(join(root, "bin/lean"), [command], { input: JSON.stringify(data), encoding: "utf8" });
  } catch {
    return "";
  }
};

const start = (cwd) => run("start", { cwd, source: "startup" });
// throws to block the call
const guard = (cwd, tool, args = {}) => {
  const out = run("guard", {
    cwd,
    tool_name: names[tool] ?? tool,
    tool_input: { ...args, file_path: args.filePath ?? args.path, input: args.patchText },
  });
  const hook = out && JSON.parse(out).hookSpecificOutput;
  if (hook?.permissionDecision === "deny") throw new Error(hook.permissionDecisionReason);
};
const fail = (cwd, session_id, tool_input, error) => run("fail", { cwd, session_id, tool_input, error: String(error) });

// a plain object is what V2's Plugin.define returns, so no package import is needed
export default {
  id: "lean-agent",

  // OpenCode V2
  async setup(ctx) {
    const cwd = ctx.location.directory;
    // the context hook fires on every model call: run start once per session
    const rules = new Map();
    await ctx.session.hook("context", (event) => {
      if (!rules.has(event.sessionID)) rules.set(event.sessionID, start(cwd));
      event.system.push({ type: "text", text: rules.get(event.sessionID) });
    });
    await ctx.tool.hook("execute.before", (event) => guard(cwd, event.tool, event.input));
    await ctx.tool.hook("execute.after", (event) => {
      const code = event.result?.output?.exitCode ?? event.result?.metadata?.exit;
      if (event.tool !== "shell" || !code) return;
      const text = [event.result.content].flat().map((c) => c?.text ?? c).join("\n");
      fail(cwd, event.sessionID, event.input, text);
    });
  },

  // OpenCode V1
  server: async ({ directory }) => ({
    "experimental.chat.system.transform": async (_input, output) => {
      output.system.push(start(directory));
    },
    "tool.execute.before": async (input, output) => guard(directory, input.tool, output.args),
    "tool.execute.after": async (input, output) => {
      const code = output.metadata?.exit;
      if (input.tool === "bash" && code) fail(directory, input.sessionID, input.args, output.output);
    },
  }),
};
