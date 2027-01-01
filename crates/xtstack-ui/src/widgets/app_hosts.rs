//! How the components of `xtstack-kit` read the state of this app.

use rune::Image;
use xtstack_kit::hosts::{FaceHost, MenuHost};

use crate::app::App;

impl MenuHost for App {
    fn open_menu(&self) -> Option<&'static str> {
        self.open_menu
    }

    fn set_menu(&mut self, key: Option<&'static str>) {
        self.open_menu = key;
    }
}

impl FaceHost for App {
    fn face(&self, name: &str) -> Option<&Image> {
        self.avatar(name)
    }
}
