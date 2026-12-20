// keep secret files out of the context
use std::{fs, path::Path};

pub fn sensitive(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or("").to_lowercase();
    if [".example", ".sample", ".template", ".dist", ".pub"].iter().any(|s| name.ends_with(s)) {
        return false;
    }
    if ["/.ssh/", "/.aws/"].iter().any(|d| path.contains(d)) || path.starts_with(".ssh/") || path.starts_with(".aws/") {
        return true;
    }
    let env = name.strip_prefix(".env").is_some_and(|r| r.is_empty() || r.starts_with(['.', '*', '?']));
    let ext = [".pem", ".key", ".p12", ".pfx", ".tfvars"].iter().any(|s| name.ends_with(s));
    let typed = |stem: &str, exts: &[&str]| name.strip_prefix(stem).is_some_and(|r| exts.contains(&r));
    env || ext
        || name.starts_with("id_rsa")
        || name.starts_with("id_ed25519")
        || matches!(name.as_str(), ".npmrc" | ".pypirc" | "credentials")
        || typed("credentials.", &["json", "yml", "yaml", "toml", "ini"])
        || typed("secrets.", &["json", "yml", "yaml", "toml", "ini", "env", "txt"])
}

fn ident(s: &str) -> bool {
    !s.is_empty() && !s.starts_with(|c: char| c.is_ascii_digit()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

// keys only, never values; lines inside a multi-line quoted value are skipped
pub fn keys_only(src: &str) -> String {
    let (mut out, mut open) = (String::new(), None);
    for line in src.lines() {
        if let Some(q) = open {
            if line.contains(q) {
                open = None;
            }
            continue;
        }
        let Some((left, value)) = line.split_once('=') else { continue };
        let left = left.trim();
        let key = left.strip_prefix("export ").map_or(left, str::trim);
        if !ident(key) {
            continue;
        }
        let value = value.trim_start();
        if let Some(q) = value.chars().next().filter(|c| matches!(c, '"' | '\'')) {
            if !value[1..].contains(q) {
                open = Some(q);
            }
        }
        out += &format!("{key}=\n");
    }
    out
}

pub fn example(file: &Path) {
    let Some(name) = file.file_name().and_then(|n| n.to_str()) else { return };
    if !file.is_file() {
        return;
    }
    let env = name.starts_with(".env");
    let out = file.with_file_name(if env { ".env.example".into() } else { format!("{name}.example") });
    if out.exists() {
        return;
    }
    let body = match fs::read_to_string(file) {
        Ok(src) if env || name.ends_with(".tfvars") => keys_only(&src),
        _ => format!("# redacted sample of {name}: add field names, no values\n"),
    };
    let _ = fs::write(out, body);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matcher() {
        for p in [".env", "a/.env.local", ".env*", "x/key.pem", "/h/.ssh/config", "secrets.yaml", "credentials", ".npmrc"] {
            assert!(sensitive(p), "{p}");
        }
        for p in [".env.example", "id_rsa.pub", "src/secrets.rs", "credentials.py", ".envrc", "environment.ts"] {
            assert!(!sensitive(p), "{p}");
        }
    }

    #[test]
    fn example_never_holds_values() {
        let src = "A=s3cret\nexport B_2 = \"x\nQkFTRTY0=\n\"\n# C=1\n9X=no\nD='ok'\n";
        assert_eq!(keys_only(src), "A=\nB_2=\nD=\n");
    }
}
