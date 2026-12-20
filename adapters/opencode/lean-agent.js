import { execFileSync } from "node:child_process";
import { realpathSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(realpathSync(fileURLToPath(import.meta.url))), "../..");
const names = { bash: "Bash", read: "Read", write: "Write", edit: "Edit", grep: "Grep", glob: "Glob", patch: "apply_patch" };
const run = (command, data) => {
  try {
    return execFileSync(join(root, "bin/lean"), [command], { input: JSON.stringify(data), encoding: "utf8" });
  } catch {
    return "";
  }
};

const LeanAgent = async ({ directory }) => ({
  "experimental.chat.system.transform": async (_input, output) => {
    output.system.push(run("start", { cwd: directory, source: "startup" }));
  },
  "tool.execute.before": async (input, output) => {
    const args = output.args ?? {};
    const out = run("guard", {
      cwd: directory,
      tool_name: names[input.tool] ?? input.tool,
      tool_input: { ...args, file_path: args.filePath, input: args.patchText },
    });
    const hook = out && JSON.parse(out).hookSpecificOutput;
    if (hook?.permissionDecision === "deny") throw new Error(hook.permissionDecisionReason);
  },
  "tool.execute.after": async (input, output) => {
    const code = output.metadata?.exit;
    if (input.tool !== "bash" || !code) return;
    run("fail", { cwd: directory, session_id: input.sessionID, tool_input: input.args, error: String(output.output) });
  },
});

export default LeanAgent;
