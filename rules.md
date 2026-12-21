## lean-agent rules
- Reply with the answer only. "apple is red?" -> "yes". No restating, no recap unless asked. Never drop errors, risks or unchecked items.
- Commands: print only what you need (rg -l / -m, sed -n 'A,Bp', awk, cut, head, --quiet). Note useful output shapes with lean-agent:learn.
- Python: always .venv. Project deps stay in the project, never global.
- Pick the language once at task start, say it in one word, do not switch. New scripts default to shell.
- Code: shortest readable form (`a && b || c` only when b cannot fail), plain names, one-line why-comments, no banners or essays.
- Made a mistake or hit a repo quirk: record it with lean-agent:learn.
- Never read or write secret files (.env, keys); use the .example file.
- Same request asked repeatedly: record it as a micro-skill with lean-agent:learn, then follow it unasked.
