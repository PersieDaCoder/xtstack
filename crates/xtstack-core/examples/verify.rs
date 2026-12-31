use std::path::PathBuf;

use xtstack_core::accounts::check_access::{projects_with_pull_requests, verify_with};
use xtstack_core::accounts::credentials::import;
use xtstack_core::ado_http::client::UreqTransport;

fn main() -> Result<(), String> {
    let path = std::env::args().nth(1).map(PathBuf::from).ok_or("give the path of the credentials file")?;
    let transport = UreqTransport::new(true);
    for connection in import(&path)?.connections {
        let name = format!("PAT {}", connection.key);
        match verify_with(&transport, &connection.org, &connection.token, std::slice::from_ref(&connection.project)) {
            Ok(verdict) => {
                let access = &verdict.access[0];
                let reach = [&verdict.listing, &access.work, &access.code, &access.build].map(|f| f.reach.name());
                let busy = projects_with_pull_requests(&transport, &connection.org, &connection.token, &verdict.projects, &[&verdict.id]);
                println!(
                    "{name}: signed in, {} projects listed, {} with own open pull requests; project list {}, work items {}, code {}, build {}",
                    verdict.projects.len(),
                    busy.len(),
                    reach[0],
                    reach[1],
                    reach[2],
                    reach[3]
                );
            }
            Err(trouble) => println!("{name}: refused, HTTP {}", if trouble.cause.contains("401") { "401" } else { "other" }),
        }
    }
    Ok(())
}
