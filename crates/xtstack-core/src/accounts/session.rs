use std::time::Duration;

use crate::accounts::credentials::{Connection, Import};
use crate::ado_http::client::{AdoError, Client, ErrorKind, Transport};
use crate::ado_http::read_helpers::{ANY, is_routed, par_map, text};

pub(crate) const BASE: &str = "https://dev.azure.com";
const IDENTITY_KEPT: Duration = Duration::from_secs(60 * 60);

#[derive(Clone)]
pub(crate) struct Identity {
    pub(crate) id: String,
    pub(crate) sign_in_name: String,
    pub(crate) display_name: String,
}

pub(crate) struct Session<'a> {
    pub(crate) connection: &'a Connection,
    pub(crate) identity: Identity,
    pub(crate) client: Client<'a>,
}

pub(crate) fn client<'a>(transport: &'a dyn Transport, connection: &'a Connection) -> Client<'a> {
    let label = format!("PAT `{}`", connection.key);
    Client::new(transport, &connection.token, &connection.org, &label).with_key(&connection.key)
}

/// Asks Azure DevOps who the PAT is. Use this where the answer decides a write or checks the PAT itself.
pub(crate) fn sign_in<'a>(transport: &'a dyn Transport, connection: &'a Connection) -> Result<Session<'a>, AdoError> {
    sign_in_by(client(transport, connection), connection)
}

fn sign_in_by<'a>(client: Client<'a>, connection: &'a Connection) -> Result<Session<'a>, AdoError> {
    let identity = identify(&client, connection)?;
    client.remember("identity", "", IDENTITY_KEPT, identity.clone());
    let client = client.with_account(&identity.sign_in_name);
    Ok(Session { connection, identity, client })
}

/// For reads: who a PAT is does not change, so ask once and remember.
fn known_sign_in<'a>(client: Client<'a>, connection: &'a Connection) -> Result<Session<'a>, AdoError> {
    let Some(identity) = client.recall::<Identity>("identity", "") else { return sign_in_by(client, connection) };
    let identity = Identity::clone(&identity);
    let client = client.with_account(&identity.sign_in_name);
    Ok(Session { connection, identity, client })
}

fn identify(client: &Client, connection: &Connection) -> Result<Identity, AdoError> {
    let url = format!("{BASE}/{}/_apis/connectionData?api-version=7.1-preview", connection.org);
    let data = client.get_json(&url, "read identity", ANY)?;
    let id = text(&data, "/authenticatedUser/id");
    let display_name = text(&data, "/authenticatedUser/providerDisplayName");
    if id.is_empty() || id.starts_with("aaaaaaaa-aaaa") || display_name == "Anonymous" {
        let hint = "not signed in (anonymous identity); replace the PAT".to_string();
        return Err(client.error(ErrorKind::NotSignedIn, "read identity", hint));
    }
    let account = text(&data, "/authenticatedUser/properties/Account/$value");
    let sign_in_name = if account.is_empty() { display_name.clone() } else { account };
    Ok(Identity { id, sign_in_name, display_name })
}

pub(crate) fn sessions<'a>(transport: &'a dyn Transport, connections: &[&'a Connection], errors: &mut Vec<AdoError>) -> Vec<Session<'a>> {
    sessions_by(&|connection| client(transport, connection), connections, errors)
}

/// `client` makes the client of each connection, also for the sign-in.
pub(crate) fn sessions_by<'a>(
    client: &(dyn Fn(&'a Connection) -> Client<'a> + Sync),
    connections: &[&'a Connection],
    errors: &mut Vec<AdoError>,
) -> Vec<Session<'a>> {
    let same = |a: &Connection, b: &Connection| a.org.eq_ignore_ascii_case(&b.org) && a.token == b.token;
    let mut once: Vec<&'a Connection> = Vec::new();
    for connection in connections {
        if !once.iter().any(|c| same(c, connection)) {
            once.push(connection);
        }
    }
    let mut known = Vec::new();
    for result in par_map(&once, |connection| known_sign_in(client(connection), connection)) {
        match result {
            Ok(session) => known.push(session),
            Err(error) => errors.push(error),
        }
    }
    connections
        .iter()
        .filter_map(|connection| {
            let identity = known.iter().find(|s| same(s.connection, connection))?.identity.clone();
            let client = client(connection).with_account(&identity.sign_in_name);
            Some(Session { connection, identity, client })
        })
        .collect()
}

pub(crate) fn one_per_pat(sessions: &mut Vec<Session>) {
    let mut seen: Vec<&Connection> = Vec::new();
    sessions.retain(|s| {
        let new = !seen.iter().any(|c| c.org.eq_ignore_ascii_case(&s.connection.org) && c.token == s.connection.token);
        seen.push(s.connection);
        new
    });
}

/// The sessions that use the same PAT on the same organization.
pub(crate) fn same_pat<'s, 'a>(sessions: &'s [Session<'a>], session: &Session) -> Vec<&'s Session<'a>> {
    let c = session.connection;
    sessions.iter().filter(|s| s.connection.org.eq_ignore_ascii_case(&c.org) && s.connection.token == c.token).collect()
}

pub(crate) fn reads_code(sessions: &[Session], session: &Session, found: &Import) -> bool {
    same_pat(sessions, session).into_iter().any(|s| is_routed(&found.routes, s, true))
}
