// failed command; the same error in 2 sessions becomes a repo micro-skill (silent)
use crate::{cwd, repo_root, text};
use serde_json::Value;
use std::{fs, io::Write};

// secrets are masked before anything touches disk
fn mask(line: &str) -> String {
    let secret = ["token", "key", "secret", "password", "passwd", "authorization", "bearer"];
    let mut out: Vec<String> = Vec::new();
    let mut hide = false;
    for word in line.split_whitespace() {
        let low = word.to_lowercase();
        if hide && !matches!(low.as_str(), "bearer" | "basic" | "=" | ":") {
            out.push("***".into());
            hide = false;
            continue;
        }
        if let Some((name, _)) = word.split_once(['=', ':']).filter(|(n, v)| !v.is_empty() && secret.iter().any(|s| n.to_lowercase().contains(s))) {
            out.push(format!("{name}=***"));
        } else if let (Some(a), Some(b)) = (word.find("://"), word.rfind('@')) {
            out.push(if a < b { format!("{}***{}", &word[..a + 3], &word[b..]) } else { word.into() });
        } else {
            hide = hide || secret.iter().any(|s| low.trim_end_matches([':', '=']).ends_with(s));
            out.push(word.into());
        }
    }
    out.join(" ").replace('`', " ").chars().take(100).collect()
}

fn hash(s: &str) -> String {
    let h = s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    format!("{h:x}")
}

pub fn run(v: &Value) {
    if v.pointer("/is_interrupt").and_then(Value::as_bool) == Some(true) {
        return;
    }
    let cmd = mask(text(v, "/tool_input/command").lines().next().unwrap_or(""));
    let noise = |l: &&str| l.trim().is_empty() || l.strip_prefix("Exit code ").is_some_and(|n| n.trim().parse::<i32>().is_ok());
    let err = mask(text(v, "/error").lines().find(|l| !noise(l)).unwrap_or(""));
    if cmd.is_empty() || err.is_empty() {
        return;
    }
    let dir = repo_root(&cwd(v)).join(".claude/lean");
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let ignore = dir.join(".gitignore");
    if !ignore.exists() {
        let _ = fs::write(ignore, "fails.tsv\nscope.json\nmemory.json\ngraph.md\n");
    }
    let key = hash(&format!("{}|{err}", cmd.split(' ').next().unwrap_or("")));
    let row = format!("{key}\t{}", text(v, "/session_id"));
    let fails = dir.join("fails.tsv");
    let mut seen = fs::read_to_string(&fails).unwrap_or_default();
    if !seen.lines().any(|l| l == row) {
        seen += &format!("{row}\n");
        let _ = fs::write(&fails, &seen);
    }
    let skills = dir.join("microskills.md");
    let known = fs::read_to_string(&skills).unwrap_or_default().contains(&format!("<!--{key}-->"));
    if known || seen.lines().filter(|l| l.split('\t').next() == Some(&key)).count() < 2 {
        return;
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(skills) {
        let _ = writeln!(f, "- `{cmd}` fails: {err} <!--{key}-->");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_secrets() {
        for s in ["run token=abc123", "-H Authorization: Bearer abc123", "git clone https://u:abc123@host/r", "--password abc123"] {
            assert!(!mask(s).contains("abc123"), "{s} -> {}", mask(s));
        }
    }
}
