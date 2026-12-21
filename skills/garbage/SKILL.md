---
name: garbage
description: Use to clean up temporary test or dead files, or to restore files the session-end cleanup moved
---
Session end already moves junk (new untracked files only) to `.claude/lean/gc/trash/`, kept 7 days.
- Restore: `lean gc restore`
- Turn off: `LEAN_NO_GC=1`
- Manual cleanup: list junk from `git status --porcelain` and unused code with evidence (`rg` shows no caller); ask before removing anything.
