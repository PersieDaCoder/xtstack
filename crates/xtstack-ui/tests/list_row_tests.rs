mod support;

use rune::TextEdit;
use support::Page;
use xtstack_ui::app::Screen;

#[test]
fn palette_reports_when_a_query_has_no_results() {
    let mut page = Page::demo();
    page.rt.update(|s, _| s.palette = Some(xtstack_ui::app::Palette { text: TextEdit::new("zzzz-no-such-thing"), ..Default::default() }));
    page.settle();
    assert!(page.has("palette-empty"));
    let text = page.under("palette-dialog");
    assert!(text.contains("No results"), "{text}");
    assert!(text.contains("Try an ID"), "{text}");
}

#[test]
fn a_single_click_opens_the_detail_from_list_rows() {
    let mut work = Page::scene("work", true);
    let item = work.rt.state.item_key(0);
    work.click(&item);
    assert_eq!(work.rt.state.screen, Screen::Item);

    let mut inbox = Page::scene("inbox", true);
    let pr = inbox.rt.state.pr_key(inbox.rt.state.pr_visible[0]);
    inbox.click(&pr);
    assert_eq!(inbox.rt.state.screen, Screen::PrReview);

    let mut home = Page::scene("home", true);
    let row = home.rt.state.home_rows().first().map(|r| format!("row-{}", xtstack_ui::app::row_id(r))).unwrap();
    home.click(&row);
    assert_ne!(home.rt.state.screen, Screen::Home);

    let mut sprint = Page::scene("sprint", true);
    let item = sprint.rt.state.item_key(sprint.rt.state.board.rows[0].index);
    sprint.click(&item);
    assert_eq!(sprint.rt.state.screen, Screen::Item);

    let mut board = Page::scene("sprint-taskboard", true);
    let index = board.rt.state.column_cards("New")[0];
    let card = format!("card-{}", board.rt.state.item_key(index));
    board.click(&card);
    assert_eq!(board.rt.state.screen, Screen::Item);
}

#[test]
fn table_rows_are_tall_enough_to_click_easily() {
    let work = Page::scene("work", true);
    let key = work.rt.state.item_key(0);
    assert!(work.get(&key).unwrap().rect[3] >= xtstack_ui::theme::ROW_H, "work row is too short");

    let query = Page::scene("query-results", true);
    let index = query.rt.state.row_in(Screen::Query, 0);
    let key = query.rt.state.item_key(index);
    assert!(query.get(&key).unwrap().rect[3] >= xtstack_ui::theme::ROW_H, "query row is too short");

    let sprint = Page::scene("sprint", true);
    let index = sprint.rt.state.board.rows[0].index;
    let key = sprint.rt.state.item_key(index);
    assert!(sprint.get(&key).unwrap().rect[3] >= xtstack_ui::theme::ROW_H, "sprint row is too short");

    let inbox = Page::scene("inbox", true);
    let key = inbox.rt.state.pr_key(inbox.rt.state.pr_visible[0]);
    assert!(inbox.get(&key).unwrap().rect[3] >= xtstack_ui::theme::ROW_H, "pull request row is too short");
}
