#!/usr/bin/env bash
# self-check for every hook; runs in a throwaway HOME
R=$(cd "$(dirname "$0")/.." && pwd)
export CARGO_HOME=${CARGO_HOME:-$HOME/.cargo} RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.rustup}
"$CARGO_HOME/bin/cargo" build --release --quiet --manifest-path "$R/Cargo.toml" || exit 1
mkdir -p "$R/bin" && cp "$R/target/release/lean" "$R/bin/lean"
export LEAN_NO_DEPS=1
T=$(mktemp -d); export HOME=$T; unset VIRTUAL_ENV
git init -q "$T/repo"; cd "$T/repo"
fail=0
ok() { eval "$2" && echo "ok   $1" || { echo "FAIL $1"; fail=1; }; }
guard() { jq -nc --arg c "$1" --arg d "$PWD" '{cwd:$d,tool_input:{command:$c}}' | "$R/bin/lean" guard; }
learn() { jq -nc --arg d "$PWD" --arg s "$1" '{cwd:$d,session_id:$s,tool_input:{command:"pytest -q token=abc123"},error:"Exit code 127\nbash: pytest: command not found"}' | "$R/bin/lean" fail; }
limit() { echo "{\"context\":$1}" >"$T/.claude/lean/usage-$2.json"; echo "{\"session_id\":\"$2\"}" | "$R/bin/lean" limit; }

ok "pip without venv denied" 'guard "pip install x" | grep -q deny'
ok "venv creation allowed"   '[ -z "$(guard "python3 -m venv .venv && .venv/bin/pip install x")" ]'
ok "system python ok w/o venv" '[ -z "$(guard "python3 -V")" ]'
mkdir .venv
ok "bare python denied"      'guard "cd . && python3 a.py" | grep -q deny'
ok "activated ok"            '[ -z "$(guard "source .venv/bin/activate && python a.py")" ]'
ok "quoted text ignored"     '[ -z "$(guard "git commit -m \"x; pip install y\"")" ]'
ok "grep -r nudged"          'guard "grep -r foo ." | grep -q additionalContext'
seq 300 >big
ok "big cat nudged"          'guard "cat big" | grep -q additionalContext'
learn s1; learn s1
ok "one session: no skill"   '[ ! -f .claude/lean/microskills.md ]'
learn s2 >/dev/null
ok "two sessions: skill"     'grep -q "command not found" .claude/lean/microskills.md'
ok "secret masked"           '! grep -rq abc123 .claude/lean'
ok "start injects notes"     'echo "{\"cwd\":\"$PWD\"}" | "$R/bin/lean" start | grep -q "command not found"'
mkdir -p "$T/.claude/lean"
ok "79% quiet"               '[ -z "$(limit 79 a)" ]'
ok "85% nudge"               'limit 85 a | grep -q continue'
ok "nudge once"              '[ -z "$(limit 86 a)" ]'
ok "95% stop"                'limit 95 a | grep -q "then stop"'
ok "statusline saves usage"  'echo "{\"session_id\":\"z\",\"context_window\":{\"used_percentage\":42.5}}" | "$R/bin/lean" status | grep -q "ctx 42%" && grep -q 42.5 "$T/.claude/lean/usage-z.json"'

tool() { jq -nc --arg t "$1" --arg f "$2" --arg d "$PWD" '{cwd:$d,tool_name:$t,tool_input:{file_path:$f}}' | "$R/bin/lean" guard; }
printf 'API_KEY=topsecret\nexport DB_URL="x\nQkFTRTY0c2VjcmV0=\n"\n# c=1\n' >.env
ok "read .env denied"        'tool Read "$PWD/.env" | grep -q deny'
ok "example has keys only"   '[ "$(cat .env.example)" = "$(printf "API_KEY=\nDB_URL=")" ]'
ok "read example allowed"    '[ -z "$(tool Read .env.example)" ]'
ok "write .env denied"       'tool Write .env.local | grep -q deny'
for c in "cat .env" "grep KEY ./.env" "source .env" "echo A=1 >> .env" "cp .env /tmp/x" "git show HEAD:.env" "cat \"$HOME/.ssh/id_rsa\""; do
  ok "denied: $c"            'guard "$c" | grep -q deny'
done
for c in "ls -a .env" "git status" "echo .env >> .gitignore" "cat .env.example" "git commit -m \"ignore .env files\""; do
  ok "allowed: $c"           '[ -z "$(guard "$c")" ]'
done
ok "apply_patch .env denied" 'jq -nc "{tool_name:\"apply_patch\",tool_input:{command:\"*** Update File: .env\"}}" | "$R/bin/lean" guard | grep -q deny'
ok "normal command silent"   '[ -z "$(guard "cargo build")" ]'
ok "resume start silent"     '[ -z "$(echo "{\"source\":\"resume\",\"cwd\":\"$PWD\"}" | "$R/bin/lean" start)" ]'
mkdir -p .claude/lean && echo '{"db":"postgres"}' > .claude/lean/memory.json
ok "compact reloads memory" 'echo "{\"source\":\"compact\",\"cwd\":\"$PWD\"}" | "$R/bin/lean" start | grep -q postgres'
echo '- api -> stores in -> sqlite' > .claude/lean/graph.md
ok "start loads graph"       'echo "{\"cwd\":\"$PWD\"}" | "$R/bin/lean" start | grep -q "stores in -> sqlite"'

mkdir -p "$T"/.claude/plugins/synced/a/{claude-seo,remotion,superpowers}
git init -q "$T/code"; touch "$T/code/Cargo.toml"
"$R/bin/lean" scope "$T/code" >/dev/null
L="$T/code/.claude/settings.local.json"
ok "scope disables seo"      '[ "$(jq ".enabledPlugins[\"claude-seo@synced\"]" "$L")" = false ]'
ok "scope leaves superpowers" '! grep -q superpowers "$L"'
(cd "$T/code" && "$R/bin/lean" scope --enable claude-seo >/dev/null)
"$R/bin/lean" scope "$T/code" >/dev/null
ok "enable sticks"           '! grep -q claude-seo "$L"'
ok "opencode blocks .env"    'node --input-type=module -e "const p=await (await import(\"$R/adapters/opencode/lean-agent.js\")).default({directory:\"$PWD\"}); await p[\"tool.execute.before\"]({tool:\"read\"},{args:{filePath:\".env\"}}).then(()=>process.exit(1),()=>{})"'
ok "agy injects rules"       'bash "$R/adapters/agy/start.sh" | jq -e ".injectSteps[0]" >/dev/null'
ok "versions match"          'v=$(sed -n "s/^version = \"\(.*\)\"/\1/p" "$R/Cargo.toml"); ! jq -r .version "$R"/.claude-plugin/plugin.json "$R"/.codex-plugin/plugin.json "$R"/adapters/agy/plugin.json | grep -qvx "$v"'
U=$T/.local/share/lean-agent; mkdir -p "$U/bin" "$T/stub"; cp "$R/update.sh" "$U"
# fake curl serves an "installer" that only leaves a marker
printf '#!/bin/sh\nwhile [ "$1" != -o ]; do shift; done\nprintf "rev=%%040d\\ntouch \\"$HOME/updated\\"\\n" 1 >"$2"\n' >"$T/stub/curl"; chmod +x "$T/stub/curl"
ok "update runs new installer" 'PATH="$T/stub:$PATH" bash "$U/update.sh"; [ -f "$T/updated" ]'
ok "update once a day"         'rm "$T/updated"; PATH="$T/stub:$PATH" bash "$U/update.sh"; [ ! -f "$T/updated" ]'
ok "update can be turned off"  'rm "$U/bin/update.stamp"; LEAN_NO_UPDATE=1 PATH="$T/stub:$PATH" bash "$U/update.sh"; [ ! -f "$T/updated" ]' 

echo "{\"model\":\"x\"}" >"$T/.claude/settings.json"
bash "$R/install.sh" >/dev/null; a=$(jq -S . "$T/.claude/settings.json")
bash "$R/install.sh" >/dev/null; b=$(jq -S . "$T/.claude/settings.json")
ok "install idempotent"      '[ "$a" = "$b" ]'
ok "enabled + statusline"    'jq -e ".enabledPlugins[\"lean-agent@lean-agent\"] and .statusLine" "$T/.claude/settings.json" >/dev/null'
bash "$R/install.sh" --uninstall >/dev/null
ok "uninstall restores"      '[ "$(jq -Sc . "$T/.claude/settings.json")" = "{\"model\":\"x\"}" ]'
rm -rf "$T"; exit $fail
