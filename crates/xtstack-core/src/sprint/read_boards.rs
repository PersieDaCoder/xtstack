use serde_json::Value;

use crate::accounts::credentials::Import;
use crate::accounts::session::Session;
use crate::ado_http::client::{Transport, segment};
use crate::ado_http::read_helpers::{WORK, list, number, text};
use crate::model::{Board, BoardColumn, Project};
use crate::sprint::read_sprints::{Readers, base, notes};

pub fn load_boards_with(transport: &dyn Transport, found: Import, place: &Project, team: Option<&str>) -> Result<Vec<Board>, String> {
    let readers = Readers::open(transport, &found, place)?;
    let root = format!("{}/_apis/work/boards", base(place, team));
    let read = |s: &Session| {
        let reply = s.client.get_json(&format!("{root}?api-version=7.1"), "list boards", WORK)?;
        let mut boards = Vec::new();
        for board in list(&reply, "value") {
            let url = format!("{root}/{}?api-version=7.1", segment(&text(board, "/id")));
            let full = s.client.get_json(&url, "read board", WORK)?;
            let columns = list(&full, "columns").iter().map(|c| BoardColumn {
                name: text(c, "/name"),
                limit: number(c, "/itemLimit").unwrap_or_default(),
                states: c
                    .get("stateMappings")
                    .and_then(Value::as_object)
                    .into_iter()
                    .flatten()
                    .map(|(k, v)| (k.clone(), crate::work_items::read_item_form::plain(v)))
                    .collect(),
            });
            boards.push(Board { name: text(board, "/name"), columns: columns.collect() });
        }
        Ok(boards)
    };
    readers.first(read).map(|r| r.0).map_err(|failed| notes(&failed).join("; "))
}
