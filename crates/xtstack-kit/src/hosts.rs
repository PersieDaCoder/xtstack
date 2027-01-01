//! What a component asks of the state of the app that shows it. An app implements these for its own
//! state, so no component knows that state.

/// An app that has one open menu at a time, known by the key of its trigger.
pub trait MenuHost: 'static {
    fn open_menu(&self) -> Option<&'static str>;
    fn set_menu(&mut self, key: Option<&'static str>);

    fn flip_menu(&mut self, key: &'static str) {
        let next = if self.open_menu() == Some(key) { None } else { Some(key) };
        self.set_menu(next);
    }
}

/// An app that may have the picture of a person. Without one, an avatar shows the initials.
pub trait FaceHost {
    fn face(&self, name: &str) -> Option<&rune::Image>;
}
