#!/usr/bin/env bash
# usage: install.sh [--replace-te | --uninstall]
set -e
command -v jq >/dev/null || { echo "need jq: sudo apt install jq"; exit 1; }
R=$(cd "$(dirname "$0")" && pwd)
F=$HOME/.claude/settings.json
B=$F.bak-lean
K=lean-agent@lean-agent
T=tokeneconomizer@tokeneconomizer
O=$HOME/.config/opencode/plugins/lean-agent.js
DENY='["Read(**/.env)","Read(**/.env.local)","Read(**/.env.production)","Read(**/*.pem)","Read(~/.ssh/**)","Read(~/.aws/**)"]'
mkdir -p "$(dirname "$F")"
[ -s "$F" ] || echo '{}' >"$F"
LOG=$(mktemp); pid=
trap 'rm -f "$LOG"; [ -t 1 ] && printf "\033[?25h"' EXIT
trap '[ -n "$pid" ] && kill $pid 2>/dev/null; exit 130' INT TERM
V=$(sed -n 's/^version = "\(.*\)"/\1/p' "$R/Cargo.toml")
done_n=0 total=2
# same look as the opencode installer: one orange bar, redrawn in place
bar() {
  local on off p=$((done_n * 100 / total)); on=$((p * 40 / 100)) off=$((40 - on))
  printf -v on '%*s' $on ''; printf -v off '%*s' $off ''
  printf '\033[38;5;214m%s%s %3d%%\033[0m' "${on// /■}" "${off// /･}" $p; }
ok() {
  [ $done_n -ge $total ] || done_n=$((done_n + 1))
  [ -t 1 ] && printf '\r\033[K' || echo "ok: $1"
}
# step "label" cmd...: progress bar on a terminal, output shown only on failure
step() {
  local msg=$1 rc=0; shift
  "$@" >"$LOG" 2>&1 & pid=$!
  if [ -t 1 ]; then
    printf '\033[?25l'
    while kill -0 $pid 2>/dev/null; do printf '\r\033[K%s %s' "$(bar)" "$msg"; sleep 0.1; done
  fi
  wait $pid || rc=$?
  pid=
  [ $rc = 0 ] && { ok "$msg"; return; }
  printf '\r\033[K✘ %s\n' "$msg"; tail -n 20 "$LOG"; return $rc
}
edit() { jq "$@" "$F" >"$F.tmp" && cat "$F.tmp" >"$F" && rm "$F.tmp"; }

if [ "$1" = --uninstall ]; then
  old=null; [ -f "$B" ] && old=$(jq -c --arg t "$T" '.enabledPlugins[$t]' "$B")
  command -v claude >/dev/null && { claude plugin uninstall $K; claude plugin marketplace remove lean-agent; } >/dev/null 2>&1 || true
  had='[]'; [ -f "$B" ] && had=$(jq -c '.permissions.deny // []' "$B")
  command -v codex >/dev/null && { codex plugin remove $K; codex plugin marketplace remove lean-agent; } >/dev/null 2>&1 || true
  command -v agy >/dev/null && agy plugin uninstall lean-agent >/dev/null 2>&1 || true
  [ -L "$O" ] && rm "$O"
  edit --arg k $K --arg t $T --argjson old "$old" --arg s "$R/bin/lean status" --argjson had "$had" --argjson d "$DENY" '
    (if .permissions.deny then .permissions.deny -= ($d - $had) else . end)
    | if .permissions.deny == [] then del(.permissions.deny) else . end
    | if .permissions == {} then del(.permissions) else . end
    | del(.enabledPlugins[$k], .extraKnownMarketplaces["lean-agent"])
    | if .statusLine.command == $s then del(.statusLine) else . end
    | if $old != null then .enabledPlugins[$t] = $old else . end
    | if .enabledPlugins == {} then del(.enabledPlugins) else . end
    | if .extraKnownMarketplaces == {} then del(.extraKnownMarketplaces) else . end'
  rm -f "$B"; echo "removed"; exit 0
fi

# only the first run backs up, so the original survives re-runs
[ -f "$B" ] || cp "$F" "$B"
chmod +x "$R"/adapters/agy/start.sh
old=$(cat "$R/bin/version" 2>/dev/null || true)
ver=v$V
[ -z "$old" ] || [ "$old" = "$V" ] || ver="v$old -> v$V"
# build and settings are counted above; one more per optional part
for c in claude codex opencode agy; do command -v $c >/dev/null && total=$((total + 1)); done
[ -n "$LEAN_NO_DEPS" ] || total=$((total + 1))
C=${CARGO_HOME:-$HOME/.cargo}/bin/cargo
command -v cargo >/dev/null && C=cargo
if ! command -v "$C" >/dev/null; then
  total=$((total + 1))
  rustup_get() { set -o pipefail; curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --no-modify-path; }
  step "Installing Rust for this user (no sudo)" rustup_get
  C=${CARGO_HOME:-$HOME/.cargo}/bin/cargo
fi
step "Building the hook binary" "$C" build --release --quiet --manifest-path "$R/Cargo.toml" --target-dir "$R/target"
mkdir -p "$R/bin" && cp "$R/target/release/lean" "$R/bin/lean.tmp" && mv "$R/bin/lean.tmp" "$R/bin/lean"
echo "$V" >"$R/bin/version"
if command -v claude >/dev/null; then
  claude plugin marketplace add "$R" >/dev/null 2>&1 || true
  # install leaves an existing copy as is; update picks up the new version
  plug() { claude plugin install $K && claude plugin update $K; }
  step "Claude Code plugin" plug || echo "warn: claude plugin install/update failed, relying on settings"
fi
edit --arg k $K --arg r "$R" --arg s "$R/bin/lean status" --argjson d "$DENY" '
  .permissions.deny = ((.permissions.deny // []) as $have | $have + ($d - $have))
  | .extraKnownMarketplaces["lean-agent"] = {source:{source:"directory",path:$r}}
  | .enabledPlugins[$k] = true
  | .statusLine //= {type:"command",command:$s}'
ok "Claude Code settings"
[ "$(jq -r .statusLine.command "$F")" = "$R/bin/lean status" ] ||
  echo "warn: kept your statusLine; usage nudges need: $R/bin/lean status"
[ "$1" = --replace-te ] && edit --arg t $T '.enabledPlugins[$t] = false'
if command -v codex >/dev/null; then
  codex plugin marketplace add "$R" >/dev/null 2>&1 || true
  step "Codex plugin" codex plugin add $K && echo "  approve its hooks in Codex with /hooks" || echo "warn: codex install failed"
fi
if command -v opencode >/dev/null; then
  mkdir -p "$(dirname "$O")" && ln -sfn "$R/adapters/opencode/lean-agent.js" "$O" && ok "opencode: linked"
fi
if command -v agy >/dev/null; then
  cp "$R/rules.md" "$R/adapters/agy/rules.md"
  agy plugin install "$R/adapters/agy" >/dev/null && ok "agy: rules only, no file guard there"
fi
# CLI tools the rules rely on; a failure here never undoes the install
deps() {
  local pkgs=() sudo=sudo
  command -v rg >/dev/null || pkgs+=(ripgrep)
  command -v fdfind >/dev/null || command -v fd >/dev/null || pkgs+=(fd-find)
  [ $EUID = 0 ] && sudo=
  if [ ${#pkgs[@]} != 0 ]; then
    # ask for the password before the spinner hides the prompt
    if command -v apt-get >/dev/null && { [ -z "$sudo" ] || sudo -n true 2>/dev/null || { [ -t 1 ] && sudo -v; }; }; then
      step "Installing ${pkgs[*]}" $sudo apt-get install -y "${pkgs[@]}" || echo "warn: run: sudo apt-get update && sudo apt-get install ${pkgs[*]}"
    else
      echo "warn: install with your package manager: ${pkgs[*]}"
    fi
  fi
  command -v uv >/dev/null || [ -x "$HOME/.local/bin/uv" ] && return
  uv_get() { set -o pipefail; curl -LsSf https://astral.sh/uv/install.sh | UV_NO_MODIFY_PATH=1 sh; }
  step "Installing uv to ~/.local/bin" uv_get || echo "warn: uv not installed"
}
[ -n "$LEAN_NO_DEPS" ] || deps
git -C "$R" rev-parse HEAD >"$R/bin/rev" 2>/dev/null || true
done_n=$total
[ -t 1 ] && printf '\r\033[K%s\n' "$(bar)"
echo "lean-agent $ver installed, active in new sessions"
