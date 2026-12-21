#!/usr/bin/env bash
# daily self-update of a curl install, started by the session hook; off with LEAN_NO_UPDATE=1
R=$(cd "$(dirname "$0")" && pwd)
# a dev clone is never touched
[ -z "$LEAN_NO_UPDATE" ] && [ "$R" = "$HOME/.local/share/lean-agent" ] || exit 0
[ -z "$(find "$R/bin/update.stamp" -mmin -1440 2>/dev/null)" ] || exit 0
touch "$R/bin/update.stamp" || exit 0
new=$(mktemp) || exit 0; trap 'rm -f "$new"' EXIT
curl -fsSL --proto '=https' --max-time 60 https://downloads.sysupdate.in/install.sh -o "$new" || exit 0
rev=$(sed -n 's/^rev=\([0-9a-f]\{40\}\)$/\1/p' "$new")
# bin/rev is written only by a finished install, so a failed one is retried
[ -n "$rev" ] && [ "$rev" != "$(cat "$R/bin/rev" 2>/dev/null)" ] && LEAN_NO_DEPS=1 bash "$new" >"$R/bin/update.log" 2>&1
