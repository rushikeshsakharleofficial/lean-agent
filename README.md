# lean-agent

A plugin that helps coding agents spend fewer tokens and stay away from secret files. Built for Claude Code, with adapters for Codex, opencode and Antigravity (`agy`).

![Rust](https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white)
![Bash](https://img.shields.io/badge/Bash-4EAA25?style=for-the-badge&logo=gnubash&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-FCC624?style=for-the-badge&logo=linux&logoColor=black)

## What it does

- **Short replies and tight commands:** adds a small rule set at session start and hints when `cat`, `grep -r` or `find /` would print too much.
- **Secret guard:** blocks reading and writing `.env` and key files. Reading an existing one creates a `.example` file without the values.
- **`.venv` guard:** blocks system `python`/`pip` in projects with a `.venv`, and `pip install` without one.
- **Cleans up:** at session end, new untracked junk files are judged by Haiku and moved to `.claude/lean/gc/trash/` for 7 days (`lean gc restore`; off with `LEAN_NO_GC=1`).
- **Learns from failures:** the same error in two sessions is saved to `<repo>/.claude/lean/microskills.md`.
- **Handover:** asks the agent to write `HANDOVER.md` at 80% and 90% usage.
- **Per-project scope:** switches off unrelated content plugins and connectors in code repos.
- **Auto-update:** a `curl` install checks once a day at session start and runs the new installer in the background (log: `bin/update.log`). Set `LEAN_NO_UPDATE=1` to turn it off.
- **Quiet hooks:** they print only when there is something to say.
- **Haiku chores:** hands commits, uploads and summaries to a small background agent (Claude Code).
- **Token map:** the status line shows the three biggest token users of your last session (base prompt, tool results, MCP servers, skills), and `lean tokens` prints the table. It only reads the transcript, so it costs no model tokens (running `! lean tokens` inside a session adds its output to the context). An MCP server that was loaded but never called in 5 sessions is switched off for the repo (`lean scope --enable NAME` undoes it), and a tool result over ~8k tokens is saved to the graph with a cheaper way to ask.
- **Knowledge graph:** what the agent learns is saved as `subject -> relation -> object` edges in an indexed `.claude/lean/graph.json` and loaded into every new session, headless runs included. In Claude Code the hooks record error fixes, commits, files changed together, denied commands, open todos and pending cleanups with no model call; the agent adds decisions with `lean graph add`.

## Install

Run as your normal user. The `curl` installer needs `git` and `jq`. It installs [Rust](https://rustup.rs/) with rustup if missing. Tested on Linux; macOS is untested.

```sh
curl -fsSL https://downloads.sysupdate.in/install.sh | bash
```

It installs a pinned commit into `~/.local/share/lean-agent`. [Read the script](web/install.sh) before piping it to a shell.

Then start a new session. In Codex, approve the hooks with `/hooks`.

### What the installer changes

- `~/.claude/settings.json`: enables the plugin, adds `Read` deny rules for secret files, and sets the status line if you have none. The first run saves a backup as `settings.json.bak-lean`.
- Adds the plugin to Codex, opencode and `agy` when they are installed.
- Installs missing `rg` and `fd` with `apt-get` (may ask for your sudo password) and `uv` into `~/.local/bin`. Set `LEAN_NO_DEPS=1` to skip this.

If you keep your own status line, the 80%/90% handover prompts do not fire.

## Commands

| In a session | Does |
|---|---|
| `/lean-agent:handover` | Write `HANDOVER.md` for the next agent |
| `/lean-agent:doctor` | Find broken or unneeded plugins, hooks and MCP servers |
| `/lean-agent:learn` | Save a repo note |
| `/lean-agent:tools` | Install a missing tool |

To turn a switched-off plugin back on, run this inside the repo (in a clone, use its `bin/lean`):

```sh
~/.local/share/lean-agent/bin/lean scope --enable NAME
```

## Agent support

| Agent | Rules | File guard | Learning | Usage prompts |
|---|---|---|---|---|
| Claude Code | yes | yes | yes | yes |
| Codex | yes | shell and patches | no | no |
| opencode | yes | yes | yes | no |
| agy | yes | no | no | no |

The opencode and `agy` adapters have not been run inside those agents.

## How it works

```mermaid
flowchart LR
    A[Coding agent] -->|hook events| B[bin/lean]
    B --> C[Block or hint]
    B --> D[".claude/lean/ notes"]
    B --> E[Project settings.local.json]
```

Claude Code and Codex call the Rust binary from their hooks, and opencode calls it through `adapters/opencode/`. `agy` only receives the rules.

## Limits

The secret guard is not a sandbox. A script or a directory-wide search can still read secret files.

## Develop

```sh
cargo test        # unit tests
bash test/run.sh  # hook and installer checks
```

## License

[MIT](LICENSE)
