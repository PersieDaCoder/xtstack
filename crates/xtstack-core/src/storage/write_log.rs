use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::sync::Mutex;

use serde_json::Value;

const AUDIT_LIMIT: u64 = 5 * 1024 * 1024;

pub fn record_audit(path: &Path, value: &Value) -> Result<(), String> {
    add_line(path, value)
}

pub(crate) fn add_line(path: &Path, value: &Value) -> Result<(), String> {
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let failed = |error: std::io::Error| format!("cannot write {}: {}", path.display(), error.kind());
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(failed)?;
    }
    if fs::metadata(path).is_ok_and(|m| m.len() > AUDIT_LIMIT) {
        fs::rename(path, path.with_extension("old.jsonl")).map_err(failed)?;
    }
    let mut file = fs::OpenOptions::new().create(true).append(true).open(path).map_err(failed)?;
    file.write_all(format!("{value}\n").as_bytes()).map_err(failed)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WriteLog {
    pub at: String,
    pub who: String,
    pub target: String,
    pub what: String,
    pub result: String,
}

pub fn last_writes(path: &Path, count: usize) -> Vec<WriteLog> {
    let text = fs::read_to_string(path).unwrap_or_default();
    let read = |line: &str| {
        let value: Value = serde_json::from_str(line).ok()?;
        let field = |name: &str| value.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
        let place = |p: &Value| Some(format!("{} on {}", p.get("account")?.as_str()?, p.get("org")?.as_str()?));
        let mut who: Vec<String> = value.get("places")?.as_array()?.iter().filter_map(place).collect();
        who.dedup();
        let what: Vec<&str> = value.get("what")?.as_array()?.iter().filter_map(Value::as_str).collect();
        let result = value.get("result")?;
        let text = match (result.as_str(), result.get("failed").and_then(Value::as_str)) {
            (Some(text), _) => text.to_owned(),
            (None, Some(cause)) if result.get("unsure").and_then(Value::as_bool) == Some(true) => {
                format!("not sure: {cause}")
            }
            (None, Some(cause)) => format!("failed: {cause}"),
            _ => result
                .as_array()
                .map_or_else(|| result.to_string(), |rows| rows.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")),
        };
        Some(WriteLog { at: field("at"), who: who.join(", "), target: field("target"), what: what.join(", "), result: text })
    };
    text.lines().rev().filter_map(read).take(count).collect()
}
