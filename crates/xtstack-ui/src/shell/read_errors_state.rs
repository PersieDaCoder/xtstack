use std::collections::{BTreeMap, BTreeSet};

use rune::Tx;
use xtstack_core::accounts::account_book::token_page;
use xtstack_core::connectors::provider::org_name;
use xtstack_core::model::{Area, Fault, Snapshot};

use crate::app::{App, Mode, Screen};

#[derive(Default)]
pub struct Known {
    fresh: BTreeSet<(String, Area)>,
    worked: BTreeSet<(String, Area)>,
    signed: BTreeSet<String>,
    read: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrgTrouble {
    pub org: String,
    pub line: String,
    pub details: Vec<String>,
    pub red: bool,
}

fn delivered(shot: &Snapshot) -> BTreeSet<(String, Area)> {
    let items = shot.work_items.iter().map(|i| (i.org.to_lowercase(), Area::Items));
    let code = shot.pull_requests.iter().map(|p| (p.org.to_lowercase(), Area::Code));
    items.chain(code).collect()
}

impl App {
    pub(crate) fn learn_health(&mut self, shot: &Snapshot) {
        self.health.fresh = delivered(shot);
        self.health.worked.extend(self.health.fresh.iter().cloned());
        self.health.signed = shot.projects.iter().map(|p| p.org.to_lowercase()).collect();
        self.faults = shot.faults.clone();
        self.show_errors &= !shot.errors.is_empty();
    }

    pub(crate) fn stamp_reads(&mut self, shot: &Snapshot, at: &str) {
        let orgs: BTreeSet<String> = shot.projects.iter().map(|p| p.org.to_lowercase()).collect();
        for org in orgs.into_iter().filter(|org| !shot.faults.iter().any(|f| f.org.eq_ignore_ascii_case(org))) {
            self.health.read.insert(org, at.to_owned());
        }
    }

    pub fn last_read(&self, org: &str) -> Option<&str> {
        self.health.read.get(&org.to_lowercase()).map(String::as_str)
    }

    pub fn loaded_line(&self, org: &str) -> String {
        let name = org_name(org);
        match self.last_read(org) {
            Some(at) if self.synced.as_deref() != Some(at) => format!("{name} loaded {at}"),
            _ => format!("{name} loaded"),
        }
    }

    fn needed_here(&self, area: Area) -> bool {
        match self.screen {
            Screen::Home | Screen::Board => true,
            Screen::Work | Screen::Item | Screen::Sprint | Screen::Query => area != Area::Code,
            Screen::PrList | Screen::PrReview | Screen::Repos => area != Area::Items,
            Screen::Accounts | Screen::Runs | Screen::Components => false,
        }
    }

    fn state_word(&self, org: &str, area: Area, faults: &[&Fault]) -> &'static str {
        let signed = self.health.signed.contains(org);
        let mut own = faults.iter().filter(|f| f.area == area || f.area == Area::SignIn && !signed).peekable();
        if own.peek().is_none() {
            "ok"
        } else if self.health.fresh.contains(&(org.to_owned(), area)) {
            "not complete"
        } else if own.all(|f| f.refused) {
            "no access"
        } else {
            "failed"
        }
    }

    pub fn troubles(&self) -> Vec<OrgTrouble> {
        let mut out: Vec<OrgTrouble> = Vec::new();
        for error in self.errors.iter().filter(|e| !self.faults.iter().any(|f| f.text == **e)) {
            if !out.iter().any(|t| t.line == *error) {
                out.push(OrgTrouble { org: String::new(), line: error.clone(), details: Vec::new(), red: true });
            }
        }
        let mut orgs: Vec<String> = Vec::new();
        for fault in &self.faults {
            let org = fault.org.to_lowercase();
            if !orgs.contains(&org) {
                orgs.push(org);
            }
        }
        for org in orgs {
            let faults: Vec<&Fault> = self.faults.iter().filter(|f| f.org.eq_ignore_ascii_case(&org)).collect();
            let mut line = format!(
                "{}: items {}, code {}",
                org_name(&faults[0].org),
                self.state_word(&org, Area::Items, &faults),
                self.state_word(&org, Area::Code, &faults)
            );
            if self.health.signed.contains(&org) {
                let names: BTreeSet<&str> = faults.iter().filter(|f| f.area == Area::SignIn).map(|f| f.account.as_str()).collect();
                for name in names {
                    line.push_str(&format!(", {name} cannot sign in"));
                }
            }
            let mut details: Vec<String> = Vec::new();
            for fault in &faults {
                if !details.contains(&fault.text) {
                    details.push(fault.text.clone());
                }
            }
            let red = faults.iter().any(|f| {
                let before = |area| self.health.worked.contains(&(org.clone(), area));
                self.needed_here(f.area) || if f.area == Area::SignIn { before(Area::Items) || before(Area::Code) } else { before(f.area) }
            });
            out.push(OrgTrouble { org: faults[0].org.clone(), line, details, red });
        }
        out
    }

    pub fn browse_tokens(&mut self, org: &str, tx: &mut Tx) {
        let page = token_page(org);
        if self.mode == Mode::Demo {
            self.notice = Some("DEMO: this organization is invented, so no page opened.".into());
        } else if tx.open_url(&page).is_err() {
            self.notice = Some(format!("The browser did not open. Go to {page}"));
        }
    }
}
