//! Budgets for what each user action costs in Azure DevOps requests. A change that sends more
//! fails here. See `examples/ado_eval.rs` for the full report.

#[path = "support/meter.rs"]
mod meter;
mod support;
#[path = "support/world.rs"]
mod world;

use std::time::Duration;

use meter::Meter;
use support::{Fake, json as ok, status};
use xtstack_core::accounts::credentials::Secret;
use xtstack_core::ado_http::client::{Client, Method};

const BUDGETS: [(&str, usize); 26] = [
    ("startup", 74),
    ("home: refresh by hand", 52),
    ("home: poll, lists (2 min)", 21),
    ("home: poll, deep (5 min)", 44),
    ("snapshot (lists refresh)", 24),
    ("tick: 5 min (deep + snapshot)", 47),
    ("open work item", 6),
    ("open pull request", 33),
    ("compare iterations", 3),
    ("open pull request again", 13),
    ("sprint: plan", 3),
    ("sprint: items", 2),
    ("query: saved list", 1),
    ("query: run", 2),
    ("search words", 2),
    ("open by number", 4),
    ("changed items", 2),
    ("mentions", 32),
    ("people picker", 3),
    ("boards", 2),
    ("repos + branches", 2),
    ("cli: pr list", 44),
    ("auth login (verify x2)", 13),
    ("write: update item", 3),
    ("write: comment", 2),
    ("write: PR vote", 4),
];

#[test]
fn each_action_stays_within_its_request_budget() {
    let measured = world::actions(Duration::ZERO, true);
    assert_eq!(measured.len(), BUDGETS.len());
    let mut over = Vec::new();
    for (m, (name, budget)) in measured.iter().zip(BUDGETS) {
        assert_eq!(m.name, name);
        assert!(m.stats.unanswered().is_empty(), "{name}: {:?}", m.stats.unanswered());
        if m.stats.requests() > budget {
            over.push(format!("{name}: {} requests, budget {budget}", m.stats.requests()));
        }
    }
    assert!(over.is_empty(), "{over:#?}");
}

#[test]
fn an_idle_hour_stays_within_its_request_budget() {
    let (lists, deep, hour) = world::idle_hour(true);
    assert_eq!((lists, deep), (24, 12));
    assert!(hour.unanswered().is_empty());
    assert!(hour.requests() <= 1128, "{} requests", hour.requests());
    assert!(hour.identity_reads() <= 12, "{} identity reads", hour.identity_reads());
    // Without reuse, the other merged request cuts still apply. The search for mentions is 72 of
    // these: one for each of the two organizations in each of the 36 reads.
    assert_eq!(world::idle_hour(false).2.requests(), 1488);
}

#[test]
fn the_meter_counts_a_retry() {
    let throttled = xtstack_core::ado_http::client::HttpResponse { retry_after: Some(2), ..status(429) };
    let fake = Fake::default().on(Method::Get, "connectionData", throttled).on(Method::Get, "connectionData", ok(serde_json::json!({})));
    let meter = Meter::new(fake, Duration::ZERO);
    let token = Secret::new("tok".into());
    let client = Client::new(&meter, &token, "contoso", "a");
    client.get_json("https://dev.azure.com/contoso/_apis/connectionData", "read identity", "Identity (read)").unwrap();
    let stats = meter.take();
    assert_eq!((stats.requests(), stats.retries()), (2, 1));
    assert_eq!(*meter.paused.lock().unwrap(), Duration::from_secs(2));
}
