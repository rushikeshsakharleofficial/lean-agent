---
name: doctor
description: Use when hooks, MCP servers, skills or plugins are broken, or to disable ones a project does not need
---
1. Plugins: `jq '.enabledPlugins' ~/.claude/settings.json .claude/settings.json`, plus synced ones under `~/.claude/plugins/synced/*/`.
2. Hooks: for each `hooks/hooks.json`, check the command file exists and `bash -n` passes. Read a hook before running it; run with `echo '{}'` only if it has no side effects.
3. MCP: `claude mcp list | grep -vi connected`.
4. Skills: every `SKILL.md` has `name` and `description`.
5. Report one line each: `name | problem | fix`.
6. Irrelevant to this project: list them, ask, then set `enabledPlugins["x@marketplace"]=false` in the PROJECT `.claude/settings.json` only. Never delete or edit global or synced files.
Coding repo candidates to switch off: instagram-*, ig-*, sysupdate-*, claude-seo, seo-*, remotion, lemo-opuscar, bang-motion, pixelfx, ascii-cinema-video, double-shot-latte.
7. Nothing installed fits or a fix is missing: WebSearch (anthropics/claude-plugins-official, GitHub). Show at most 3 as `name | source | why | stars, updated`. Install only after the user says yes, then record it with lean-agent:learn.
