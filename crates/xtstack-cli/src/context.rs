use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::SystemTime;

use xtstack_core::accounts::account_book::{Book, parse_address};
use xtstack_core::accounts::account_desk::{Desk, Done, Order, Trouble};
use xtstack_core::accounts::check_access::verify_with;
use xtstack_core::accounts::credentials::{Connection, Import, Secret};
use xtstack_core::ado_http::cache::Cached;
use xtstack_core::ado_http::client::{Transport, UreqTransport};
use xtstack_core::ado_http::reuse::Reuse;
use xtstack_core::data::read_dispatch::{Data, Read, read_with};
use xtstack_core::data::write_dispatch::{Receipt, Write, write_with};
use xtstack_core::data::write_errors::WriteError;
use xtstack_core::dates::utc;
use xtstack_core::model::Project;
use xtstack_platform::{Folders, Keychain};

use crate::output::output_format::Format;

#[derive(Clone, Debug, Default)]
pub struct Options {
    pub org: Option<String>,
    pub project: Option<String>,
    pub account: Option<String>,
    pub team: Option<String>,
    pub config_dir: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    pub json: bool,
    pub quiet: bool,
    pub yes: bool,
    pub dry_run: bool,
}

pub struct Context {
    pub options: Options,
    pub format: Format,
    pub folders: Folders,
    pub transport: Arc<Reuse<Cached<UreqTransport>>>,
    pub desk: Desk,
    env_pat: Option<String>,
    env_import: OnceLock<Result<Import, String>>,
}

impl Context {
    pub fn new(options: Options) -> Result<Self, String> {
        let mut folders = Folders::find().ok_or("the home folder is not known")?;
        if let Some(dir) = &options.config_dir {
            folders.config = dir.clone();
            if options.data_dir.is_none() {
                folders.data = dir.clone();
            }
        }
        if let Some(dir) = &options.data_dir {
            folders.data = dir.clone();
        }
        let transport = Arc::new(Reuse::new(Cached::new(UreqTransport::new(true))));
        let vault = Arc::new(Keychain);
        let desk = Desk::new(transport.clone(), vault, &folders.config, Some(folders.old_pats.clone()), || utc(SystemTime::now()));
        let format = Format { json: options.json, quiet: options.quiet };
        let env_pat = std::env::var("XTSTACK_PAT").ok().filter(|p| !p.trim().is_empty());
        Ok(Self { options, format, folders, transport, desk, env_pat, env_import: OnceLock::new() })
    }

    pub fn transport(&self) -> &dyn Transport {
        self.transport.as_ref()
    }

    pub fn found(&self) -> Result<Import, String> {
        if let Some(pat) = &self.env_pat {
            return self.env_import.get_or_init(|| self.build_env_import(pat)).clone();
        }
        self.desk.connections()
    }

    fn build_env_import(&self, pat: &str) -> Result<Import, String> {
        let org = self.options.org.clone().ok_or("XTSTACK_PAT needs --org")?;
        let org = normalise_org(&org)?;
        let token = Secret::new(pat.trim().to_string());
        let verdict = verify_with(self.transport(), &org, &token, &[]).map_err(trouble_text)?;
        if let Some(expected) = &self.options.account
            && !expected.eq_ignore_ascii_case(&verdict.account)
        {
            return Err(format!("XTSTACK_PAT belongs to {}, not to {expected}", verdict.account));
        }
        let project = self.options.project.clone().unwrap_or_default();
        Ok(Import {
            connections: vec![Connection { key: "env".into(), org, project, token, account: Some(verdict.account) }],
            problems: Vec::new(),
            routes: Vec::new(),
        })
    }

    pub fn book(&self) -> Result<(Book, Vec<String>, bool), String> {
        match self.desk.run(Order::Load).map_err(trouble_text)? {
            Done::Book { book, notes, can_import } => Ok((book, notes, can_import)),
            Done::Verdict(_) => Err("unexpected account reply".into()),
        }
    }

    pub fn read(&self, read: &Read) -> Result<Data, String> {
        let found = self.found()?;
        read_with(self.transport(), found, read)
    }

    pub fn write(&self, write: &Write) -> Result<Receipt, WriteError> {
        let reviewed = SystemTime::now();
        if self.env_pat.is_some() {
            let found = self.found().map_err(WriteError::Setup)?;
            self.transport.forget();
            let result = write_with(self.transport(), &found, write, reviewed);
            let at = utc(SystemTime::now());
            xtstack_core::accounts::account_desk::audit_write(&self.folders.config.join("audit.jsonl"), write, &result, &at);
            result
        } else {
            self.desk.write(write, reviewed)
        }
    }

    pub fn org(&self) -> Result<String, String> {
        if let Some(org) = &self.options.org {
            return normalise_org(org);
        }
        let found = self.found()?;
        let mut orgs: Vec<String> = Vec::new();
        for c in &found.connections {
            if !orgs.iter().any(|o| o.eq_ignore_ascii_case(&c.org)) {
                orgs.push(c.org.clone());
            }
        }
        match orgs.as_slice() {
            [one] => Ok(one.clone()),
            [] => Err("no organization is configured; pass --org and add a PAT with `xtstack auth login`".into()),
            _ => Err(format!("several organizations are configured ({}); pass --org", orgs.join(", "))),
        }
    }

    pub fn project(&self, org: &str) -> Result<String, String> {
        if let Some(project) = &self.options.project {
            return Ok(project.clone());
        }
        if self.env_pat.is_some() {
            let found = self.found()?;
            if let Some(project) = found.connections.first().map(|c| c.project.clone()).filter(|p| !p.is_empty()) {
                return Ok(project);
            }
            return Err("pass --project".into());
        }
        let (book, _, _) = self.book()?;
        let mut names: Vec<String> = book.places.iter().filter(|p| p.org.eq_ignore_ascii_case(org)).map(|p| p.project.clone()).collect();
        names.sort();
        names.dedup();
        match names.as_slice() {
            [one] => Ok(one.clone()),
            [] => Err(format!("no project is configured for {org}; pass --project and add it with `xtstack auth login`")),
            _ => Err(format!("several projects are configured for {org} ({}); pass --project", names.join(", "))),
        }
    }

    pub fn place(&self, code: bool) -> Result<Project, String> {
        let org = self.org()?;
        let project = self.project(&org)?;
        let found = self.found()?;
        if let Some(account) = &self.options.account {
            return Ok(Project { org, project, account: account.clone() });
        }
        if self.env_pat.is_some() {
            let account = found.connections.first().and_then(|c| c.account.clone()).ok_or("cannot determine the account of XTSTACK_PAT")?;
            return Ok(Project { org, project, account });
        }
        let (book, _, _) = self.book()?;
        if let Some(account) = book.place(&org, &project).and_then(|p| if code { p.code.clone() } else { p.work.clone() }) {
            return Ok(Project { org, project, account });
        }
        let account = found
            .connections
            .iter()
            .find(|c| c.org.eq_ignore_ascii_case(&org) && c.project.eq_ignore_ascii_case(&project))
            .or_else(|| found.connections.iter().find(|c| c.org.eq_ignore_ascii_case(&org)))
            .and_then(|c| c.account.clone())
            .ok_or_else(|| format!("no account has a PAT for {org}/{project}"))?;
        Ok(Project { org, project, account })
    }

    pub fn write_place(&self, code: bool) -> Result<Project, String> {
        let org = self.org()?;
        let project = self.project(&org)?;
        self.write_place_for(&org, &project, code)
    }

    pub fn write_place_for(&self, org: &str, project: &str, code: bool) -> Result<Project, String> {
        let found = self.found()?;
        let route = found.writer(org, project, code);
        if self.env_pat.is_some() {
            if let Some(account) = &self.options.account {
                return Ok(Project { org: org.into(), project: project.into(), account: account.clone() });
            }
            let account = found.connections.first().and_then(|c| c.account.clone()).ok_or("cannot determine the account of XTSTACK_PAT")?;
            return Ok(Project { org: org.into(), project: project.into(), account });
        }
        let Some(acting) = route else {
            return Err(format!(
                "no writing account is set for {org}/{project}; run `xtstack auth route --org {org} --project \"{project}\" --work <account>`{}",
                if code { " --code <account>" } else { "" }
            ));
        };
        if !acting.confirmed {
            return Err(format!(
                "the route for {org}/{project} is not confirmed; run `xtstack auth route --org {org} --project \"{project}\"` to confirm it"
            ));
        }
        if let Some(account) = &self.options.account
            && !acting.account.eq_ignore_ascii_case(account)
        {
            return Err(format!("{project} writes as {}, not {account}; change the route with `xtstack auth route`", acting.account));
        }
        Ok(Project { org: org.into(), project: project.into(), account: acting.account })
    }

    pub fn audit_api(&self, method: &str, path: &str, result: &str) {
        use serde_json::json;
        let base = path.split('?').next().unwrap_or(path);
        let org = self.options.org.clone().unwrap_or_default();
        let project = self.options.project.clone().unwrap_or_default();
        let account = self.options.account.clone().unwrap_or_default();
        let line = json!({
            "at": utc(SystemTime::now()),
            "places": [{"org": org, "project": project, "account": account}],
            "target": format!("api {base}"),
            "what": ["api", method],
            "result": result,
        });
        let _ = xtstack_core::storage::write_log::record_audit(&self.folders.config.join("audit.jsonl"), &line);
    }

    pub fn confirm(&self, what: &str) -> Result<bool, String> {
        if self.options.dry_run {
            if self.format.json {
                self.format.data(&serde_json::json!({"dry_run": true, "confirmation": what}))?;
            } else {
                self.format.line_always(&format!("Dry run: {what}"));
            }
            return Ok(false);
        }
        if self.options.yes {
            return Ok(true);
        }
        use std::io::IsTerminal;
        if !std::io::stdin().is_terminal() {
            return Err("not a terminal: pass --yes to confirm, or --dry-run to preview".into());
        }
        eprint!("{what}\nProceed? [y/N] ");
        use std::io::Write;
        let _ = std::io::stderr().flush();
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).map_err(|e| e.to_string())?;
        if matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes") { Ok(true) } else { Err("cancelled".into()) }
    }
}

pub fn normalise_org(text: &str) -> Result<String, String> {
    parse_address(text).map(|a| a.org).map_err(str::to_owned)
}

pub fn trouble_text(trouble: Trouble) -> String {
    if trouble.fix.is_empty() { trouble.cause } else { format!("{} {}", trouble.cause, trouble.fix) }
}
