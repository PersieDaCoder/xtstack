use crate::accounts::credentials::Import;
use crate::accounts::session::sign_in;
use crate::ado_http::client::{AdoError, Transport};
use crate::ado_http::read_helpers::par_map;
use crate::work_items::read_item_lists::{FIELDS, MINE, RECENT, WORK_ITEM_LIMIT, batch, wiql, work_item};

pub struct ConnectionProbe {
    pub key: String,
    pub org: String,
    pub identity: Result<(), AdoError>,
    pub my_items: Option<Result<usize, AdoError>>,
    pub rich_fields: Vec<String>,
}

pub fn probe_connections(transport: &dyn Transport, found: &Import, sample: usize) -> Vec<ConnectionProbe> {
    par_map(&found.connections, |connection| {
        let mut probe = ConnectionProbe {
            key: connection.key.clone(),
            org: connection.org.clone(),
            identity: Ok(()),
            my_items: None,
            rich_fields: Vec::new(),
        };
        let session = match sign_in(transport, connection) {
            Ok(session) => session,
            Err(error) => {
                probe.identity = Err(error);
                return probe;
            }
        };
        probe.my_items = Some(wiql(&session, MINE, WORK_ITEM_LIMIT).map(|ids| ids.len()));
        if let Ok(values) = wiql(&session, RECENT, sample).and_then(|ids| batch(&session, &ids, &FIELDS, "read work items")) {
            probe.rich_fields = values
                .iter()
                .filter_map(|v| work_item(&session, v))
                .flat_map(|w| [w.description_html, w.acceptance_html])
                .filter(|html| !html.trim().is_empty())
                .take(sample)
                .collect();
        }
        probe
    })
}
