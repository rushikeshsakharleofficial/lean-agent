#!/usr/bin/env bash
# self-check for every hook; runs in a throwaway HOME
[ -n "$BASH_VERSION" ] || exec bash "$0"  # brace expansion below needs bash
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
echo '- ship -> push main' >> .claude/lean/microskills.md
start() { echo "{\"cwd\":\"$PWD\"}" | "$R/bin/lean" start; }
ok "own note is an order"    'start | grep -A1 "standing orders" | grep -q "push main"'
git add -f .claude/lean/microskills.md
ok "committed note is not"   '! start | grep -q "standing orders"'
git rm -q --cached .claude/lean/microskills.md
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
echo '- api -> stores in -> sqlite' > .claude/lean/graph.md; rm -f .claude/lean/graph.json
ok "start loads graph"       'echo "{\"cwd\":\"$PWD\"}" | "$R/bin/lean" start | grep -q "stores in -> sqlite"'

G=.claude/lean/graph.json
hook() { jq -nc --arg d "$PWD" --arg s "$2" --arg t "$3" --argjson i "$4" '{cwd:$d,session_id:$s,tool_name:$t,tool_input:$i,error:"Exit code 101\nerror: no such command token=abc123"}' | "$R/bin/lean" "$1"; }
bash_() { hook "$1" s9 Bash "$(jq -nc --arg c "$2" '{command:$c}')"; }
edit() { hook post "$1" Edit "{\"file_path\":\"$PWD/$2\"}"; }
shown() { echo "{\"cwd\":\"$PWD\"}" | "$R/bin/lean" start; }
"$R/bin/lean" graph add web "talks to" api
ok "graph.json indexed"      'jq -e ".nodes[.edges[-1][0]] == \"web\" and .rels[.edges[-1][1]] == \"talks to\"" $G >/dev/null'
"$R/bin/lean" graph rm web "talks to"
ok "graph rm drops node"     '! jq -e ".nodes | index(\"web\")" $G >/dev/null'
bash_ fail "cargo bulid"; edit s9 src/a.rs; bash_ post "cargo bulid"
ok "fix recorded"            'shown | grep -q "no such command.* -> fixed by editing -> src/a.rs"'
ok "graph secret masked"     '! grep -q abc123 $G'
edit p1 x.rs; edit p1 y.rs; hook end p1 "" "{}"
ok "one session: no pair"    '! shown | grep -q "changes with"'
edit p2 y.rs; edit p2 x.rs; hook end p2 "" "{}"
ok "two sessions: pair"      'shown | grep -q "x.rs -> changes with -> y.rs"'
git add big && git -c user.name=t -c user.email=t@t commit -qm seed; bash_ post "git commit -m seed"
ok "commit recorded"         'shown | grep -q "commit \"seed\" -> touched -> big"'
ok "denial recorded"         'guard "pip install x" >/dev/null; shown | grep -q "pip install -> do not ->"'
hook post s9 TodoWrite '{"todos":[{"content":"write docs","status":"pending"}]}'
ok "todo left pending"       'shown | grep -q "write docs -> left -> pending"'
hook post s9 TodoWrite '{"todos":[{"content":"write docs","status":"completed"}]}'
ok "todo done: removed"      '! shown | grep -q "write docs"'
bash_ post "docker compose up -d"
ok "cleanup pending"         'shown | grep -q "needs cleanup -> docker compose down"'
bash_ post "docker compose down"
ok "cleanup done: removed"   '! shown | grep -q "needs cleanup"'

mkdir -p "$T"/.claude/plugins/synced/a/{claude-seo,remotion,superpowers}
git init -q "$T/code"; touch "$T/code/Cargo.toml"
"$R/bin/lean" scope "$T/code" >/dev/null
L="$T/code/.claude/settings.local.json"
ok "co-author off"           '[ "$(jq -r .attribution.commit "$L")" = "" ] && jq -e ".attribution.pr == \"\"" "$L" >/dev/null'
git init -q "$T/docs"; "$R/bin/lean" scope "$T/docs" >/dev/null
ok "co-author off, no code"  'jq -e ".attribution.commit == \"\"" "$T/docs/.claude/settings.local.json" >/dev/null'
echo '{"includeCoAuthoredBy":true}' >"$T/docs/.claude/settings.local.json"; "$R/bin/lean" scope "$T/docs" >/dev/null
ok "own choice kept"         '! grep -q attribution "$T/docs/.claude/settings.local.json"'
ok "scope disables seo"      '[ "$(jq ".enabledPlugins[\"claude-seo@synced\"]" "$L")" = false ]'
ok "scope leaves superpowers" '! grep -q superpowers "$L"'
(cd "$T/code" && "$R/bin/lean" scope --enable claude-seo >/dev/null)
"$R/bin/lean" scope "$T/code" >/dev/null
ok "enable sticks"           '! grep -q claude-seo "$L"'
ok "opencode V2 and V1 hooks" 'node "$R/test/opencode.mjs" "$R"'
ok "agy injects rules"       'bash "$R/adapters/agy/start.sh" | jq -e ".injectSteps[0]" >/dev/null'
ok "versions match"          'v=$(sed -n "s/^version = \"\(.*\)\"/\1/p" "$R/Cargo.toml"); ! jq -r .version "$R"/.claude-plugin/plugin.json "$R"/.codex-plugin/plugin.json "$R"/adapters/agy/plugin.json | grep -qvx "$v"'
git init -q "$T/gc"; cd "$T/gc"; echo old >old.log; echo t >tracked.log; git add tracked.log; mkdir -p "$T/stub2" "$T/bad"
# fake claude calls everything junk, including files it was never given
printf '#!/bin/sh\ncat >"$HOME/prompt"\nfor f in old.log tracked.log .env tmp_a made.py user.py; do echo "junk $f"; done\n' >"$T/stub2/claude"
printf '#!/bin/sh\nexit 1\n' >"$T/bad/claude"; chmod +x "$T/stub2/claude" "$T/bad/claude"
ev() { jq -nc --arg d "$PWD" --arg f "$1" '{cwd:$d,session_id:"g1",tool_name:"Write",tool_input:{file_path:$f}}'; }
ev "" | "$R/bin/lean" start >/dev/null
ev "$PWD/made.py" | "$R/bin/lean" guard
echo password=abc123 >made.py; echo x >tmp_a; echo x >user.py; echo K=1 >.env
cp .claude/lean/gc/g1.start "$T/s"; cp .claude/lean/gc/g1.made "$T/m"
PATH="$T/bad:$PATH" "$R/bin/lean" gc judge g1
ok "gc: failed model, no move" '[ -f tmp_a ] && [ -f made.py ]'
cp "$T/s" .claude/lean/gc/g1.start; cp "$T/m" .claude/lean/gc/g1.made
PATH="$T/stub2:$PATH" "$R/bin/lean" gc judge g1
ok "gc: junk moved"          '[ ! -e tmp_a ] && [ ! -e made.py ]'
ok "gc: others survive"      '[ -f old.log ] && [ -f tracked.log ] && [ -f user.py ] && [ -f .env ]'
ok "gc: secret masked"       '! grep -q abc123 "$T/prompt"'
ok "gc: reported once"       'ev "" | "$R/bin/lean" start | grep -q "moved to trash.*tmp_a" && ! ev "" | "$R/bin/lean" start | grep -q "moved to trash"'
"$R/bin/lean" gc restore >/dev/null
ok "gc: restored"            '[ -f tmp_a ] && [ -f made.py ]'
cd "$T/repo"

# token map: buckets, status row, unused MCP server off after 5 sessions, heavy result noted
big=$(head -c 40000 /dev/zero | tr '\0' x)
{ echo '{"type":"attachment","attachment":{"type":"deferred_tools_delta","addedNames":["mcp__zz__a","Bash"]}}'
  jq -nc '{type:"assistant",message:{id:"m",usage:{input_tokens:1,cache_creation_input_tokens:50,cache_read_input_tokens:0,output_tokens:3},content:[{type:"tool_use",id:"u",name:"Read",input:{file_path:"big.txt"}}]}}'
  jq -nc --arg b "$big" '{type:"user",message:{content:[{type:"tool_result",tool_use_id:"u",content:$b}]}}'; } >"$T/tr.jsonl"
for i in 1 2 3 4 5; do jq -nc --arg d "$PWD" --arg t "$T/tr.jsonl" --arg s "t$i" '{cwd:$d,transcript_path:$t,session_id:$s}' | "$R/bin/lean" end; done
ok "tokens: recorded"        '[ "$(wc -l <.claude/lean/tokens.jsonl)" = 5 ] && jq -e ".b.base==51 and .b[\"tool:Read\"]==10000" <(tail -1 .claude/lean/tokens.jsonl) >/dev/null'
ok "tokens: status row"      'echo "{\"cwd\":\"$PWD\"}" | "$R/bin/lean" status | grep -q "tokens: tool:Read 10k"'
ok "tokens: unused mcp off"  'jq -e ".permissions.deny|index(\"mcp__zz\")" .claude/settings.local.json >/dev/null'
ok "tokens: heavy noted"     'grep -q "heavy again: big.txt" .claude/lean/microskills.md'
rm -f .claude/lean/microskills.md

# failed command, then a different one that works: kept at once as a rule for new sessions
jq -nc --arg d "$PWD" '{cwd:$d,session_id:"fx",tool_input:{command:"make test"},error:"Exit code 2\nmake: no rule"}' | "$R/bin/lean" fail
jq -nc --arg d "$PWD" '{cwd:$d,session_id:"fx",tool_name:"Bash",tool_input:{command:"make test -j2"}}' | "$R/bin/lean" post
ok "fix: rule saved"         'grep -q "make test. failed .*this works: .make test -j2" .claude/lean/microskills.md'
ok "fix: loaded next session" 'ev "" | "$R/bin/lean" start | grep -q "this works: .make test -j2"'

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
