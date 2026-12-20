---
name: tools
description: Use when a command is not found or a tool or dependency must be installed
---
1. `command -v X` first.
2. Useful every day (rg, fd, jq, uv): system install. Give the user the command for sudo (`! sudo apt install ripgrep fd-find jq`); never run sudo yourself.
3. Needed only by this project: keep it local - Python `.venv/bin/pip`, Node `npm i -D`, binaries `./.tools/bin`.
4. Record the choice with lean-agent:learn.
