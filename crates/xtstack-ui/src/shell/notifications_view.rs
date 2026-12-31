//! The bell on the upper right and the list of notifications behind it.

use rune::{El, ScrollSpec, Tx, col, el, icon, row};
use rune_kit::{Kit, Placement, Popover};
use xtstack_core::home::home_events::{EventKind, Told};

use crate::app::App;
use crate::home::home_view::age;
use crate::shell::notifications_state::BELL;
use crate::widgets::controls::{Look, combo_shift, dot, note, pill, rule, section_title, words};
use crate::widgets::icons;
use crate::widgets::theme::{corner, space, tone};
use crate::widgets::type_styles::{body_medium_style, body_small_style, body_style, data_style};

const WIDTH: f32 = 440.0;
const HEIGHT: f32 = 460.0;

fn glyph(kind: EventKind) -> &'static rune::Icon {
    match kind {
        EventKind::Mentioned | EventKind::Comments | EventKind::ItemComments | EventKind::AuthorAnswered => &icons::COMMENT,
        EventKind::Assigned | EventKind::ItemMoved => &icons::TASK,
        EventKind::CheckFailed => &icons::WARNING,
        EventKind::Voted | EventKind::Merged => &icons::STATUS_RESOLVED,
        EventKind::ReviewNeeded => &icons::PRS,
    }
}

fn line(s: &App, k: &Kit, at: usize, told: &Told) -> El {
    let t = tone(k.dark);
    let event = &told.event;
    let when = age(s.now(), Some(&xtstack_core::dates::iso(told.at)));
    let more = [event.title.as_str(), event.detail.as_str()].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(". ");
    let state = if told.read { "" } else { "Unread. " };
    let (ink, font) = if told.read { (t.second, body_style()) } else { (t.ink, body_medium_style()) };
    let mark = el().size(6.0, 6.0).children((!told.read).then(|| dot(t.marker)));
    row()
        .key(format!("told-{at}"))
        .w_full()
        .px(space::LG)
        .py(space::MD)
        .gap(space::MD)
        .items_center()
        .radius(corner::ROW)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(format!("{state}{}. {more}. {when} ago", event.text))
        .help(more.clone())
        .focusable(true)
        .on_press(move |s: &mut App, tx: &mut Tx| s.open_told(at, tx))
        .child(mark)
        .child(icon(glyph(event.kind), 15.0).color(ink))
        .child(
            col()
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .gap(space::XXS)
                .child(words(event.text.clone(), font, ink).w_full().truncate())
                .child(words(more, body_small_style(), t.second).w_full().truncate()),
        )
        .child(words(when, data_style(), t.second))
}

fn blocked(k: &Kit) -> El {
    row()
        .key("bell-blocked")
        .w_full()
        .px(space::LG)
        .py(space::MD)
        .gap(space::MD)
        .items_center()
        .child(col().w(0.0).grow(1.0).min_w(0.0).child(note(k, "Your system blocks the banners of XTStack.")))
        .child(
            pill(k, "Allow", Look::Outline)
                .help("Open the notification settings of the system")
                .on_press(|s: &mut App, _: &mut Tx| {
                    if let Some(notifier) = &s.dash.notifier {
                        notifier.settings();
                    }
                })
                .build(k)
                .key("bell-allow"),
        )
}

pub fn bell(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let unread = s.unread();
    let open = s.open_menu == Some(BELL);
    let name = match unread {
        0 => "Notifications".to_owned(),
        n => format!("Notifications, {n} unread"),
    };
    let trigger = row()
        .key(BELL)
        .h(28.0)
        .min_w(28.0)
        .px(space::SM)
        .gap(space::XS)
        .center()
        .radius(corner::PILL)
        .hover_fill(t.ink.alpha(0.08))
        .role("button")
        .label(name)
        .help(format!("Notifications ({})", combo_shift("N")))
        .focusable(true)
        .on_press(|s: &mut App, tx: &mut Tx| s.flip_bell(tx))
        .child(icon(&icons::BELL, 16.0).color(if unread > 0 { t.ink } else { t.second }))
        .children((unread > 0).then(|| dot(t.marker)))
        .children(
            (unread > 0)
                .then(|| words(if unread > 99 { "99+".to_owned() } else { unread.to_string() }, data_style(), t.ink).key("bell-count")),
        );
    let mut panel = Popover::new("bell-panel")
        .label("Notifications")
        .trigger(trigger)
        .open(open)
        .placement(Placement::BottomEnd)
        .padding(0.0)
        .width(WIDTH)
        .on_close(|s: &mut App| s.open_menu = None);
    if open {
        let head = row()
            .w_full()
            .h(44.0)
            .px(space::LG)
            .items_center()
            .child(section_title("Notifications", t.ink))
            .child(row().grow(1.0))
            .children(
                (unread > 0)
                    .then(|| pill(k, "Mark all read", Look::Quiet).on_press(|s: &mut App| s.read_all_told()).build(k).key("bell-read-all")),
            )
            .child(
                pill(k, "Settings", Look::Quiet)
                    .help("Choose what you are told about")
                    .on_press(|s: &mut App, tx: &mut Tx| {
                        s.open_menu = None;
                        s.open_settings(tx);
                        tx.scroll_into_view("switch-0");
                    })
                    .build(k)
                    .key("bell-switches"),
            );
        let list = if s.dash.told.is_empty() {
            col()
                .key("bell-empty")
                .w_full()
                .px(space::LG)
                .py(space::XXL)
                .child(note(k, "Nothing yet. Mentions, assignments, comments and pull request news show here."))
        } else {
            col()
                .key("bell-list")
                .w_full()
                .px(space::SM)
                .max_h(HEIGHT)
                .shrink()
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .children(s.dash.told.iter().enumerate().map(|(at, told)| line(s, k, at, told)))
        };
        let mut body = col().key("bell-body").w_full().min_h(0.0).shrink().child(head).child(rule(k));
        if s.dash.banners == Some(false) {
            body = body.child(blocked(k)).child(rule(k));
        }
        panel = panel.child(body.child(list));
    }
    panel.build(k, layer)
}
