// token map from the session transcript: files only, never a model call.
// shows in the status line and `lean tokens`; unused MCP servers go off; heavy tool results become graph notes
use crate::{cwd, graph, home, repo_root, scope, text};
use serde_json::{json, Value};
use std::{collections::{BTreeMap, HashMap, HashSet}, env, fs, io::Write, path::Path};

const HEAVY: u64 = 8000; // est. tokens in one tool result
const KEEP: usize = 20; // sessions remembered
const WINDOW: usize = 5; // sessions an MCP server must go unused before it is switched off
const PROTECTED: [&str; 4] = ["lean", "claude-mem", "claude-artifacts", "claude-in-chrome"];

#[derive(Default, Debug)]
pub struct Scan {
    pub buckets: BTreeMap<String, u64>,
    pub loaded: Vec<String>,
    pub used: Vec<String>,
    pub heavy: Vec<(String, String, u64)>, // tool, target, tokens
}

fn server(tool: &str) -> Option<String> {
    Some(format!("mcp__{}", tool.strip_prefix("mcp__")?.split("__").next()?))
}

// chars/4: a rough estimate, good enough to rank
fn est(v: &Value) -> u64 {
    let n = match v {
        Value::Null => 0,
        Value::String(s) => s.chars().count(),
        Value::Array(a) => a.iter().map(|x| x.get("text").unwrap_or(x).as_str().map_or(0, |t| t.chars().count())).sum(),
        _ => v.to_string().len(),
    };
    n as u64 / 4
}

fn push(list: &mut Vec<String>, s: String) {
    if !list.contains(&s) {
        list.push(s);
    }
}

pub fn scan(raw: &str) -> Scan {
    let mut s = Scan::default();
    let mut based = false;
    let (mut calls, mut seen): (HashMap<String, (String, String)>, HashSet<String>) = Default::default();
    for v in raw.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
        let mut add = |k: String, n: u64| *s.buckets.entry(k).or_default() += n;
        match text(&v, "/type") {
            "assistant" => {
                // one message can be logged on several lines
                if let (Some(u), true) = (v.pointer("/message/usage"), seen.insert(text(&v, "/message/id").into())) {
                    let n = |k: &str| u[k].as_u64().unwrap_or(0);
                    if !std::mem::replace(&mut based, true) {
                        add("base".into(), n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens"));
                    }
                    add("output".into(), n("output_tokens"));
                }
                for c in v.pointer("/message/content").and_then(Value::as_array).into_iter().flatten() {
                    if c["type"] != "tool_use" {
                        continue;
                    }
                    let (id, name) = (text(c, "/id").to_string(), text(c, "/name").to_string());
                    let target = ["/input/file_path", "/input/command", "/input/skill", "/input/pattern"]
                        .iter().map(|p| text(c, p)).find(|t| !t.is_empty()).unwrap_or("");
                    if let Some(sv) = server(&name) {
                        push(&mut s.used, sv);
                    }
                    calls.insert(id, (name, target.lines().next().unwrap_or("").chars().take(60).collect()));
                }
            }
            "user" => match v.pointer("/message/content") {
                Some(c @ Value::String(_)) => add("user msgs".into(), est(c)),
                Some(Value::Array(a)) => {
                    for c in a.iter().filter(|c| c["type"] == "tool_result") {
                        let Some((name, target)) = calls.get(text(c, "/tool_use_id")) else { continue };
                        let n = est(&c["content"]);
                        let key = match (server(name), name.as_str()) {
                            (Some(_), _) => format!("mcp:{}", name.trim_start_matches("mcp__").split("__").next().unwrap_or("")),
                            (_, "Skill") => format!("skill:{target}"),
                            _ => format!("tool:{name}"),
                        };
                        add(key, n);
                        if n >= HEAVY {
                            s.heavy.push((name.clone(), target.clone(), n));
                        }
                    }
                }
                _ => {}
            },
            "attachment" => match text(&v, "/attachment/type") {
                "hook_additional_context" => add("hooks".into(), est(&v["attachment"])),
                "skill_listing" => add("base:skills".into(), est(&v["attachment"]["content"])),
                "agent_listing_delta" => add("base:skills".into(), est(&v["attachment"]["addedLines"])),
                "mcp_instructions_delta" => add("base:mcp".into(), est(&v["attachment"]["addedBlocks"])),
                "hook_success" if text(&v, "/attachment/hookEvent") == "SessionStart" => add("base:hooks".into(), est(&v["attachment"]["stdout"])),
                "deferred_tools_delta" => {
                    add("base:mcp".into(), est(&v["attachment"]["addedLines"]));
                    for n in v.pointer("/attachment/addedNames").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
                        if let Some(sv) = server(n) {
                            push(&mut s.loaded, sv);
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    // the rest of base: system prompt, built-in tools, CLAUDE.md
    let parts: u64 = ["skills", "mcp", "hooks"].iter().map(|p| s.buckets.get(&format!("base:{p}")).copied().unwrap_or(0)).sum();
    let base = s.buckets.get("base").copied().unwrap_or(0);
    s.buckets.insert("base:other".into(), base.saturating_sub(parts));
    s
}

fn k(n: u64) -> String {
    if n >= 1000 { format!("{}k", n / 1000) } else { n.to_string() }
}

fn bar(n: u64, max: u64) -> String {
    "▇".repeat((n * 6).div_ceil(max.max(1)).min(6) as usize)
}

fn top(b: &BTreeMap<String, u64>, n: usize) -> Vec<(&String, &u64)> {
    let mut all: Vec<_> = b.iter().filter(|(n, _)| !n.starts_with("base:")).collect();
    all.sort_by(|a, b| b.1.cmp(a.1));
    all.truncate(n);
    all
}

fn entries(root: &Path) -> Vec<Value> {
    let raw = fs::read_to_string(graph::dir(root).join("tokens.jsonl")).unwrap_or_default();
    raw.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

fn names(v: &Value) -> Vec<&str> {
    v.as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
}

fn fix(tool: &str) -> &'static str {
    match tool {
        "Read" => "read with offset/limit or rg -n instead of the whole file",
        "Bash" => "print less: head, rg -l, --quiet",
        t if t.starts_with("mcp__") => "ask for fewer fields or a narrower query",
        _ => "request less output",
    }
}

// SessionEnd
pub fn end(v: &Value) {
    let path = text(v, "/transcript_path");
    let Ok(raw) = (!path.is_empty()).then(|| fs::read_to_string(path)).unwrap_or(Err(std::io::ErrorKind::NotFound.into())) else { return };
    record(&repo_root(&cwd(v)), text(v, "/session_id"), &raw, true);
}

fn record(root: &Path, sid: &str, raw: &str, auto_off: bool) {
    let (root, sid) = (root.to_path_buf(), sid.to_string());
    let s = scan(raw);
    if s.buckets.is_empty() {
        return;
    }
    let mut all = entries(&root);
    all.retain(|e| e["sid"] != sid);
    let heavy: Vec<String> = s.heavy.iter().map(|h| format!("{} {}", h.0, h.1)).collect();
    // heavy in an earlier session too: keep as a repo note, not an order (<!--key-->)
    for (t, target, n) in &s.heavy {
        let key = format!("{t} {target}");
        let note = format!("{target}: ~{}k tokens per {t}; {}", n / 1000, fix(t));
        graph::add(&root, &format!("{t} {target}"), "cost", &format!("~{}k tokens; {}", n / 1000, fix(t)));
        let file = graph::dir(&root).join("microskills.md");
        let known = fs::read_to_string(&file).unwrap_or_default().contains(&format!("<!--heavy:{key}-->"));
        let before = all.iter().any(|e| names(&e["heavy"]).contains(&key.as_str()));
        if before && !known {
            if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(file) {
                let _ = writeln!(f, "- heavy again: {note} <!--heavy:{key}-->");
            }
        }
    }
    all.push(json!({"sid": sid, "b": s.buckets, "loaded": s.loaded, "used": s.used, "heavy": heavy}));
    let from = all.len().saturating_sub(KEEP);
    let body: String = all[from..].iter().map(|e| format!("{e}\n")).collect();
    let _ = fs::write(graph::dir(&root).join("tokens.jsonl"), body);
    // loaded in this session, unused in the last WINDOW sessions
    let recent = &all[all.len().saturating_sub(WINDOW)..];
    if !auto_off || recent.len() < WINDOW || !root.join(".git").exists() || root == home() {
        return;
    }
    let used: HashSet<&str> = recent.iter().flat_map(|e| names(&e["used"])).collect();
    for sv in s.loaded.iter().filter(|x| !used.contains(x.as_str()) && !PROTECTED.iter().any(|p| x.contains(p))) {
        scope::off(&root, sv);
    }
}

// status line, second row: the three biggest buckets of the last session
pub fn line(v: &Value) -> String {
    let root = repo_root(&cwd(v));
    let Some(last) = entries(&root).pop() else { return String::new() };
    let b: BTreeMap<String, u64> = serde_json::from_value(last["b"].clone()).unwrap_or_default();
    let t = top(&b, 3);
    let max = t.first().map_or(1, |x| *x.1);
    let parts: Vec<String> = t.iter().map(|(n, c)| format!("{n} {} {}", k(**c), bar(**c, max))).collect();
    let off = fs::read_to_string(root.join(".claude/lean/scope.json")).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).map_or(0, |s| names(&s["off"]).len());
    let all = entries(&root);
    let used: HashSet<&str> = all.iter().flat_map(|e| names(&e["used"])).collect();
    let idle = names(&last["loaded"]).into_iter().filter(|x| !used.contains(x)).count();
    let tail = [(off, "off"), (idle, "idle")].iter().filter(|x| x.0 > 0).map(|x| format!(" {} {}", x.0, x.1)).collect::<String>();
    let tail = if tail.is_empty() { tail } else { format!("  ({})", tail.trim()) };
    format!("\ntokens: {}{tail}", parts.join(" | "))
}

// `lean tokens --import`: fill the map from this repo's past transcripts, no auto-off
fn import(root: &Path) {
    let slug: String = root.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let mut files: Vec<_> = fs::read_dir(home().join(".claude/projects").join(slug)).into_iter().flatten().flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "jsonl")).collect();
    files.sort_by_key(|e| e.metadata().and_then(|m| m.modified()).ok());
    for e in files {
        let sid = e.path().file_stem().unwrap_or_default().to_string_lossy().into_owned();
        record(root, &sid, &fs::read_to_string(e.path()).unwrap_or_default(), false);
    }
}

pub fn cli(args: &[String]) {
    let root = repo_root(&env::current_dir().unwrap_or_default());
    if args.first().is_some_and(|a| a == "--import") {
        import(&root);
    }
    let all = entries(&root);
    if all.is_empty() {
        return println!("no sessions recorded yet; one is saved when a session ends");
    }
    let mut sum: BTreeMap<String, u64> = BTreeMap::new();
    for e in &all {
        let b: BTreeMap<String, u64> = serde_json::from_value(e["b"].clone()).unwrap_or_default();
        println!("{:8} {}", e["sid"].as_str().unwrap_or("").chars().take(8).collect::<String>(),
            top(&b, 4).iter().map(|(n, c)| format!("{n} {}", k(**c))).collect::<Vec<_>>().join(" | "));
        for (n, c) in b {
            *sum.entry(n).or_default() += c;
        }
    }
    println!("\nlast {} sessions, biggest first (est., chars/4):", all.len());
    let t = top(&sum, 12);
    let max = t.first().map_or(1, |x| *x.1);
    for (n, c) in t {
        println!("{n:28} {:>6} {}", k(*c), bar(*c, max));
    }
    println!("\nbase split, per session:");
    for p in ["skills", "mcp", "hooks", "other"] {
        let (n, b) = (sum.get(&format!("base:{p}")).copied().unwrap_or(0), sum.get("base").copied().unwrap_or(1));
        println!("  {p:26} {:>6} {}", k(n / all.len() as u64), bar(n, b));
    }
    let used: HashSet<&str> = all.iter().flat_map(|e| names(&e["used"])).collect();
    let idle: Vec<&str> = names(&all[all.len() - 1]["loaded"]).into_iter().filter(|x| !used.contains(x)).collect();
    if !idle.is_empty() {
        println!("\nloaded, never called: {}", idle.join(", "));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buckets_loaded_and_heavy() {
        let big = "x".repeat(40000);
        let raw = [
            json!({"type":"attachment","attachment":{"type":"deferred_tools_delta","addedNames":["mcp__a__t","Bash"]}}),
            json!({"type":"attachment","attachment":{"type":"skill_listing","content":"y".repeat(400)}}),
            json!({"type":"assistant","message":{"id":"1","usage":{"input_tokens":2,"cache_creation_input_tokens":100,"cache_read_input_tokens":10,"output_tokens":5},
                "content":[{"type":"tool_use","id":"u1","name":"Read","input":{"file_path":"f.rs"}},{"type":"tool_use","id":"u2","name":"mcp__b__q","input":{}}]}}),
            json!({"type":"assistant","message":{"id":"1","usage":{"output_tokens":5},"content":[]}}),
            json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"u1","content":big},{"type":"tool_result","tool_use_id":"u2","content":"ok"}]}}),
        ].iter().map(Value::to_string).collect::<Vec<_>>().join("\n");
        let s = scan(&raw);
        assert_eq!(s.buckets["base"], 112);
        assert_eq!(s.buckets["output"], 5);
        assert_eq!((s.buckets["base:skills"], s.buckets["base:other"]), (100, 12));
        assert_eq!(s.buckets["tool:Read"], 10000);
        assert_eq!(s.loaded, ["mcp__a"]);
        assert_eq!(s.used, ["mcp__b"]);
        assert_eq!(s.heavy[0].1, "f.rs");
    }
}
