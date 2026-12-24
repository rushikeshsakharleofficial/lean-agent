// switch off content plugins and connectors a code repo does not need
use crate::{home, plugin_root, repo_root};
use serde_json::{json, Value};
use std::{env, fs, path::Path};

fn load(p: &Path, empty: Value) -> Option<Value> {
    match fs::read_to_string(p) {
        Ok(s) if !s.trim().is_empty() => serde_json::from_str(&s).ok().filter(Value::is_object),
        _ => Some(empty),
    }
}

fn save(p: &Path, v: &Value) {
    if let Ok(s) = serde_json::to_string_pretty(v) {
        let _ = fs::write(p, s + "\n");
    }
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

fn add(list: &mut Value, item: &str) {
    let mut all = strings(list);
    if !all.iter().any(|x| x == item) {
        all.push(item.into());
    }
    *list = json!(all);
}

fn remove(list: &mut Value, item: &str) {
    if let Some(a) = list.as_array_mut() {
        a.retain(|x| x.as_str() != Some(item));
    }
}

pub fn cli(args: &[String]) {
    let here = repo_root(&env::current_dir().unwrap_or_default());
    match args {
        [flag, name] if flag == "--enable" => enable(&here, name),
        [dir] => apply(Path::new(dir)),
        _ => apply(&here),
    }
}

fn enable(root: &Path, name: &str) {
    let settings = root.join(".claude/settings.local.json");
    let state = root.join(".claude/lean/scope.json");
    let Some(mut s) = load(&state, json!({"off": [], "keep": []})) else { return };
    if let Some(mut f) = load(&settings, json!({})) {
        if let Some(p) = f.get_mut("enabledPlugins").and_then(Value::as_object_mut) {
            p.remove(&format!("{name}@synced"));
        }
        if let Some(deny) = f.pointer_mut("/permissions/deny") {
            remove(deny, name);
        }
        save(&settings, &f);
    }
    remove(&mut s["off"], name);
    add(&mut s["keep"], name);
    let _ = fs::create_dir_all(root.join(".claude/lean"));
    save(&state, &s);
    println!("{name} on from next session");
}

// switch one connector off for this repo (token map found it unused); `--enable` undoes it
pub fn off(root: &Path, name: &str) {
    let (settings, state) = (root.join(".claude/settings.local.json"), root.join(".claude/lean/scope.json"));
    let (Some(mut f), Some(mut s)) = (load(&settings, json!({})), load(&state, json!({"off": [], "keep": []}))) else { return };
    if strings(&s["keep"]).iter().any(|k| k == name) {
        return;
    }
    if !f["permissions"].is_object() {
        f["permissions"] = json!({});
    }
    add(&mut f["permissions"]["deny"], name);
    add(&mut s["off"], name);
    let _ = fs::create_dir_all(root.join(".claude/lean"));
    save(&settings, &f);
    save(&state, &s);
}

fn synced(name: &str) -> bool {
    let dirs = fs::read_dir(home().join(".claude/plugins/synced"));
    dirs.is_ok_and(|d| d.flatten().any(|e| e.path().join(name).exists()))
}

fn unneeded(root: &Path) -> (Vec<&'static str>, Vec<&'static str>) {
    let mut names: Vec<String> = fs::read_dir(root).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    let code = ["Cargo.toml", "package.json", "pyproject.toml", "requirements.txt", "go.mod", "pom.xml", "Makefile"];
    // only act on a repo that is clearly code
    if !names.iter().any(|n| code.contains(&n.as_str()) || n.ends_with(".sh")) {
        return Default::default();
    }
    names.push(root.file_name().unwrap_or_default().to_string_lossy().into_owned());
    names.push(fs::read_to_string(root.join("package.json")).unwrap_or_default());
    let sig = names.join(" ").to_lowercase();
    let want = |words: &[&str]| words.iter().any(|w| sig.contains(w));
    let (mut plugins, mut connectors) = (vec!["double-shot-latte"], vec![]);
    if !want(&["insta", "reel", "sysupdate"]) {
        plugins.extend(["sysupdate-reels", "sysupdate-reach-playbook", "sysupdate-voice", "my-insta-skill", "instagram-agent", "ig-caption", "ig-profile-optimizer"]);
    }
    if !want(&["seo", "blog", ".mdx"]) {
        plugins.extend(["claude-seo", "seo-cockpit", "claude-blog-assistant"]);
    }
    if !want(&["video", "remotion", "insta", "reel", "motion"]) {
        plugins.extend(["remotion", "lemo-opuscar", "bang-motion", "pixelfx", "ascii-cinema-video", "gemini-audio-studio"]);
        connectors.extend(["mcp__claude_ai_Canva", "mcp__claude_ai_ElevenLabs", "mcp__claude_ai_Unsplash"]);
    }
    (plugins, connectors)
}

pub fn apply(root: &Path) {
    if root == home() || !root.join(".git").exists() {
        return;
    }
    let (plugins, connectors) = unneeded(root);
    let dir = root.join(".claude/lean");
    let settings = root.join(".claude/settings.local.json");
    let state = dir.join("scope.json");
    // unreadable files are left alone, never overwritten
    let (Some(mut f), Some(mut s)) = (load(&settings, json!({})), load(&state, json!({"off": [], "keep": []}))) else { return };
    let before = (f.clone(), s.clone());
    // no Co-Authored-By or PR byline; the user's own setting wins
    if f.get("attribution").is_none() && f.get("includeCoAuthoredBy").is_none() {
        f["attribution"] = json!({"commit": "", "pr": ""});
    }
    let keep = strings(&s["keep"]);
    let kept = |n: &str| keep.iter().any(|k| k == n);
    for p in plugins.into_iter().filter(|p| !kept(p) && synced(p)) {
        let id = format!("{p}@synced");
        if !f["enabledPlugins"].is_object() {
            f["enabledPlugins"] = json!({});
        }
        // an existing user choice for this key wins
        if f["enabledPlugins"].get(&id).is_none() {
            f["enabledPlugins"][id] = json!(false);
            add(&mut s["off"], p);
        }
    }
    for c in connectors.into_iter().filter(|c| !kept(c)) {
        if !f["permissions"].is_object() {
            f["permissions"] = json!({});
        }
        add(&mut f["permissions"]["deny"], c);
        add(&mut s["off"], c);
    }
    if (&f, &s) != (&before.0, &before.1) {
        let _ = fs::create_dir_all(root.join(".claude"));
        save(&settings, &f);
        if s != before.1 {
            let _ = fs::create_dir_all(&dir);
            save(&state, &s);
            let _ = fs::write(dir.join(".gitignore"), "scope.json\nfails.tsv\n");
        }
        let exclude = root.join(".git/info/exclude");
        let text = fs::read_to_string(&exclude).unwrap_or_default();
        if exclude.parent().is_some_and(Path::is_dir) && !text.contains(".claude/settings.local.json") {
            let _ = fs::write(exclude, format!("{text}.claude/settings.local.json\n"));
        }
    }
    let off = strings(&s["off"]);
    if !off.is_empty() {
        let bin = plugin_root().join("bin/lean");
        println!("Off in this repo: {}. Need one: {} scope --enable NAME", off.join(","), bin.display());
    }
}
