// knowledge graph in .claude/lean/graph.json, written from hook events (no model)
use crate::{cwd, learn::mask, repo_root, text};
use serde_json::{json, Value};
use std::{fs, io::Write, path::{Path, PathBuf}, process::{self, Command}};

const MAX_EDGES: usize = 500;
const PAIRS: &str = "changes with";

// setup command, undo command; shortcut: fixed list, extend when needed
const SETUPS: [(&str, &str); 4] = [
    ("docker compose up", "docker compose down"),
    ("git worktree add", "git worktree remove"),
    ("kind create cluster", "kind delete cluster"),
    ("minikube start", "minikube delete"),
];

// subject, relation, object, times seen
type Edge = (String, String, String, u64);

pub fn dir(root: &Path) -> PathBuf {
    let dir = root.join(".claude/lean");
    let _ = fs::create_dir_all(&dir);
    let ignore = dir.join(".gitignore");
    let mut old = fs::read_to_string(&ignore).unwrap_or_default();
    let missing: Vec<&str> = ["fails.tsv", "scope.json", "memory.json", "graph.md", "graph.json", "session-*.tsv", "tokens.jsonl"]
        .into_iter()
        .filter(|w| !old.lines().any(|l| l == *w))
        .collect();
    if !missing.is_empty() {
        if !old.is_empty() && !old.ends_with('\n') {
            old.push('\n');
        }
        let _ = fs::write(ignore, old + &missing.join("\n") + "\n");
    }
    dir
}

// None: graph.json exists but is unreadable, so leave it alone
fn load(root: &Path) -> Option<Vec<Edge>> {
    let base = root.join(".claude/lean");
    let Ok(raw) = fs::read_to_string(base.join("graph.json")) else {
        // first run: take over the edges of the old graph.md
        let md = fs::read_to_string(base.join("graph.md")).unwrap_or_default();
        let edge = |l: &str| {
            let mut p = l.strip_prefix("- ")?.splitn(3, " -> ");
            Some((p.next()?.to_string(), p.next()?.to_string(), p.next()?.to_string(), 1))
        };
        return Some(md.lines().filter_map(edge).collect());
    };
    let v: Value = serde_json::from_str(&raw).ok()?;
    let name = |list: &str, i: &Value| v[list][i.as_u64()? as usize].as_str().map(String::from);
    let edge = |e: &Value| Some((name("nodes", &e[0])?, name("rels", &e[1])?, name("nodes", &e[2])?, e[3].as_u64()?));
    Some(v["edges"].as_array()?.iter().filter_map(edge).collect())
}

fn index(list: &mut Vec<String>, name: &str) -> usize {
    list.iter().position(|n| n == name).unwrap_or_else(|| {
        list.push(name.into());
        list.len() - 1
    })
}

// indexes are rebuilt on every write, so removed edges leave no orphan nodes
fn encode(edges: &[Edge]) -> Value {
    let (mut nodes, mut rels) = (Vec::new(), Vec::new());
    let rows: Vec<Value> = edges
        .iter()
        .map(|(s, r, o, n)| json!([index(&mut nodes, s), index(&mut rels, r), index(&mut nodes, o), n]))
        .collect();
    json!({"nodes": nodes, "rels": rels, "edges": rows})
}

// shortcut: no lock, two hooks at the same instant can lose one edge; lock the file if that shows up
fn update(root: &Path, change: impl FnOnce(&mut Vec<Edge>)) {
    let file = dir(root).join("graph.json");
    let Some(mut edges) = load(root) else { return };
    let before = edges.clone();
    change(&mut edges);
    if edges == before && file.exists() {
        return;
    }
    while edges.len() > MAX_EDGES {
        let weakest = (0..edges.len()).min_by_key(|&i| edges[i].3).unwrap_or(0);
        edges.remove(weakest);
    }
    let tmp = file.with_extension(format!("tmp{}", process::id()));
    if fs::write(&tmp, encode(&edges).to_string()).is_ok() {
        let _ = fs::rename(tmp, file);
    }
}

// a repeated edge is counted and moved to the newest end
fn bump(edges: &mut Vec<Edge>, s: &str, r: &str, o: &str) {
    let (s, r, o) = (mask(s), mask(r), mask(o));
    if s.is_empty() || r.is_empty() || o.is_empty() {
        return;
    }
    let seen = edges.iter().position(|e| e.0 == s && e.1 == r && e.2 == o).map_or(0, |i| edges.remove(i).3);
    edges.push((s, r, o, seen + 1));
}

pub fn add(root: &Path, s: &str, r: &str, o: &str) {
    update(root, |e| bump(e, s, r, o));
}

fn remove(root: &Path, s: &str, r: &str, o: Option<&str>) {
    let (s, r, o) = (mask(s), mask(r), o.map(mask));
    if root.join(".claude/lean/graph.json").exists() {
        update(root, |e| e.retain(|e| !(e.0 == s && e.1 == r && o.as_ref().map_or(true, |o| &e.2 == o))));
    }
}

pub fn render(root: &Path) -> String {
    let lines: Vec<String> = load(root)
        .unwrap_or_default()
        .iter()
        .filter(|e| e.1 != PAIRS || e.3 > 1)
        .map(|(s, r, o, _)| format!("- {s} -> {r} -> {o}").chars().take(200).collect())
        .collect();
    lines[lines.len().saturating_sub(100)..].join("\n")
}

pub fn cli(args: &[String]) {
    let root = repo_root(&cwd(&Value::Null));
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["add", s, r, o] => add(&root, s, r, o),
        ["rm", s, r] => remove(&root, s, r, None),
        ["rm", s, r, o] => remove(&root, s, r, Some(o)),
        _ => eprintln!("usage: lean graph add S R O | rm S R [O]"),
    }
}

fn session(root: &Path, v: &Value) -> PathBuf {
    let id: String = text(v, "/session_id").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    dir(root).join(format!("session-{id}.tsv"))
}

fn note(file: &Path, row: &[&str]) {
    let clean: Vec<String> = row.iter().map(|f| f.replace(['\t', '\n'], " ")).collect();
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = writeln!(f, "{}", clean.join("\t"));
    }
}

// "cd x && cargo test -q" -> "cargo test": what makes two runs the same command
fn head(cmd: &str) -> String {
    let cmd = cmd.lines().next().unwrap_or("");
    let cmd = match cmd.split_once("&&") {
        Some((first, rest)) if first.trim_start().starts_with("cd ") => rest,
        _ => cmd,
    };
    mask(&cmd.split_whitespace().take(2).collect::<Vec<_>>().join(" "))
}

pub fn failed(root: &Path, v: &Value, cmd: &str, err: &str) {
    note(&session(root, v), &["fail", &head(text(v, "/tool_input/command")), cmd, err]);
}

fn fixed(root: &Path, file: &Path, cmd: &str) {
    let log = fs::read_to_string(file).unwrap_or_default();
    let rows: Vec<Vec<&str>> = log.lines().map(|l| l.split('\t').collect()).collect();
    let key = head(cmd);
    let hit = |r: &Vec<&str>| r.len() == 4 && r[0] == "fail" && r[1] == key;
    let Some(at) = rows.iter().rposition(hit) else { return };
    let (failed_cmd, err) = (rows[at][2], rows[at][3]);
    let mut files: Vec<&str> = rows[at..].iter().filter(|r| r[0] == "edit").filter_map(|r| r.get(1).copied()).collect();
    files.sort();
    files.dedup();
    // a different command that worked: keep it as a rule for every new session, no 2-session wait
    let ok_cmd = mask(cmd.lines().next().unwrap_or(""));
    if !ok_cmd.is_empty() && ok_cmd != failed_cmd {
        let rule = format!("- `{failed_cmd}` failed ({err}); this works: `{ok_cmd}` <!--fix-->");
        let notes = dir(root).join("microskills.md");
        if !fs::read_to_string(&notes).unwrap_or_default().contains(&rule) {
            if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(notes) {
                let _ = writeln!(f, "{rule}");
            }
        }
    }
    update(root, |e| {
        if !ok_cmd.is_empty() && ok_cmd != failed_cmd {
            bump(e, failed_cmd, "works as", &ok_cmd);
        }
        bump(e, failed_cmd, "failed with", err);
        if !files.is_empty() {
            bump(e, err, "fixed by editing", &files[..files.len().min(5)].join(", "));
        }
    });
    let left: String = log.lines().zip(&rows).filter(|(_, r)| !hit(r)).map(|(l, _)| format!("{l}\n")).collect();
    let _ = fs::write(file, left);
}

fn committed(root: &Path, dir: &Path) {
    let out = Command::new("git").arg("-C").arg(dir).args(["show", "--name-only", "--format=%s", "HEAD"]).output();
    let Ok(out) = out else { return };
    let out = String::from_utf8_lossy(&out.stdout);
    let mut lines = out.lines();
    let subject = lines.next().unwrap_or("");
    let files: Vec<&str> = lines.filter(|l| !l.is_empty()).take(10).collect();
    if !subject.is_empty() && !files.is_empty() {
        add(root, &format!("commit \"{subject}\""), "touched", &files.join(", "));
    }
}

// (resource, undo) pairs that one shell command sets up (true) or removes (false)
fn cleanups(cmd: &str) -> Vec<(bool, String, String)> {
    let mut out = Vec::new();
    for seg in cmd.split([';', '&', '|', '\n']) {
        let w: Vec<&str> = seg.split_whitespace().skip_while(|w| *w == "sudo" || w.contains('=')).collect();
        let line = w.join(" ");
        let after = |prefix: &str| line.strip_prefix(prefix).filter(|r| r.is_empty() || r.starts_with(' '));
        if after("docker run").is_some() {
            let name = w.iter().position(|a| *a == "--name").and_then(|i| w.get(i + 1));
            if let Some(name) = name.filter(|_| !w.contains(&"--rm")) {
                out.push((true, format!("container {name}"), format!("docker rm -f {name}")));
            }
        } else if after("docker rm").is_some() {
            let names = w.iter().skip(2).filter(|a| !a.starts_with('-'));
            out.extend(names.map(|n| (false, format!("container {n}"), format!("docker rm -f {n}"))));
        }
        for (setup, undo) in SETUPS {
            if after(setup).is_some() {
                out.push((true, setup.into(), undo.into()));
            } else if after(undo).is_some() {
                out.push((false, setup.into(), undo.into()));
            }
        }
    }
    out
}

fn ran(root: &Path, file: &Path, dir: &Path, cmd: &str) {
    fixed(root, file, cmd);
    if cmd.split([';', '&', '|', '\n']).any(|s| s.trim_start().starts_with("git commit")) {
        committed(root, dir);
    }
    for (up, what, undo) in cleanups(cmd) {
        if up {
            add(root, &what, "needs cleanup", &undo);
        } else {
            remove(root, &what, "needs cleanup", Some(&undo));
        }
    }
}

fn todo(root: &Path, title: &str, status: &str) {
    match status {
        "completed" | "deleted" => remove(root, title, "left", Some("pending")),
        _ => add(root, title, "left", "pending"),
    }
}

// PostToolUse: only successful calls arrive here
pub fn post(v: &Value) {
    let dir = cwd(v);
    let root = repo_root(&dir);
    let file = session(&root, v);
    match text(v, "/tool_name") {
        "Bash" => ran(&root, &file, &dir, text(v, "/tool_input/command")),
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
            let path = [text(v, "/tool_input/file_path"), text(v, "/tool_input/notebook_path")].concat();
            let inside = Path::new(&path).strip_prefix(&root).ok().and_then(Path::to_str);
            if let Some(path) = inside.filter(|p| !p.starts_with(".claude/")) {
                note(&file, &["edit", path]);
            }
        }
        "TodoWrite" => {
            for t in v.pointer("/tool_input/todos").and_then(Value::as_array).into_iter().flatten() {
                todo(&root, text(t, "/content"), text(t, "/status"));
            }
        }
        "TaskCreate" => {
            let title = text(v, "/tool_input/subject");
            note(&file, &["task", text(v, "/tool_response/task/id"), title]);
            todo(&root, title, "pending");
        }
        "TaskUpdate" => {
            let (id, status) = (text(v, "/tool_input/taskId"), text(v, "/tool_input/status"));
            let log = fs::read_to_string(&file).unwrap_or_default();
            let title = log.lines().rev().find_map(|l| l.strip_prefix(&format!("task\t{id}\t")));
            if let Some(title) = title.filter(|_| !status.is_empty()) {
                todo(&root, title, status);
            }
        }
        _ => {}
    }
}

// SessionEnd: files edited together
pub fn end(v: &Value) {
    let root = repo_root(&cwd(v));
    let file = session(&root, v);
    let log = fs::read_to_string(&file).unwrap_or_default();
    let mut files: Vec<&str> = log.lines().filter_map(|l| l.strip_prefix("edit\t")).collect();
    files.sort();
    files.dedup();
    // a sweep over many files says nothing about coupling
    if (2..=8).contains(&files.len()) {
        update(&root, |e| {
            for (i, a) in files.iter().enumerate() {
                for b in &files[i + 1..] {
                    bump(e, a, PAIRS, b);
                }
            }
        });
    }
    let _ = fs::remove_file(file);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_indexes() {
        let mut e = Vec::new();
        bump(&mut e, "a", "uses", "b");
        bump(&mut e, "b", "uses", "c");
        bump(&mut e, "a", "uses", "b");
        assert_eq!(e.len(), 2);
        assert_eq!(e[1].3, 2);
        e.remove(0);
        assert_eq!(encode(&e), json!({"nodes": ["a", "b"], "rels": ["uses"], "edges": [[0, 0, 1, 2]]}));
    }

    #[test]
    fn setups_and_undos() {
        let up = |c: &str| cleanups(c).into_iter().map(|x| (x.0, x.1)).collect::<Vec<_>>();
        assert_eq!(up("sudo docker run -d --name db redis"), [(true, "container db".to_string())]);
        assert_eq!(up("docker rm -f db"), [(false, "container db".to_string())]);
        assert_eq!(up("cd x && docker compose up -d"), [(true, "docker compose up".to_string())]);
        assert!(up("docker run --rm --name t alpine").is_empty());
        assert!(up("echo docker compose up").is_empty());
    }
}
