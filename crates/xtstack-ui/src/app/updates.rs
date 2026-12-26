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
        let Some(loader) = self.update_loader.clone() else {
            self.update = UpdateState::Failed("update checks need the live app".into());
            return;
        };
        self.update = UpdateState::Checking;
        loader();
    }

    pub fn receive_update(&mut self, result: Result<Report, String>) {
        self.update = match result {
            Ok(report) if report.newer => UpdateState::Newer { version: report.latest.version, url: report.latest.url },
            Ok(report) => UpdateState::Latest { version: report.latest.version, url: report.latest.url },
            Err(error) => UpdateState::Failed(error),
        };
        if let UpdateState::Newer { version, .. } = &self.update
            && self.settings.is_none()
            && self.notice.is_none()
        {
            self.notice = Some(format!("XTStack {version} is available. Open Settings to download."));
        }
    }

    pub fn open_update(&mut self, tx: &mut Tx) {
        let Some(url) = self.update.url().map(str::to_owned) else { return };
        if self.mode == Mode::Demo {
            self.notice = Some(format!("DEMO: this would open {url}"));
        } else if tx.open_url(&url).is_err() {
            self.notice = Some(format!("The browser did not open. Go to {url}"));
        }
    }
}
