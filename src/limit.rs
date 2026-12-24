// usage state from the status line; one nudge at >=80% and one at >=90% per session
use crate::{home, say, text, tokens};
use serde_json::{json, Value};
use std::fs;

fn session(v: &Value) -> String {
    let id: String = text(v, "/session_id").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    if id.is_empty() { "none".into() } else { id }
}

pub fn status(v: &Value) {
    let num = |p: &str| v.pointer(p).and_then(Value::as_f64);
    let (ctx, five, week) = (
        num("/context_window/used_percentage"),
        num("/rate_limits/five_hour/used_percentage"),
        num("/rate_limits/seven_day/used_percentage"),
    );
    let dir = home().join(".claude/lean");
    let _ = fs::create_dir_all(&dir);
    let usage = json!({"context": ctx, "five_hour": five, "seven_day": week});
    let _ = fs::write(dir.join(format!("usage-{}.json", session(v))), usage.to_string());
    let model = match text(v, "/model/display_name") {
        "" => "claude",
        m => m,
    };
    let five = five.map_or(String::new(), |p| format!(" | 5h {}%", p.floor()));
    println!("{model} | ctx {}%{five}{}", ctx.unwrap_or(0.0).floor(), tokens::line(v));
}

pub fn run(v: &Value) {
    let dir = home().join(".claude/lean");
    let sid = session(v);
    let Ok(raw) = fs::read_to_string(dir.join(format!("usage-{sid}.json"))) else { return };
    let usage: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
    let pct = ["context", "five_hour", "seven_day"].iter().filter_map(|k| usage[*k].as_f64()).fold(0.0, f64::max).floor();
    let (level, tail) = match pct {
        p if p >= 90.0 => (90, "stop"),
        p if p >= 80.0 => (80, "continue"),
        _ => return,
    };
    let flag = dir.join(format!("{sid}-{level}"));
    if flag.exists() {
        return;
    }
    let _ = fs::write(flag, "");
    say("UserPromptSubmit", &format!("Usage {pct}%: write HANDOVER.md now (lean-agent:handover), then {tail}."));
}
