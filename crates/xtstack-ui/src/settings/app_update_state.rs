use std::path::{Path, PathBuf};
use std::sync::Arc;

use rune::Tx;
use xtstack_core::settings::release_check::{Asset, Report};

use crate::app::{App, Mode};
use crate::data::write_queue_state::Act;

pub type UpdateLoader = Arc<dyn Fn() + Send + Sync>;
pub type UpdateDownloader = Arc<dyn Fn(String, Vec<Asset>) + Send + Sync>;
pub type UpdateRestarter = Arc<dyn Fn(&Path, &str) -> Result<(), String> + Send + Sync>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateState {
    #[default]
    Idle,
    Checking,
    Latest {
        version: String,
        url: String,
    },
    Newer {
        version: String,
        url: String,
        assets: Vec<Asset>,
    },
    Failed(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum InstallState {
    #[default]
    Idle,
    Downloading {
        version: String,
    },
    Ready {
        version: String,
        staged: PathBuf,
    },
    Installing {
        version: String,
    },
    Failed {
        version: String,
        error: String,
    },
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

impl InstallState {
    pub fn busy(&self) -> bool {
        matches!(self, InstallState::Downloading { .. } | InstallState::Installing { .. })
    }

    pub fn ready(&self) -> Option<(&str, &Path)> {
        match self {
            InstallState::Ready { version, staged } => Some((version, staged)),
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
            Ok(report) if report.newer => {
                UpdateState::Newer { version: report.latest.version, url: report.latest.url, assets: report.latest.assets }
            }
            Ok(report) => UpdateState::Latest { version: report.latest.version, url: report.latest.url },
            Err(error) => UpdateState::Failed(error),
        };
        if let UpdateState::Newer { version, .. } = &self.update
            && self.settings.is_none()
            && self.notice.is_none()
        {
            self.notice = Some(format!("XTStack {version} is available. Open Settings to update."));
        }
    }

    /// Starts downloading, verifying and staging the newest release for this computer.
    pub fn install_update(&mut self) {
        if matches!(self.install, InstallState::Downloading { .. } | InstallState::Ready { .. } | InstallState::Installing { .. }) {
            return;
        }
        let UpdateState::Newer { version, assets, .. } = &self.update else { return };
        let version = version.clone();
        let assets = assets.clone();
        let Some(downloader) = self.update_downloader.clone() else {
            self.install = InstallState::Failed { version, error: "updates need the live app".into() };
            return;
        };
        self.update_open_error = None;
        self.update_restart_error = None;
        self.install = InstallState::Downloading { version: version.clone() };
        self.notice = None;
        downloader(version, assets);
    }

    pub fn receive_update_staged(&mut self, version: &str, result: Result<PathBuf, String>) {
        let current = matches!(&self.install, InstallState::Downloading { version: v } if v == version);
        if !current {
            return;
        }
        match result {
            Ok(staged) => {
                self.install = InstallState::Ready { version: version.to_owned(), staged };
                self.update_open_error = None;
                self.update_restart_error = None;
                if self.settings.is_none() {
                    self.tell(format!("XTStack {version} is ready to install."), Act::Update);
                }
            }
            Err(error) => {
                self.update_restart_error = None;
                self.install = InstallState::Failed { version: version.to_owned(), error: error.clone() };
                if self.settings.is_none() {
                    self.notice = Some(format!("The update did not finish: {error}"));
                }
            }
        }
    }

    /// Spawns the platform helper that swaps in the staged update after this process quits.
    pub fn restart_update(&mut self, tx: &mut Tx) {
        let InstallState::Ready { version, staged } = self.install.clone() else { return };
        self.update_restart_error = None;
        if !self.unsent().is_empty() {
            let error = "Finish or discard your unsent changes before restarting to update.".to_owned();
            self.update_restart_error = Some(error.clone());
            if self.settings.is_none() {
                self.notice = Some(error);
            }
            return;
        }
        let Some(restarter) = self.update_restarter.clone() else {
            self.update_restart_error = Some("updates need the live app".into());
            return;
        };
        match restarter(&staged, &version) {
            Ok(()) => {
                self.install = InstallState::Installing { version };
                self.notice = None;
                tx.quit();
            }
            Err(error) => {
                self.update_restart_error = Some(error.clone());
                if self.settings.is_none() {
                    self.notice = Some(format!("The update did not finish: {error}"));
                }
            }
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
