use xtstack_core::home::Switches;
use xtstack_core::store::WriteLog;

use super::*;

pub type Auditor = Arc<dyn Fn() -> Vec<WriteLog> + Send + Sync>;

pub struct SettingsForm {
    pub emails: Vec<(String, TextEdit)>,
    pub log: Vec<WriteLog>,
}

fn split(text: &str) -> Vec<String> {
    text.split([',', ';', ' ', '\n']).map(str::trim).filter(|e| !e.is_empty()).map(str::to_owned).collect()
}

impl App {
    pub fn open_settings(&mut self, tx: &mut Tx) {
        let mut accounts: Vec<String> = Vec::new();
        for holder in &self.keyring.book.holders {
            if !accounts.iter().any(|a| a.eq_ignore_ascii_case(&holder.account)) {
                accounts.push(holder.account.clone());
            }
        }
        let known = &self.dash.settings.emails;
        let emails = accounts
            .into_iter()
            .map(|account| {
                let list: Vec<&str> = known.iter().filter(|(a, _)| a.eq_ignore_ascii_case(&account)).map(|(_, e)| e.as_str()).collect();
                let edit = TextEdit::new(list.join(", "));
                (account, edit)
            })
            .collect();
        let log = match (&self.dash.auditor, self.mode) {
            (Some(read), _) => read(),
            (None, Mode::Demo) => demo::write_log(),
            (None, Mode::Live) => Vec::new(),
        };
        self.open_menu = None;
        self.settings = Some(SettingsForm { emails, log });
        tx.focus_when_shown("email-0", true);
    }

    pub fn settings_problem(&self) -> Option<String> {
        let form = self.settings.as_ref()?;
        let bad = form.emails.iter().flat_map(|(_, e)| split(&e.text)).find(|e| !e.split_once('@').is_some_and(|(name, host)| !name.is_empty() && host.contains('.')))?;
        Some(format!("{bad} is not an email address."))
    }

    pub fn close_settings(&mut self, tx: &mut Tx) {
        self.settings = None;
        self.focus_screen(tx);
    }

    pub fn save_settings(&mut self, tx: &mut Tx) {
        if self.settings_problem().is_some() {
            return;
        }
        let Some(form) = self.settings.take() else { return };
        let mine: Vec<String> = form.emails.iter().map(|(a, _)| a.to_lowercase()).collect();
        let mut emails: Vec<(String, String)> = self.dash.settings.emails.iter().filter(|(a, _)| !mine.contains(&a.to_lowercase())).cloned().collect();
        for (account, edit) in &form.emails {
            emails.extend(split(&edit.text).into_iter().map(|e| (account.clone(), e)));
        }
        let changed = emails != self.dash.settings.emails;
        self.dash.settings.emails = emails;
        self.keep_settings();
        self.focus_screen(tx);
        self.notice = Some("Settings are saved on this computer.".into());
        if changed {
            self.read_home();
        }
    }

    pub fn flip_switch(&mut self, at: usize) {
        let on: &mut Switches = &mut self.dash.settings.switches;
        let slot = match at {
            0 => &mut on.comments,
            1 => &mut on.checks,
            2 => &mut on.merged,
            3 => &mut on.review,
            _ => &mut on.answered,
        };
        *slot = !*slot;
        self.keep_settings();
    }
}
