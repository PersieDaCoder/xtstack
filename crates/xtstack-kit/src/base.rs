//! The controls of Rune Kit that this package shows without a wrapper, and the state types that a
//! screen keeps for them. An app takes them from here and never from `rune_kit`. A control that is not
//! in this list has a component of this package: `controls::pill` for a button,
//! `form_controls::text_input` and `text_area` for text, `surfaces::dialog`, `split_layout`,
//! `prose` and `rows::key_line`.

pub use rune_kit::{
    Canvas, Cell, Combobox, ComboboxEvent, ComboboxOption, ComboboxState, FileNode, FileTree, Kit, Menu, MenuItem, Placement, Popover,
    SortDir, Table, TableColumn, TableRowNesting, TableState, TableStyle, TextAreaMetrics, Tree, TreeItem, TreeModel, TreeSelectCause,
    TreeStyle, ZoomPan, glyphs, root,
};

/// Files with changed lines.
pub mod diff {
    pub use rune_kit::diff::{Annotation, DiffMode, DiffState, DiffView, FileDiff, LineRange, LineRef, Side};
}

/// Code with colours.
pub mod syntax {
    pub use rune_kit::syntax::{Syntax, SyntaxTheme};
}

/// The behaviour of tabs that move and close.
pub mod tabs {
    pub use rune_kit::headless::tab_strip::{apply_tab_reorder, shrink_tab_width};
    pub use rune_kit::headless::{
        TabActivation, TabDragPhase, TabDragState, TabStrip, TabStripItem, TabStripItemState, next_active_after_close,
    };
}

pub use rune_kit::headless::toggle_combobox;

/// The look of every tree: the height of a list row and a grey selected row.
pub fn tree_style(k: &Kit) -> TreeStyle {
    let t = crate::theme::tone(k.dark);
    let mut style = TreeStyle::from_kit(k);
    style.selected = t.chosen;
    style.row_height = crate::theme::ROW_H;
    style
}
