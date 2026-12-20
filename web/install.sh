#!/usr/bin/env bash
# Lean Agent bootstrap for Linux/macOS. Review before running; no sudo.
set -euo pipefail

repo=https://github.com/rushikeshsakharleofficial/lean-agent.git
rev=c9b3e17c73a0cdf33489374a716d68a1f356195d

die() { printf '%s\n' "$*" >&2; exit 1; }
usage() {
  printf '%s\n' 'Usage: bash install.sh [--replace-te | --uninstall]' \
    'Requires Bash, Git, jq, and an installed Rust/Cargo toolchain.' \
    'Runs the upstream installer, which edits user-level coding-agent settings.'
}
case "${1:-}" in
  --help|-h) usage; exit 0 ;;
  ""|--replace-te|--uninstall) ;;
  *) usage >&2; exit 2 ;;
esac
[[ $# -le 1 ]] || die 'Only one option is supported.'
[[ $EUID -ne 0 ]] || die 'Run as your regular user, not root.'
: "${HOME:?HOME must be set}"
dest="$HOME/.local/share/lean-agent"
case "$dest" in
  *[!a-zA-Z0-9_./-]*) die 'This upstream version requires a home path without spaces or shell metacharacters.' ;;
esac
for dep in git jq; do
  command -v "$dep" >/dev/null || die "Missing dependency: $dep."
done
if [[ "${1:-}" != --uninstall ]]; then
  if ! command -v cargo >/dev/null && [[ ! -x "${CARGO_HOME:-$HOME/.cargo}/bin/cargo" ]]; then
    die 'Install Rust/Cargo from https://rustup.rs/ first; this bootstrap does not install it.'
  fi
fi
[[ ! -L "$dest" ]] || die "Refusing symlink: $dest"
if [[ ! -e "$dest" ]]; then
  [[ "${1:-}" != --uninstall ]] || die "No Lean Agent installation at $dest."
  mkdir -p "$(dirname "$dest")"
  stage=$(mktemp -d "${dest}.stage.XXXXXXXX")
  trap 'rm -rf -- "$stage"' EXIT
  git -C "$stage" init -q
  git -C "$stage" remote add origin "$repo"
  printf 'Fetching Lean Agent...\n'
  git -C "$stage" fetch -q --depth=1 origin "$rev"
  git -C "$stage" -c advice.detachedHead=false checkout --detach -q FETCH_HEAD
  [[ $(git -C "$stage" rev-parse HEAD) == "$rev" ]] || die 'Unexpected source revision.'
  [[ ! -e "$dest" && ! -L "$dest" ]] || die "Installation path already exists: $dest"
  mv "$stage" "$dest"
  trap - EXIT
fi
[[ -d "$dest/.git" && ! -L "$dest/.git" ]] || die "Not a Lean Agent checkout: $dest"
[[ $(git -C "$dest" remote get-url origin) == "$repo" ]] || die "Unexpected origin: $dest"
# the installer chmods files; that is not a user change
[[ -z $(git -C "$dest" -c core.fileMode=false status --porcelain --untracked-files=no) ]] || die 'Existing checkout has tracked changes; refusing to run.'
if [[ $(git -C "$dest" rev-parse HEAD) != "$rev" && "${1:-}" != --uninstall ]]; then
  printf 'Updating Lean Agent...\n'
  git -C "$dest" fetch -q --depth=1 origin "$rev"
  git -C "$dest" -c core.fileMode=false -c advice.detachedHead=false checkout -f --detach -q "$rev"
fi
printf 'Lean Agent source: %s (%s)\n' "$dest" "$rev"
exec bash "$dest/install.sh" "$@"
