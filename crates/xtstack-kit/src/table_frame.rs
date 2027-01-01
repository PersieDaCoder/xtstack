//! What every data table shares: its card, its columns, the boxes that select rows and its density.
//! The table itself is `base::Table`.

use rune::{El, Tx, col, row};
use rune_kit::{Kit, Table, TableColumn, TableStyle};
use xtstack_core::storage::saved_settings::TableDensity;

use crate::controls::check_box;
use crate::theme::{corner, space, table_style, tone};

/// One column: a width of 0 takes the free room. A column with a higher `drop` goes sooner when the
/// room is small; 0 never goes.
pub struct Col {
    pub id: String,
    title: String,
    width: f32,
    drop: u8,
}

impl Col {
    pub fn new(id: &str, title: &str, width: f32, drop: u8) -> Col {
        Col { id: id.into(), title: title.into(), width, drop }
    }

    /// The same column with a larger least width.
    pub fn at_least(self, width: f32) -> Col {
        Col { width: self.width.max(width), ..self }
    }

    pub fn column(&self) -> TableColumn {
        let made = TableColumn::new(&self.id, &self.title);
        if self.width == 0.0 { made.flex(1.0).min(140.0) } else { made.width(self.width).min(self.width.min(56.0)) }
    }
}

/// The first column of each table: a box that selects the row. It is not a column that the user can
/// move, hide or resize, so the settings do not know it.
pub const BOX: &str = "box";
const BOX_W: f32 = 40.0;

/// The saved order with the boxes in front. An empty order stays empty: the declared order.
pub fn boxes_first(order: Vec<String>) -> Vec<String> {
    if order.is_empty() { order } else { std::iter::once(BOX.to_owned()).chain(order).collect() }
}

pub fn without_boxes(order: &[String]) -> Vec<String> {
    order.iter().filter(|id| *id != BOX).cloned().collect()
}

/// Adds the boxes to a table, with a box in the header for all listed rows.
pub fn with_boxes<S: 'static>(table: Table<S>, k: &Kit, all_on: bool, flip_all: impl Fn(&mut S) + 'static) -> Table<S> {
    let all = row_box(k, "box-all".into(), "Select all listed rows".into(), all_on, flip_all);
    table.column(TableColumn::new(BOX, "").label("Select").width(BOX_W).min(BOX_W).max(BOX_W).resizable(false)).header_el(BOX, all)
}

/// The box of one row.
pub fn row_box<S: 'static>(k: &Kit, key: String, name: String, on: bool, flip: impl Fn(&mut S) + 'static) -> El {
    row()
        .key(key)
        .size(24.0, 28.0)
        .items_center()
        .role("checkbox")
        .label(name)
        .checked(on)
        .focusable(true)
        .on_press(move |s: &mut S, _: &mut Tx| flip(s))
        .child(check_box(k, on, true))
}

const TITLE_MIN: f32 = 200.0;

pub fn fit(cols: Vec<Col>, room: f32) -> (Vec<Col>, usize) {
    fit_with(cols, room, TITLE_MIN)
}

pub fn fit_with(mut cols: Vec<Col>, room: f32, title_min: f32) -> (Vec<Col>, usize) {
    let room = room - TABLE_INSET - BOX_W;
    let need = |cols: &[Col]| cols.iter().map(|c| if c.width == 0.0 { title_min } else { c.width }).sum::<f32>();
    let mut dropped = 0;
    while cols.len() > 1 && need(&cols) > room {
        let Some((at, _)) = cols.iter().enumerate().filter(|(_, c)| c.drop > 0).max_by_key(|(_, c)| c.drop) else {
            break;
        };
        cols.remove(at);
        dropped += 1;
    }
    (cols, dropped)
}

/// Row and header heights for a data table. Compact is the original 44 px row;
/// Comfortable gives each row 60 px and Spacious opens it to 80 px, so the three choices read as
/// clearly different densities.
pub const COMPACT_METRICS: (f32, f32) = (44.0, 44.0);

pub const COMFORTABLE_METRICS: (f32, f32) = (60.0, 48.0);
pub const SPACIOUS_METRICS: (f32, f32) = (80.0, 56.0);

pub fn density_metrics(density: TableDensity) -> (f32, f32) {
    match density {
        TableDensity::Compact => COMPACT_METRICS,
        TableDensity::Comfortable => COMFORTABLE_METRICS,
        TableDensity::Spacious => SPACIOUS_METRICS,
    }
}

/// The look of a data table: row height, header height and the selected row.
pub fn list_style(k: &Kit, density: TableDensity) -> TableStyle {
    let t = tone(k.dark);
    let mut style = table_style(k);
    (style.row_height, style.header_height) = density_metrics(density);
    style.selected = if k.dark { t.chosen } else { t.lift };
    style
}

/// The card around a table. Every full-size list uses it, so the lists look like the cards of Home
/// and Repos. `TABLE_INSET` is the width it takes from the columns.
pub fn framed(k: &Kit, table: El) -> El {
    let t = tone(k.dark);
    let card = col().w_full().grow(1.0).min_h(0.0).radius(corner::CARD).clip_rounded(corner::CARD).border(1.0, t.hairline);
    col().w_full().grow(1.0).min_h(0.0).px(space::XL).py(space::LG).child(card.child(table.w_full().grow(1.0).min_h(0.0)))
}

pub const TABLE_INSET: f32 = 2.0 * (space::XL - space::MD);
