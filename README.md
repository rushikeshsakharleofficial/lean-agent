# lean-agent

Token optimizer for Claude Code: short replies, tight command output, a `.venv` guard, repo micro-skills learned from repeated failures, and `HANDOVER.md` nudges at 80% and 90% usage.

```sh
./install.sh               # enable for new sessions
./install.sh --replace-te  # also switch off tokeneconomizer
./install.sh --uninstall
bash test/run.sh           # self-check
cargo test                 # unit tests
```

Secret files are blocked and replaced by a keys-only `.env.example`. This is a guard, not a sandbox: a script or a directory-wide search can still read them.
In code repos, unrelated content plugins and connectors are switched off (`bin/lean scope --enable NAME` to undo).

| Agent | Rules | File guard | Learning | Usage nudge |
|---|---|---|---|---|
| Claude Code | yes | yes | yes | yes |
| Codex | yes | shell and patches | no | no |
| opencode | yes | yes | yes | no |
| agy | yes | no | no | no |

Skills: `lean-agent:handover`, `doctor`, `learn`, `tools`. Hooks are one Rust binary, built by `install.sh` (needs `jq`, `git`; installs rustup if missing). It also installs missing `rg` and `fd` (apt, asks for sudo) and `uv`.
Learned notes live in `<repo>/.claude/lean/`.
