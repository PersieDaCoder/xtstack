use xtstack_core::update::Report;

use super::*;

pub type UpdateLoader = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateState {
    #[default]
    Idle,
    Checking,
    Latest { version: String, url: String },
    Newer { version: String, url: String },
    Failed(String),
}

impl UpdateState {
    pub fn checking(&self) -> bool {
        matches!(self, UpdateState::Checking)
    }

    pub fn available_version(&self) -> Option<&str> {
        match self {
            UpdateState::Newer { version, .. } => Some(version),
            _ => None,
        }
    }

    pub fn url(&self) -> Option<&str> {
        match self {
            UpdateState::Latest { url, .. } | UpdateState::Newer { url, .. } => Some(url),
            _ => None,
        }
    }
}

impl App {
    pub fn check_update(&mut self) {
        if self.update.checking() {
            return;
        }
        self.update_open_error = None;
        let Some(loader) = self.update_loader.clone() else {
            self.update = UpdateState::Failed("update checks need the live app".into());
            return;
        };
        self.update = UpdateState::Checking;
        loader();
    }

    pub fn receive_update(&mut self, result: Result<Report, String>) {
        self.update_open_error = None;
        self.update = match result {
            Ok(report) if report.newer => UpdateState::Newer { version: report.latest.version, url: report.latest.url },
            Ok(report) => UpdateState::Latest { version: report.latest.version, url: report.latest.url },
            Err(error) => UpdateState::Failed(error),
        };
        if let UpdateState::Newer { version, .. } = &self.update
            && self.settings.is_none()
            && self.notice.is_none()
        {
            self.notice = Some(format!("XTStack {version} is available. Open Settings for the release page."));
        }
    }

    pub fn open_update(&mut self, tx: &mut Tx) {
        let Some(url) = self.update.url().map(str::to_owned) else { return };
        self.update_open_error = None;
        if self.mode == Mode::Demo {
            self.notice = Some(format!("DEMO: this would open {url}"));
            return;
        }
        let fallback = url.clone();
        if let Err(error) = tx.open_url_then(&url, move |s: &mut App, result, _: &mut Tx| {
            if let Err(error) = result {
                s.update_open_failed(&fallback, &error.to_string());
            }
        }) {
            self.update_open_failed(&url, &error.to_string());
        }
    }

    pub fn update_open_failed(&mut self, url: &str, error: &str) {
        let message = format!("The browser did not open ({error}). Go to {url}");
        self.update_open_error = Some(message.clone());
        self.notice = Some(message);
    }
}
