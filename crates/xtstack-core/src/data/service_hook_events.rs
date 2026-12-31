//! Azure DevOps Service Hooks events as "read this again" hints, and the contract of a relay that holds them.
//! See PUSH.md in this crate. A payload is untrusted: only the organization and one id are kept, and the data is read
//! again with the user's own PAT. So duplicate and out-of-order deliveries do no harm.

use std::collections::{BTreeSet, VecDeque};

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::accounts::credentials::Secret;

/// The Service Hooks payload limit.
pub const BODY_LIMIT: usize = 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    Item,
    Pull,
    Build,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Hint {
    pub org: String,
    pub kind: Kind,
    pub id: u64,
}

/// `None` for an event XTStack does not use, or one without a readable organization and id.
pub fn parse(body: &[u8]) -> Option<Hint> {
    let event: Value = serde_json::from_slice(body).ok()?;
    let kind = event.get("eventType")?.as_str()?;
    let resource = event.get("resource")?;
    let url = resource.get("url").and_then(Value::as_str).unwrap_or_default();
    let number = |at: &str| resource.pointer(at).and_then(Value::as_u64);
    let (kind, id) = match kind {
        "workitem.created" | "workitem.updated" | "workitem.commented" | "workitem.deleted" | "workitem.restored" => {
            // In an update, `resource.id` is the number of the update, not of the work item.
            let own = (kind != "workitem.updated").then(|| number("/id")).flatten();
            let id = number("/workItemId").or_else(|| after(url, "/workitems/")).or_else(|| after(url, "/recyclebin/")).or(own);
            (Kind::Item, id?)
        }
        "git.pullrequest.created" | "git.pullrequest.updated" | "git.pullrequest.merged" => {
            (Kind::Pull, number("/pullRequestId").or_else(|| after(url, "/pullrequests/"))?)
        }
        "ms.vss-code.git-pullrequest-comment-event" => {
            (Kind::Pull, number("/pullRequest/pullRequestId").or_else(|| after(url, "/pullrequests/"))?)
        }
        "build.complete" => (Kind::Build, number("/id")?),
        _ => return None,
    };
    let base = ["account", "collection"].iter().find_map(|c| event.pointer(&format!("/resourceContainers/{c}/baseUrl"))?.as_str());
    let org = base.and_then(organization).or_else(|| organization(url))?;
    Some(Hint { org, kind, id })
}

fn after(url: &str, marker: &str) -> Option<u64> {
    let lower = url.to_ascii_lowercase();
    let rest = &lower[lower.find(marker)? + marker.len()..];
    rest.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

fn organization(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    let host = url.host_str()?;
    let name = match host.strip_suffix(".visualstudio.com") {
        Some(name) => name,
        None if host == "dev.azure.com" => url.path_segments()?.next()?,
        None => return None,
    };
    let plain = !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
    plain.then(|| name.to_ascii_lowercase())
}

/// Where a reader is. `epoch` changes when the relay loses its memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursor {
    pub epoch: u64,
    pub seq: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Batch {
    pub hints: Vec<Hint>,
    pub cursor: Cursor,
    /// Hints were lost, or the reader is new: read everything again.
    pub reconcile: bool,
}

/// The state of a relay, without the HTTP server around it.
pub struct Relay {
    authorization: Secret,
    epoch: u64,
    seq: u64,
    kept: VecDeque<(u64, Hint)>,
    room: usize,
}

impl Relay {
    pub fn new(user: &str, password: &Secret, epoch: u64, room: usize) -> Self {
        let pair = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{}", password.expose()));
        Self { authorization: Secret::new(format!("Basic {pair}")), epoch, seq: 0, kept: VecDeque::new(), room }
    }

    /// The HTTP status to answer a delivery with. Azure DevOps puts a subscription on probation, where it
    /// loses events, for most error codes. So a signed delivery that is of no use still gets 200.
    pub fn accept(&mut self, authorization: Option<&str>, body: &[u8]) -> u16 {
        if !authorization.is_some_and(|sent| same(sent.as_bytes(), self.authorization.expose().as_bytes())) {
            return 401;
        }
        if body.len() > BODY_LIMIT {
            return 413;
        }
        if let Some(hint) = parse(body) {
            self.seq += 1;
            self.kept.push_back((self.seq, hint));
            while self.kept.len() > self.room {
                self.kept.pop_front();
            }
        }
        200
    }

    /// Every hint after the cursor, each thing once. The caller must have signed the reader in.
    pub fn since(&self, cursor: Option<Cursor>) -> Batch {
        let oldest = self.kept.front().map_or(self.seq + 1, |k| k.0);
        let known = cursor.filter(|c| c.epoch == self.epoch && c.seq <= self.seq && c.seq + 1 >= oldest);
        let from = known.map_or(self.seq, |c| c.seq);
        let hints: BTreeSet<&Hint> = self.kept.iter().filter(|k| k.0 > from).map(|k| &k.1).collect();
        Batch {
            hints: hints.into_iter().cloned().collect(),
            cursor: Cursor { epoch: self.epoch, seq: self.seq },
            reconcile: known.is_none(),
        }
    }
}

fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |diff, (x, y)| diff | (x ^ y)) == 0
}
