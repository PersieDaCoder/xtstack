use std::sync::Arc;

use rune::{Key, KeyEvent, SecretInput, TextEdit, Tx};
use xtstack_core::accounts::account_book::{Book, Holder, Place};
use xtstack_core::accounts::account_desk::{Done, Order, Trouble, vault_name};
use xtstack_core::accounts::check_access::Verdict;
use xtstack_core::accounts::credentials::Secret;
use xtstack_core::connectors::provider::{Provider, Spot, guess, host_and_path, org_name, parse_spot, place_name, token_scope};
use xtstack_core::dates::{Day, typed};

use crate::accounts::service_words;
use crate::app::{App, Mode, Screen, clock_of, local_clock};
use crate::demo;
use crate::demo::demo_home;

pub const ADD_PLACE: &str = "add-place";
pub const WARN_DAYS: i64 = 14;

pub type Sender = Arc<dyn Fn(u32, Order) + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Address,
    Scopes,
    Token,
    Access,
    Projects,
    Summary,
}

impl Step {
    pub fn name(self, provider: Provider) -> &'static str {
        let pat = provider == Provider::AzureDevOps;
        match self {
            Step::Address => "Service",
            Step::Scopes if pat => "Create a PAT",
            Step::Scopes => "Create a token",
            Step::Token if pat => "Paste the PAT",
            Step::Token => "Paste the token",
            Step::Access => "Check access",
            Step::Projects => "Choose projects",
            Step::Summary => "Save",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    New,
    Replace,
    Project,
}

pub struct Flow {
    pub goal: Goal,
    pub step: Step,
    pub provider: Provider,
    pub address: TextEdit,
    pub org: String,
    pub account: Option<String>,
    /// Jira cannot sign in with a token alone.
    pub email: TextEdit,
    pub token: SecretInput,
    pub expires: TextEdit,
    pub verdict: Option<Verdict>,
    pub picked: Vec<String>,
    pub find: TextEdit,
    pub places: Vec<Place>,
}

impl Flow {
    pub fn new(goal: Goal, step: Step) -> Flow {
        Flow {
            goal,
            step,
            provider: Provider::AzureDevOps,
            address: TextEdit::new(""),
            org: String::new(),
            account: None,
            email: TextEdit::new(""),
            token: SecretInput::empty().single_line(),
            expires: TextEdit::new(""),
            verdict: None,
            picked: Vec::new(),
            find: TextEdit::new(""),
            places: Vec::new(),
        }
    }

    pub fn uses_saved_pat(&self) -> bool {
        self.goal == Goal::Project || self.goal == Goal::New && self.account.is_some()
    }

    /// In Azure DevOps one PAT reads many projects. Elsewhere the address is the project.
    pub fn chooses_projects(&self) -> bool {
        self.provider == Provider::AzureDevOps
    }

    pub fn steps(&self) -> &'static [Step] {
        match self.goal {
            Goal::New if !self.chooses_projects() && self.uses_saved_pat() => &[Step::Address, Step::Access, Step::Summary],
            Goal::New if !self.chooses_projects() => &[Step::Address, Step::Scopes, Step::Token, Step::Access, Step::Summary],
            Goal::New if self.uses_saved_pat() => &[Step::Address, Step::Access, Step::Projects, Step::Summary],
            Goal::New => &[Step::Address, Step::Scopes, Step::Token, Step::Access, Step::Projects, Step::Summary],
            Goal::Replace => &[Step::Scopes, Step::Token, Step::Access, Step::Summary],
            Goal::Project => &[Step::Projects, Step::Summary],
        }
    }

    pub fn at(&self) -> usize {
        self.steps().iter().position(|s| *s == self.step).unwrap_or(0)
    }

    pub fn parsed(&self) -> Result<Spot, &'static str> {
        parse_spot(self.provider, &self.address.text)
    }

    pub fn needs_email(&self) -> bool {
        self.provider == Provider::Jira && self.account.is_none()
    }

    fn typed_email(&self) -> Option<&str> {
        let email = self.email.text.trim();
        let good = email.split_once('@').is_some_and(|(name, host)| !name.is_empty() && host.contains('.'));
        (good && !email.contains(char::is_whitespace)).then_some(email)
    }

    fn serve(&mut self, provider: Provider) {
        if self.provider != provider {
            self.provider = provider;
            self.account = None;
        }
    }

    fn tested(&self) -> bool {
        let access = self.verdict.as_ref().map(|v| v.access.as_slice()).unwrap_or_default();
        self.picked.iter().all(|p| access.iter().any(|a| a.project.eq_ignore_ascii_case(p)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    Load,
    Verify,
    Save,
    Check,
    Change(&'static str),
    Import,
}

impl Wait {
    pub fn text(self) -> &'static str {
        match self {
            Wait::Load => "Reading the saved accounts",
            Wait::Verify => "Testing the access with read-only calls",
            Wait::Save => "Saving",
            Wait::Check => "Checking the access",
            Wait::Change(_) => "Saving the change",
            Wait::Import => "Testing and importing the old PATs",
        }
    }
}

#[derive(Default)]
pub struct Keyring {
    pub book: Book,
    pub loaded: bool,
    pub can_import: bool,
    pub sender: Option<Sender>,
    pub waiting: Option<(u32, Wait)>,
    pub trouble: Option<Trouble>,
    pub notes: Vec<String>,
    pub flow: Option<Flow>,
    pub removing: Option<(String, String)>,
    /// Set when the dialog of `removing` is for the whole project, with all its accounts.
    pub dropping: Option<String>,
    pub menu: Option<String>,
    back: Option<Screen>,
    again: bool,
}

pub fn expiry(text: &str, today: Day) -> Option<Day> {
    let found = typed(text, today)?;
    if found >= today || text.contains('-') {
        return Some(found);
    }
    typed(text, today.plus(if text.contains('/') { 183 } else { 16 })).filter(|d| *d >= today)
}

pub fn days_left(holder: &Holder, today: Day) -> Option<i64> {
    Some(Day::from_iso(holder.expires.as_deref()?)?.since(today))
}

pub fn left_text(days: i64) -> String {
    match days {
        ..=-1 => "expired".into(),
        0 => "expires today".into(),
        1 => "expires in 1 day".into(),
        n => format!("expires in {n} days"),
    }
}

impl App {
    pub fn stamp(&self) -> String {
        if self.mode == Mode::Demo {
            format!("{}T{}", self.today, clock_of(demo_home::now()))
        } else {
            format!("{}T{}", self.today, local_clock())
        }
    }

    pub fn needs_account(&self) -> bool {
        self.mode == Mode::Live && self.keyring.loaded && !self.keyring.book.holders.iter().any(|h| h.enabled)
    }

    pub fn expiring(&self) -> Vec<(&Holder, i64)> {
        let left = |h| days_left(h, self.today).map(|days| (h, days));
        let mut out: Vec<_> =
            self.keyring.book.holders.iter().filter(|h| h.enabled).filter_map(left).filter(|(_, days)| *days <= WARN_DAYS).collect();
        out.sort_by_key(|(_, days)| *days);
        // Several repositories can use one token.
        let mut seen: Vec<String> = Vec::new();
        out.retain(|(h, _)| {
            let name = vault_name(&h.org, &h.account);
            let new = !seen.contains(&name);
            seen.push(name);
            new
        });
        out
    }

    fn request(&mut self, order: Order, wait: Wait, tx: &mut Tx) {
        if self.keyring.waiting.is_some() {
            return;
        }
        self.ticket += 1;
        let ticket = self.ticket;
        self.keyring.waiting = Some((ticket, wait));
        self.keyring.trouble = None;
        match (&self.keyring.sender, self.mode) {
            (Some(send), _) => send(ticket, order),
            (None, Mode::Demo) => {
                let done = demo::accounts(&self.keyring.book, order, &self.stamp());
                self.receive_account(ticket, done, tx);
            }
            (None, Mode::Live) => {
                self.receive_account(ticket, Err(Trouble::new("The account store is not connected.", "Restart the app.")), tx)
            }
        }
    }

    pub fn load_accounts(&mut self, tx: &mut Tx) {
        self.request(Order::Load, Wait::Load, tx);
    }

    pub fn receive_account(&mut self, ticket: u32, result: Result<Done, Trouble>, tx: &mut Tx) {
        let Some((_, wait)) = self.keyring.waiting.filter(|w| w.0 == ticket) else { return };
        self.keyring.waiting = None;
        match result {
            Err(trouble) => {
                self.keyring.trouble = Some(trouble);
                if wait == Wait::Load {
                    self.loading = false;
                    self.open_accounts(tx);
                }
                if matches!(wait, Wait::Change(_) | Wait::Check | Wait::Import) {
                    tx.focus("accounts-trouble-close", false);
                }
            }
            Ok(Done::Verdict(verdict)) => self.take_verdict(verdict, tx),
            Ok(Done::Book { book, notes, can_import }) => {
                self.keyring.book = book;
                self.keyring.can_import = can_import;
                self.keyring.notes = notes;
                self.keyring.loaded = true;
                self.forget_readers();
                self.settle_book(wait, tx);
            }
        }
    }

    fn settle_book(&mut self, wait: Wait, tx: &mut Tx) {
        let empty = self.keyring.book.holders.is_empty();
        let demo = if self.mode == Mode::Demo { "DEMO: nothing was saved. " } else { "" };
        match wait {
            Wait::Load if empty => {
                self.loading = false;
                self.add_account(tx);
                return;
            }
            Wait::Load => {}
            Wait::Save => {
                let flow = self.keyring.flow.take();
                let token = flow.as_ref().map_or("token", |f| f.provider.token_name());
                let name = flow.and_then(|f| f.verdict).map(|v| format!("{} on {}", v.account, org_name(&v.org))).unwrap_or_default();
                self.notice = Some(if demo.is_empty() {
                    format!("Saved {name}. The {token} is in the {}.", crate::widgets::controls::vault())
                } else {
                    format!("{demo}{name} is in this window only.")
                });
                self.focus_screen(tx);
            }
            Wait::Import => {
                self.keyring.flow = None;
                let count = self.keyring.book.holders.len();
                self.notice = Some(format!(
                    "{demo}{count} {} saved. Confirm the work account and code account of each project.",
                    if count == 1 { "account" } else { "accounts" }
                ));
                self.focus_screen(tx);
            }
            Wait::Check => {
                self.notice = Some(format!("{demo}The access is up to date."));
                return;
            }
            Wait::Change(done) => self.notice = Some(format!("{demo}{done}")),
            Wait::Verify => return,
        }
        self.reread();
    }

    fn reread(&mut self) {
        let Some(read) = self.refresher.clone() else { return };
        if self.refreshing {
            self.keyring.again = true;
            return;
        }
        self.loading = self.items.is_empty();
        self.refreshing = true;
        read();
    }

    pub(crate) fn reread_if_changed(&mut self) {
        if std::mem::take(&mut self.keyring.again) {
            self.reread();
        }
    }

    pub(crate) fn has_account_on(&self, org: &str, account: &str) -> bool {
        self.mode == Mode::Demo || self.keyring.book.holder(org, account).is_some()
    }

    pub fn open_accounts(&mut self, tx: &mut Tx) {
        if self.screen != Screen::Accounts {
            self.keyring.back = Some(self.screen);
        }
        self.show(Screen::Accounts, tx);
        self.need_avatars();
    }

    pub fn add_account(&mut self, tx: &mut Tx) {
        if !matches!(&self.keyring.flow, Some(flow) if flow.goal == Goal::New) {
            self.start_flow(Flow::new(Goal::New, Step::Address));
        }
        self.open_accounts(tx);
    }

    fn start_flow(&mut self, flow: Flow) {
        self.keyring.trouble = None;
        self.keyring.notes.clear();
        self.keyring.menu = None;
        self.keyring.flow = Some(flow);
        self.notice = None;
    }

    pub fn replace_pat(&mut self, org: &str, account: &str, tx: &mut Tx) {
        let Some(holder) = self.keyring.book.holder(org, account) else { return };
        let flow = Flow {
            provider: Provider::of(&holder.org),
            org: holder.org.clone(),
            account: Some(holder.account.clone()),
            picked: holder.projects(),
            ..Flow::new(Goal::Replace, Step::Scopes)
        };
        self.start_flow(flow);
        self.focus_screen(tx);
    }

    pub fn add_project(&mut self, org: &str, account: &str, tx: &mut Tx) {
        let Some(holder) = self.keyring.book.holder(org, account) else { return };
        let provider = Provider::of(&holder.org);
        if provider != Provider::AzureDevOps {
            // The next one is probably beside this one.
            let (host, path) = host_and_path(&holder.org);
            let near = path.rsplit_once('/').map(|(near, _)| format!("{near}/")).unwrap_or_default();
            let start = if provider == Provider::GitHub { near } else { format!("{host}/{near}") };
            let mut flow = Flow { provider, account: Some(holder.account.clone()), ..Flow::new(Goal::New, Step::Address) };
            flow.address.replace_text_recorded(start);
            self.start_flow(flow);
            self.focus_screen(tx);
            return;
        }
        let flow = Flow { org: holder.org.clone(), account: Some(holder.account.clone()), ..Flow::new(Goal::Project, Step::Projects) };
        self.start_flow(flow);
        self.focus_screen(tx);
        self.verify(tx);
    }

    pub fn check_access(&mut self, org: &str, account: &str, tx: &mut Tx) {
        self.request(Order::Check { org: org.into(), account: account.into() }, Wait::Check, tx);
    }

    pub fn enable_account(&mut self, org: &str, account: &str, on: bool, tx: &mut Tx) {
        let done = match (on, Provider::of(org)) {
            (true, _) => "The account is on.",
            (false, Provider::AzureDevOps) => "The account is off. Its PAT is kept.",
            (false, _) => "The account is off. Its token is kept.",
        };
        self.request(Order::Enable { org: org.into(), account: account.into(), on }, Wait::Change(done), tx);
    }

    /// The accounts that the open dialog removes.
    pub fn leaving(&self) -> Vec<&Holder> {
        let Some((org, account)) = &self.keyring.removing else { return Vec::new() };
        let whole = self.keyring.dropping.is_some();
        self.keyring.book.holders.iter().filter(|h| h.is(org, account) || whole && h.org.eq_ignore_ascii_case(org)).collect()
    }

    /// The places that still need the token of an account that goes.
    pub fn keeps_token(&self, holder: &Holder) -> Vec<String> {
        let leaving = self.leaving();
        let sharers = self.keyring.book.sharers(&holder.org, &holder.account).into_iter();
        sharers.filter(|h| !leaving.contains(h)).map(|h| place_name(&h.org, "")).collect()
    }

    pub fn ask_remove(&mut self, org: &str, account: &str) {
        self.keyring.removing = Some((org.to_owned(), account.to_owned()));
        self.keyring.dropping = None;
    }

    pub fn confirm_remove(&mut self, tx: &mut Tx) {
        let leaving = self.leaving();
        let pat = leaving.iter().any(|h| Provider::of(&h.org) == Provider::AzureDevOps);
        let done = match leaving.iter().any(|h| !self.keeps_token(h).is_empty()) {
            true => "The account is removed there. Its token stays, because another place uses it.",
            false if pat => "The account and its PAT are removed from this app.",
            false => "The account and its token are removed from this app.",
        };
        let Some((org, account)) = self.keyring.removing.take() else { return };
        let order = match self.keyring.dropping.take() {
            Some(project) => Order::DropProject { org, project },
            None => Order::Remove { org, account },
        };
        self.request(order, Wait::Change(done), tx);
        self.focus_screen(tx);
    }

    /// Elsewhere than in Azure DevOps the accounts go with the project, so the app asks first.
    pub fn drop_place(&mut self, org: &str, project: &str, tx: &mut Tx) {
        let (org, project) = (org.to_owned(), project.to_owned());
        if Provider::of(&org) == Provider::AzureDevOps {
            self.request(Order::DropProject { org, project }, Wait::Change("The project is removed from this app."), tx);
        } else if let Some(account) = self.keyring.book.holders.iter().find(|h| h.org.eq_ignore_ascii_case(&org)).map(|h| h.account.clone())
        {
            self.keyring.removing = Some((org, account));
            self.keyring.dropping = Some(project);
        }
    }

    pub fn route(&mut self, place: Place, tx: &mut Tx) {
        self.keyring.menu = None;
        match &mut self.keyring.flow {
            Some(flow) => flow.places.iter_mut().filter(|p| p.is(&place.org, &place.project)).for_each(|p| *p = place.clone()),
            None => {
                self.request(Order::Route(Place { confirmed: true, ..place }), Wait::Change("The accounts of the project are saved."), tx)
            }
        }
    }

    pub fn import_old(&mut self, tx: &mut Tx) {
        self.request(Order::Import, Wait::Import, tx);
    }

    pub fn open_token_page(&mut self, tx: &mut Tx) {
        let Some(org) = self.keyring.flow.as_ref().map(|f| f.org.clone()) else { return };
        self.browse_tokens(&org, tx);
    }

    pub fn flow_expiry(&self) -> Result<Option<Day>, &'static str> {
        let Some(flow) = &self.keyring.flow else { return Ok(None) };
        let text = flow.expires.text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        match expiry(text, self.today) {
            Some(day) if day >= self.today => Ok(Some(day)),
            Some(_) => Err("This date is in the past."),
            None => Err("Enter a date: 2027-03-31, 31/3 or +90."),
        }
    }

    pub fn flow_blocked(&self) -> Option<&'static str> {
        let flow = self.keyring.flow.as_ref()?;
        if let Some((_, wait)) = self.keyring.waiting {
            return Some(wait.text());
        }
        match flow.step {
            Step::Address if flow.address.text.trim().is_empty() => Some(service_words::address(flow.provider).missing),
            Step::Address => flow.parsed().err(),
            Step::Token if flow.needs_email() && flow.typed_email().is_none() => Some("Enter the email of the Atlassian account."),
            Step::Token if flow.token.is_empty() && flow.chooses_projects() => Some("Paste the PAT."),
            Step::Token if flow.token.is_empty() => Some("Paste the token."),
            Step::Token => self.flow_expiry().err(),
            Step::Projects if flow.verdict.is_none() => Some("Verify the PAT first."),
            Step::Projects if flow.picked.is_empty() => Some("Choose one project or more."),
            _ => None,
        }
    }

    pub fn flow_next(&mut self, tx: &mut Tx) {
        if self.flow_blocked().is_some() {
            return;
        }
        self.keyring.trouble = None;
        let Some(flow) = &mut self.keyring.flow else { return };
        match flow.step {
            Step::Address => {
                let Ok(Spot { org, project }) = flow.parsed() else { return };
                if token_scope(&flow.org) != token_scope(&org) {
                    flow.token = SecretInput::empty().single_line();
                }
                if !flow.org.eq_ignore_ascii_case(&org) {
                    flow.picked.clear();
                    flow.verdict = None;
                }
                flow.org = org;
                if !project.is_empty() && !flow.picked.iter().any(|p| p.eq_ignore_ascii_case(&project)) {
                    flow.picked.push(project);
                }
                if flow.uses_saved_pat() {
                    self.verify(tx);
                    return;
                }
                flow.step = Step::Scopes;
            }
            Step::Scopes => flow.step = Step::Token,
            Step::Token => {
                self.verify(tx);
                return;
            }
            Step::Access if flow.goal == Goal::Replace || !flow.chooses_projects() => self.summarise(),
            Step::Access => flow.step = Step::Projects,
            Step::Projects if flow.tested() => self.summarise(),
            Step::Projects => {
                self.verify(tx);
                return;
            }
            Step::Summary => {
                self.save_flow(tx);
                return;
            }
        }
        self.focus_screen(tx);
    }

    pub fn flow_back(&mut self, tx: &mut Tx) {
        match self.keyring.waiting {
            Some((_, Wait::Verify)) => self.keyring.waiting = None,
            Some(_) => return,
            None => {}
        }
        self.keyring.trouble = None;
        let Some(flow) = &mut self.keyring.flow else { return };
        match flow.at().checked_sub(1) {
            Some(before) => flow.step = flow.steps()[before],
            None => return self.cancel_flow(tx),
        }
        self.focus_screen(tx);
    }

    pub fn cancel_flow(&mut self, tx: &mut Tx) {
        if matches!(self.keyring.waiting, Some((_, wait)) if wait != Wait::Verify) {
            return;
        }
        self.keyring.waiting = None;
        self.keyring.trouble = None;
        self.keyring.flow = None;
        self.focus_screen(tx);
    }

    pub fn verify(&mut self, tx: &mut Tx) {
        let Some(flow) = &self.keyring.flow else { return };
        let typed = (!flow.uses_saved_pat()).then(|| flow.token.expose_secret(|text| Secret::new(text.trim().to_owned())));
        let expect = flow.account.clone().or_else(|| flow.needs_email().then(|| flow.typed_email()).flatten().map(str::to_owned));
        let order = Order::Verify { org: flow.org.clone(), projects: flow.picked.clone(), token: typed, expect };
        self.request(order, Wait::Verify, tx);
    }

    fn take_verdict(&mut self, verdict: Verdict, tx: &mut Tx) {
        let Some(flow) = &mut self.keyring.flow else { return };
        let picked = flow.step == Step::Projects && !flow.picked.is_empty();
        flow.org = verdict.org.clone();
        if let [only] = verdict.projects.as_slice()
            && flow.picked.is_empty()
            && flow.goal == Goal::New
        {
            flow.picked.push(only.clone());
        }
        for project in &mut flow.picked {
            if let Some(name) = verdict.projects.iter().find(|p| p.eq_ignore_ascii_case(project)) {
                project.clone_from(name);
            }
        }
        flow.verdict = Some(verdict);
        if picked {
            self.summarise();
        } else if flow.step != Step::Projects {
            flow.step = Step::Access;
        }
        self.focus_screen(tx);
    }

    fn flow_holder(&self) -> Option<Holder> {
        let flow = self.keyring.flow.as_ref()?;
        let verdict = flow.verdict.as_ref()?;
        let old = self.keyring.book.token_expiry(&verdict.org, &verdict.account);
        let expires = if flow.uses_saved_pat() { old } else { self.flow_expiry().ok()?.map(|d| d.to_string()) };
        Some(self.keyring.book.holder_after(verdict, expires, &self.stamp()))
    }

    fn summarise(&mut self) {
        let Some(holder) = self.flow_holder() else { return };
        let mut book = self.keyring.book.clone();
        let org = holder.org.clone();
        book.put(holder, Vec::new());
        if let Some(flow) = &mut self.keyring.flow {
            flow.places = flow.picked.iter().map(|project| book.suggest(&org, project)).collect();
            flow.step = Step::Summary;
        }
    }

    fn save_flow(&mut self, tx: &mut Tx) {
        let Some(holder) = self.flow_holder() else { return };
        let Some(flow) = &self.keyring.flow else { return };
        let places = flow.places.iter().map(|p| Place { confirmed: true, ..p.clone() }).collect();
        let token = (!flow.uses_saved_pat()).then(|| flow.token.expose_secret(|text| Secret::new(text.trim().to_owned())));
        self.request(Order::Save { holder, places, token }, Wait::Save, tx);
    }

    pub fn candidates(&self, place: &Place) -> Vec<String> {
        let mut out: Vec<String> = self
            .keyring
            .book
            .holders
            .iter()
            .filter(|h| h.enabled && h.org.eq_ignore_ascii_case(&place.org) && h.on(&place.project).is_some())
            .map(|h| h.account.clone())
            .collect();
        if let Some(verdict) = self.keyring.flow.as_ref().and_then(|f| f.verdict.as_ref())
            && !out.iter().any(|a| a.eq_ignore_ascii_case(&verdict.account))
        {
            out.push(verdict.account.clone());
        }
        out
    }

    pub fn pick_project(&mut self, name: &str) {
        let Some(flow) = &mut self.keyring.flow else { return };
        match flow.picked.iter().position(|p| p.eq_ignore_ascii_case(name)) {
            Some(at) => drop(flow.picked.remove(at)),
            None => flow.picked.push(name.to_owned()),
        }
    }

    pub fn typed_project(&self) -> Option<String> {
        let flow = self.keyring.flow.as_ref()?;
        let name = flow.find.text.trim();
        let bad = name.is_empty() || name.contains(['/', '\\', '?', '#']);
        let known = flow.picked.iter().chain(flow.verdict.iter().flat_map(|v| &v.projects)).any(|p| p.eq_ignore_ascii_case(name));
        (!bad && !known).then(|| name.to_owned())
    }

    pub fn add_typed_project(&mut self) {
        let typed = self.typed_project();
        let Some(flow) = &mut self.keyring.flow else { return };
        let words = flow.find.text.trim().to_lowercase();
        let known: Vec<String> =
            flow.verdict.iter().flat_map(|v| &v.projects).filter(|p| p.to_lowercase().contains(&words)).cloned().collect();
        let name = match (known.as_slice(), typed) {
            ([only], _) if !words.is_empty() => only.clone(),
            (_, Some(name)) => name,
            _ => return,
        };
        if !flow.picked.contains(&name) {
            flow.picked.push(name);
        }
        flow.find.replace_text_recorded(String::new());
    }

    pub fn choose_flow_account(&mut self, account: Option<String>) {
        self.keyring.menu = None;
        if let Some(flow) = &mut self.keyring.flow {
            flow.account = account;
        }
    }

    pub fn choose_service(&mut self, provider: Provider, tx: &mut Tx) {
        if let Some(flow) = &mut self.keyring.flow {
            flow.serve(provider);
        }
        self.offer_saved_token();
        tx.focus("flow-address", false);
    }

    /// The host of a pasted address selects the service.
    pub fn flow_address_typed(&mut self) {
        if let Some(flow) = &mut self.keyring.flow
            && let Some(provider) = guess(&flow.address.text)
        {
            flow.serve(provider);
        }
        self.offer_saved_token();
    }

    /// One token serves all repositories of an account, so the app selects the saved one when there
    /// is one only. In Azure DevOps a new address starts with a new account.
    fn offer_saved_token(&mut self) {
        self.keyring.menu = None;
        let Some(flow) = &mut self.keyring.flow else { return };
        if flow.provider == Provider::AzureDevOps {
            flow.account = None;
        } else if let Ok(spot) = flow.parsed() {
            let known = self.keyring.book.accounts_for(&spot.org);
            let still = flow.account.take().filter(|now| known.iter().any(|k| k.eq_ignore_ascii_case(now)));
            flow.account = still.or_else(|| known.first().filter(|_| known.len() == 1).cloned());
        }
    }

    pub(crate) fn focus_accounts(&self, tx: &mut Tx) {
        let key = match &self.keyring.flow {
            None => "accounts-add",
            Some(flow) => match flow.step {
                Step::Address => "flow-address",
                Step::Token if flow.needs_email() => "flow-email",
                Step::Token => "flow-token",
                Step::Projects => "flow-find",
                Step::Scopes => "flow-open-page",
                Step::Access | Step::Summary => "flow-next",
            },
        };
        tx.focus(key, false);
    }

    pub(crate) fn on_accounts_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if ev.key != Key::Escape || ev.mods.cmd {
            return false;
        }
        if self.keyring.menu.take().is_some() {
            return true;
        }
        if self.keyring.flow.is_some() {
            self.flow_back(tx);
        } else {
            let back = self.keyring.back.take().unwrap_or(self.home);
            self.show(back, tx);
        }
        true
    }
}
