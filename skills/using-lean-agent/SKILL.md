---
name: using-lean-agent
description: Use at task start to pick only the plugin or skill the task needs
---
## Auto picker
Classify the task once, say `using: X` in one line, load only that. No match: load nothing.
A skill the user names, or that project instructions require, still applies.

| Task | Pick (only if installed) |
|---|---|
| bug, failing test | superpowers:systematic-debugging |
| new feature, unclear scope | superpowers:brainstorming |
| library/API question | Context7 |
| web page, browser | claude-in-chrome |
| reel, Instagram | sysupdate-reels, instagram-agent:* |
| SEO | claude-seo:* |
| docx, pdf, xlsx, pptx | matching anthropic-skills:* |
| repeated mistake | lean-agent:learn |
| broken hook/MCP/plugin | lean-agent:doctor |
| missing CLI tool | lean-agent:tools |
| no installed match | lean-agent:doctor step 7 (search, ask before install) |
| usage >=80%, switching agent | lean-agent:handover |
