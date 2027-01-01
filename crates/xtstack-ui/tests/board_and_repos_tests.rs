mod support;

use rune::Key;
use support::Page;
use xtstack_ui::app::Screen;
use xtstack_ui::{BotKind, SIZE};

const NODES: [&str; 14] = [
    "node-mine",
    "node-asked",
    "node-items",
    "node-sorter",
    "node-ready",
    "node-blocked",
    "node-checks",
    "node-next",
    "node-replier",
    "node-rule",
    "node-skills",
    "node-question",
    "node-open",
    "node-you",
];

fn inside(outer: [f32; 4], inner: [f32; 4]) -> bool {
    inner[0] >= outer[0] - 0.5
        && inner[1] >= outer[1] - 0.5
        && inner[0] + inner[2] <= outer[0] + outer[2] + 0.5
        && inner[1] + inner[3] <= outer[1] + outer[3] + 0.5
}

#[test]
fn the_board_opens_with_every_card_in_view() {
    for dark in [true, false] {
        let page = Page::scene("board", dark);
        let canvas = page.get("board-canvas").unwrap().rect;
        for node in NODES {
            let rect = page.get(node).unwrap_or_else(|| panic!("no {node}")).rect;
            assert!(inside(canvas, rect), "dark={dark}: {node} {rect:?} is outside {canvas:?}");
        }
    }
}

#[test]
fn board_and_repos_have_no_clipped_text_at_each_scale() {
    for scene in ["board", "repos"] {
        for size in [SIZE, (1100.0, 640.0)] {
            for scale in [100, 125, 150] {
                let mut page = Page::scene_at(scene, false, size);
                page.set_scale(scale);
                assert!(page.overflows().is_empty(), "{scene} {size:?} {scale}%: {:?}", page.overflows());
            }
        }
    }
}

#[test]
fn keys_and_buttons_zoom_the_board() {
    let mut page = Page::demo();
    page.cmd(Key::Command('6'));
    assert_eq!(page.rt.state.screen, Screen::Board);
    let start = page.rt.state.zoom.scale();
    page.click("board-in");
    let near = page.rt.state.zoom.scale();
    assert!(near > start, "{near} is not above {start}");
    page.click("board-fit");
    assert!((page.rt.state.zoom.scale() - start).abs() < 0.01);
    page.cmd(Key::Command('7'));
    assert_eq!(page.rt.state.screen, Screen::Repos);
}

#[test]
fn look_opens_the_pull_request_and_back_returns_to_the_board() {
    let mut page = Page::scene("board", true);
    let look = page.all().into_iter().filter_map(|e| e.key).find(|key| key.starts_with("look-")).expect("no decision with a vote");
    page.click(&look);
    assert_eq!(page.rt.state.screen, Screen::PrReview);
    page.rt.update(|s, tx| s.go_back(tx));
    page.settle();
    assert_eq!(page.rt.state.screen, Screen::Board);
}

#[test]
fn approve_asks_before_it_sends() {
    let mut page = Page::scene("board", true);
    let look = page.all().into_iter().filter_map(|e| e.key).find(|key| key.starts_with("look-")).expect("no decision with a vote");
    page.click(&look.replacen("look-", "decide-", 1));
    assert_eq!(page.rt.state.screen, Screen::PrReview);
    assert!(page.rt.state.has_dialog(), "the confirmation did not open");
}

#[test]
fn every_bot_opens_its_queue() {
    let mut page = Page::scene("board", true);
    for bot in BotKind::ALL {
        page.rt.update(|s, tx| s.show(Screen::Board, tx));
        page.settle();
        page.rt.update(|s, tx| s.open_bot(bot, tx));
        page.settle();
        let want = if bot == BotKind::Scout { Screen::PrList } else { Screen::Home };
        assert_eq!(page.rt.state.screen, want, "{bot:?}");
    }
}

#[test]
fn a_repository_opens_its_pull_requests() {
    let mut page = Page::scene("repos", true);
    let repo = page.under("repo-0").lines().next().unwrap().rsplit('/').next().unwrap().to_owned();
    page.click("repo-0");
    let state = &page.rt.state;
    assert_eq!(state.screen, Screen::PrList);
    assert!(!state.pr_visible.is_empty() && state.pr_visible.iter().all(|&i| state.prs[i].repo == repo));
}
