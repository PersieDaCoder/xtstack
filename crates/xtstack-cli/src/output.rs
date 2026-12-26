use serde::Serialize;
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug)]
pub struct Format {
    pub json: bool,
    pub quiet: bool,
}

impl Format {
    pub fn data<T: Serialize>(&self, value: &T) -> Result<(), String> {
        if self.json {
            let wrapped = json!({"ok": true, "data": value});
            println!("{}", serde_json::to_string_pretty(&wrapped).map_err(|e| e.to_string())?);
        }
        Ok(())
    }

    pub fn value(&self, value: &Value) {
        if self.json {
            let wrapped = json!({"ok": true, "data": value});
            if let Ok(text) = serde_json::to_string_pretty(&wrapped) {
                println!("{text}");
            }
        }
    }

    pub fn line(&self, text: &str) {
        if !self.json && !self.quiet {
            println!("{text}");
        }
    }

    pub fn line_always(&self, text: &str) {
        if !self.json {
            println!("{text}");
        }
    }
}

pub fn error_json(message: &str, code: &str) {
    let value = json!({"ok": false, "error": {"message": message, "code": code}});
    eprintln!("{}", serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string()));
}

pub fn text_columns(rows: &[Vec<String>], headers: &[&str]) -> String {
    let mut widths: Vec<usize> = headers.iter().map(|h| h.chars().count()).collect();
    for row in rows {
        for (at, cell) in row.iter().enumerate() {
            if at < widths.len() {
                widths[at] = widths[at].max(cell.lines().next().unwrap_or_default().chars().count());
            }
        }
    }
    let line = |cells: Vec<String>| {
        let mut out = String::new();
        for (at, cell) in cells.iter().enumerate() {
            if at > 0 {
                out.push_str("  ");
            }
            let width = widths.get(at).copied().unwrap_or_default();
            if at + 1 == cells.len() {
                out.push_str(cell);
            } else {
                out.push_str(cell);
                out.push_str(&" ".repeat(width.saturating_sub(cell.chars().count()) + 2));
            }
        }
        out.trim_end().to_string()
    };
    let mut lines = vec![line(headers.iter().map(|h| (*h).to_string()).collect())];
    for row in rows {
        lines.push(line(row.clone()));
    }
    lines.join("\n")
}
