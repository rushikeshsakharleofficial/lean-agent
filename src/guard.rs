// PreToolUse: secret files, .venv, and short hints for noisy commands
use crate::{cwd, gc, graph, repo_root, say, secret, text};
use serde_json::{json, Value};
use std::{env, fs, path::Path};

const SEPARATORS: [char; 6] = [';', '&', '|', '(', ')', '\n'];

fn deny(reason: &str) {
    println!("{}", json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": reason}}));
}

fn block(path: &str, dir: &Path) {
    secret::example(&dir.join(path));
    let name = path.rsplit('/').next().unwrap_or(path);
    graph::add(&repo_root(dir), name, "do not", "read, use the .example file");
    deny(&format!("Secret file blocked: {name}. Use the .example file (keys only, no values)."));
}

// replace quoted text with Q; `spaced` keeps single quoted words such as ".env"
fn mask_quotes(cmd: &str, spaced: bool) -> String {
    let mut out = String::new();
    let mut rest = cmd;
    while let Some(i) = rest.find(['"', '\'']) {
        let q = rest.as_bytes()[i] as char;
        let Some(len) = rest[i + 1..].find(q) else { break };
        let inner = &rest[i + 1..i + 1 + len];
        out += &rest[..i];
        out += if spaced && !inner.contains(' ') { inner } else { "Q" };
        rest = &rest[i + len + 2..];
    }
    out + rest
}

// words of one command, without leading VAR=x, sudo, time, env
fn words(seg: &str) -> Vec<&str> {
    seg.split_whitespace()
        .skip_while(|w| matches!(*w, "sudo" | "time" | "env") || (w.contains('=') && !w.starts_with('-')))
        .collect()
}

// shortcut: token scan, not a sandbox; a script can still open the file itself
fn secret_in(cmd: &str) -> Option<String> {
    let flat = mask_quotes(cmd, true);
    for (i, _) in flat.match_indices(['<', '>']) {
        let target = flat[i + 1..].trim_start_matches(['<', '>', ' ']);
        let target = target.split([' ', ';', '&', '|', '(', ')', '<', '>']).next().unwrap_or("");
        if secret::sensitive(target) {
            return Some(target.into());
        }
    }
    for seg in flat.split(SEPARATORS) {
        let mut skip = false;
        let plain: Vec<&str> = seg
            .split_whitespace()
            .filter(|w| {
                // drop redirects and their targets, checked above
                let redirect = w.contains(['<', '>']);
                let keep = !redirect && !skip;
                skip = redirect && w.ends_with(['<', '>']);
                keep
            })
            .collect();
        let line = plain.join(" ");
        let w = words(&line);
        match w.first().copied() {
            Some("ls" | "stat" | "test" | "[" | "chmod" | "touch" | "rm" | "mkdir" | "echo" | "printf") => continue,
            Some("find") if !line.contains("-exec") => continue,
            Some("git") if matches!(w.get(1).copied(), Some("status" | "check-ignore" | "rm")) => continue,
            _ => {}
        }
        if let Some(hit) = w.iter().flat_map(|t| t.split(['=', ':'])).find(|t| secret::sensitive(t)) {
            return Some(hit.into());
        }
    }
    None
}

fn venv_error(cmd: &str, has_venv: bool) -> Option<&'static str> {
    let bare = mask_quotes(cmd, false);
    let all: Vec<&str> = bare.split([' ', ';', '&', '|']).filter(|w| !w.is_empty()).collect();
    if all.windows(2).any(|w| matches!(w[0], "source" | ".") && w[1].contains("bin/activate")) {
        return None;
    }
    for seg in bare.split(SEPARATORS) {
        let w = words(seg);
        let Some(&tool) = w.first() else { continue };
        if !matches!(tool, "python" | "python3" | "pip" | "pip3") || w.get(1..3) == Some(&["-m", "venv"][..]) {
            continue;
        }
        if has_venv {
            return Some("Project has .venv: use .venv/bin/python or .venv/bin/pip.");
        }
        let pip = tool.starts_with("pip") && w.get(1) == Some(&"install");
        if pip || w.get(1..4) == Some(&["-m", "pip", "install"][..]) {
            return Some("No venv. Run: python3 -m venv .venv && .venv/bin/pip install ...");
        }
    }
    None
}

fn hint(cmd: &str, dir: &Path) -> Option<&'static str> {
    let w: Vec<&str> = cmd.split_whitespace().collect();
    if w.first() == Some(&"find") && w.get(1) == Some(&"/") {
        return Some("Do not scan /: narrow the path and add -maxdepth.");
    }
    if cmd.contains(['|', '>']) {
        return None;
    }
    if let ["cat", file] = w[..] {
        let big = fs::read_to_string(dir.join(file)).is_ok_and(|s| s.lines().count() > 200);
        return big.then_some("Big file: use sed -n 'A,Bp' or rg -n -m 20 PATTERN.");
    }
    let flags = |set: &str| w.iter().skip(1).any(|a| a.starts_with('-') && !a.starts_with("--") && a.contains(|c| set.contains(c)));
    (w.first() == Some(&"grep") && flags("rR") && !flags("lcm")).then_some("Cap grep output: -l, -m N or | head.")
}

pub fn run(v: &Value) {
    gc::created(v);
    let dir = cwd(v);
    let cmd = text(v, "/tool_input/command");
    if text(v, "/tool_name") == "apply_patch" {
        let patch = if cmd.is_empty() { text(v, "/tool_input/input") } else { cmd };
        let markers = ["*** Add File: ", "*** Update File: ", "*** Delete File: ", "*** Move to: "];
        let hit = patch.lines().find_map(|l| markers.iter().find_map(|m| l.strip_prefix(m)).filter(|f| secret::sensitive(f)));
        if let Some(file) = hit {
            block(file, &dir);
        }
        return;
    }
    for key in ["/tool_input/file_path", "/tool_input/notebook_path", "/tool_input/path", "/tool_input/glob"] {
        let file = text(v, key);
        if secret::sensitive(file) {
            return block(file, &dir);
        }
    }
    if cmd.is_empty() {
        return;
    }
    if let Some(file) = secret_in(cmd) {
        return block(&file, &dir);
    }
    if env::var_os("VIRTUAL_ENV").map_or(true, |e| e.is_empty()) {
        let has_venv = dir.join(".venv").is_dir() || repo_root(&dir).join(".venv").is_dir();
        if let Some(reason) = venv_error(cmd, has_venv) {
            let head: Vec<&str> = cmd.split_whitespace().take(2).collect();
            graph::add(&repo_root(&dir), &head.join(" "), "do not", reason);
            return deny(reason);
        }
    }
    if let Some(h) = hint(cmd, &dir) {
        say("PreToolUse", h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_in_commands() {
        for c in ["cat .env", "cat '.env'", "echo A=1 >>.env", "x < .env", "git show HEAD:.env", "find . -name .env -exec cat {} ;"] {
            assert!(secret_in(c).is_some(), "{c}");
        }
        for c in ["ls .env", "git status", "echo .env >> .gitignore", "git commit -m \"ignore .env files\"", "cat .env.example"] {
            assert!(secret_in(c).is_none(), "{c}");
        }
    }

    #[test]
    fn venv() {
        assert!(venv_error("FOO=1 sudo pip install x", false).is_some());
        assert!(venv_error("cd a && python3 b.py", true).is_some());
        assert!(venv_error("python3 -m venv .venv", true).is_none());
        assert!(venv_error(". .venv/bin/activate && python b.py", true).is_none());
        assert!(venv_error("git commit -m \"x; pip install y\"", false).is_none());
    }
}
