use rune::Tx;

use crate::app::{App, Mode};

pub fn browse(s: &mut App, tx: &mut Tx, url: &str) {
    if s.mode == Mode::Demo {
        s.notice = Some("DEMO: this link is not in Azure DevOps, so no page opened.".into());
    } else if tx.open_url(url).is_err() {
        s.notice = Some("The browser did not open.".into());
    }
}
