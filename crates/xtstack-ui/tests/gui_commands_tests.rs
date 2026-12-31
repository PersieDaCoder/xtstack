//! `xtstack gui` moves the window as a click does, and only when the user let it.

mod support;

use std::sync::{Arc, Mutex};

use rune::{Key, Mods, TextEdit};
use support::Page;
use xtstack_core::data::read_dispatch::{Data, Read};
use xtstack_core::shell::gui_protocol::{Act, Page as PrTabPage, Place, PrTab, View};
use xtstack_core::work_items::search_items::Matches;
use xtstack_ui::app::{App, Mode, Screen, Tab};
use xtstack_ui::demo;

fn page(scene: &str) -> Page {
    let mut page = Page::scene(scene, true);
    page.rt.update(|s, _| s.dash.settings.agents = true);
    page
}

fn act(page: &mut Page, act: Act) -> Result<View, String> {
    let done = Arc::new(Mutex::new(Ok(())));
    let told = done.clone();
    page.rt.update(move |s, tx| *told.lock().unwrap() = s.obey(&act, tx));
    page.settle();
    done.lock().unwrap().clone()?;
    page.rt.state.agent_reply()
}

fn sort(column: &str, down: bool) -> Act {
    Act::Sort { column: column.into(), down }
}

fn filter(pairs: &[(&str, &str)]) -> Act {
    Act::Filter(pairs.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect())
}

#[test]
fn agents_are_off_until_the_user_accepts_the_warning() {
    let mut page = Page::scene("work", true);
    for wanted in [Act::State, Act::Show(Place::Home)] {
        assert!(act(&mut page, wanted).unwrap_err().contains("Settings"));
    }
    assert_eq!(page.rt.state.screen, Screen::Work);

    page.click("settings-open");
    page.click_scrolled("agents-switch");
    assert!(page.has("agents-confirm") && !page.rt.state.dash.settings.agents, "the switch must ask first");
    page.click("agents-cancel");
    assert!(!page.has("agents-confirm") && !page.rt.state.dash.settings.agents);

    page.click_scrolled("agents-switch");
    page.press(Key::Escape, Mods::default());
    assert!(page.rt.state.settings.is_some(), "Esc closes the warning only");
    assert!(!page.has("agents-confirm") && !page.rt.state.dash.settings.agents);

    page.click_scrolled("agents-switch");
    page.click("agents-confirm");
    assert!(page.rt.state.dash.settings.agents && page.rt.state.settings.is_some());
    assert_eq!(act(&mut page, Act::State).unwrap().screen, "work");

    page.click_scrolled("agents-switch");
    assert!(!page.rt.state.dash.settings.agents, "off needs no question");
    assert!(act(&mut page, Act::State).is_err());
}

#[test]
fn an_agent_shows_every_screen_and_tab() {
    let mut page = page("home");
    act(&mut page, Act::Project("Lantern".into())).unwrap();
    for (place, name) in
        [(Place::Work, "work"), (Place::Sprint, "sprint"), (Place::Query, "query"), (Place::Prs, "prs"), (Place::Home, "home")]
    {
        let view = act(&mut page, Act::Show(place)).unwrap();
        assert_eq!((view.screen.as_str(), view.loading, view.message), (name, false, None));
        assert_eq!(view.project.as_deref(), Some("river-demo/Lantern"));
    }
    let view = act(&mut page, Act::Tab(PrTab::Completed)).unwrap();
    assert_eq!((view.screen.as_str(), view.tab.as_deref()), ("prs", Some("completed")));
    assert_eq!(page.rt.state.tab, Tab::Completed);
    assert!(act(&mut page, Act::Project("nowhere".into())).unwrap_err().contains("river-demo/Lantern"));
    assert_eq!(act(&mut page, Act::Project("all".into())).unwrap().project, None);
    assert!(act(&mut page, Act::Show(Place::Sprint)).unwrap().message.is_some_and(|m| m.contains("gui project")));
}

#[test]
fn an_agent_sorts_all_four_lists_as_a_header_click_does() {
    let mut page = page("work");
    act(&mut page, Act::Project("Lantern".into())).unwrap();
    for (place, column, id) in [
        (Place::Work, "Title", "title"),
        (Place::Prs, "updated", "updated"),
        (Place::Sprint, "assigned-to", "System.AssignedTo"),
        (Place::Query, "ID", "System.Id"),
    ] {
        act(&mut page, Act::Show(place)).unwrap();
        for down in [false, true] {
            let sorted = act(&mut page, sort(column, down)).unwrap().sort.unwrap();
            assert_eq!((sorted.column.as_str(), sorted.desc), (id, down), "{place:?}");
        }
        assert!(act(&mut page, sort("colour", false)).unwrap_err().contains("title"));
    }
    act(&mut page, Act::Show(Place::Work)).unwrap();
    let ids: Vec<u32> = act(&mut page, sort("id", false)).unwrap().rows.iter().map(|r| r.id).collect();
    assert!(ids.len() > 2 && ids.is_sorted(), "{ids:?}");
}

#[test]
fn the_sprint_sorts_stories_and_the_tasks_inside_each_story() {
    let mut page = page("sprint");
    for down in [false, true] {
        let view = act(&mut page, sort("title", down)).unwrap();
        let mut last: Vec<Option<String>> = Vec::new();
        for row in &view.rows {
            let depth = row.depth as usize;
            last.truncate(depth + 1);
            last.resize(depth + 1, None);
            let title = row.title.to_lowercase();
            if let Some(before) = &last[depth] {
                assert!(if down { *before >= title } else { *before <= title }, "{before} then {title}");
            }
            last[depth] = Some(title);
        }
        assert!(view.rows.iter().any(|r| r.depth > 0), "the demo needs a story with tasks");
    }
}

#[test]
fn a_header_click_sorts_the_pull_requests() {
    let mut page = Page::scene("inbox-active", true);
    let head = |page: &Page| {
        page.all()
            .into_iter()
            .find(|e| e.role == "columnheader" && e.label.iter().chain(&e.text).any(|t| t.eq_ignore_ascii_case("title")))
            .expect("no Title header")
    };
    let titles = |page: &Page| page.rt.state.pr_visible.iter().map(|&i| page.rt.state.prs[i].title.to_lowercase()).collect::<Vec<_>>();
    // The cells have the same key as their header, so click the full path.
    let key = head(&page).path;
    page.click(&key);
    assert!(titles(&page).is_sorted(), "{:?}", titles(&page));
    page.click(&key);
    assert!(titles(&page).iter().rev().is_sorted(), "{:?}", titles(&page));
}

#[test]
fn an_agent_filters_and_searches_and_a_mistake_changes_nothing() {
    let mut page = page("work");
    let all = act(&mut page, Act::State).unwrap().count;
    let view = act(&mut page, filter(&[("state", "active")])).unwrap();
    assert!(view.count > 0 && view.count < all && view.rows.iter().all(|r| r.state == "Active"));
    assert_eq!(view.filters["state"], ["Active"]);
    let error = act(&mut page, filter(&[("type", "Task"), ("state", "Purple")])).unwrap_err();
    assert!(error.contains("Purple") && error.contains("Active"), "{error}");
    assert_eq!(act(&mut page, Act::State).unwrap().filters.len(), 1, "a wrong pair must not apply the others");
    assert!(act(&mut page, filter(&[("colour", "red")])).unwrap_err().contains("assignee"));
    assert!(act(&mut page, filter(&[("state", "")])).unwrap().filters.is_empty());

    let title = page.rt.state.items[page.rt.state.visible[0]].title.clone();
    let view = act(&mut page, Act::Search(title.clone())).unwrap();
    assert!(view.count >= 1 && view.search == title);
    assert_eq!(act(&mut page, Act::ClearFilters).unwrap().count, all);

    act(&mut page, Act::Tab(PrTab::Active)).unwrap();
    let view = act(&mut page, filter(&[("status", "draft")])).unwrap();
    assert!(view.count > 0 && view.rows.iter().all(|r| r.state.starts_with("Draft")), "{:?}", view.rows);
    act(&mut page, Act::ClearFilters).unwrap();
    act(&mut page, Act::Tab(PrTab::Mine)).unwrap();
    assert!(act(&mut page, filter(&[("creator", "x")])).unwrap_err().contains("Mine"));
}

#[test]
fn an_agent_selects_and_opens_an_item_and_goes_back() {
    let mut page = page("work");
    let s = &page.rt.state;
    // An ID that two organizations have needs a URL.
    let id = s.visible[1..].iter().map(|&i| s.items[i].id).find(|id| s.items.iter().filter(|i| i.id == *id).count() == 1).unwrap();
    assert_eq!(act(&mut page, Act::Select(id)).unwrap().selected, Some(id));
    assert!(act(&mut page, Act::Select(4_000_000)).unwrap_err().contains("gui open item"));
    let view = act(&mut page, Act::OpenItem(id.to_string())).unwrap();
    assert_eq!((view.screen.as_str(), view.item.unwrap().id), ("item", id));
    assert_eq!(act(&mut page, Act::Back).unwrap().screen, "work");
    assert!(act(&mut page, Act::OpenItem("soon".into())).unwrap_err().contains("not an ID"));

    // From Home, Back returns to Home, as after a click there.
    act(&mut page, Act::Show(Place::Home)).unwrap();
    act(&mut page, Act::OpenItem(id.to_string())).unwrap();
    assert_eq!(act(&mut page, Act::Back).unwrap().screen, "home");
}

#[test]
fn an_agent_reads_a_pull_request_by_page_file_line_and_thread() {
    let mut page = page("inbox-active");
    page.rt.update(|s, tx| s.show(Screen::Home, tx));
    assert!(act(&mut page, Act::Page(PrTabPage::Files)).unwrap_err().contains("gui open pr"));
    let id = {
        let s = &page.rt.state;
        s.pr_visible.iter().map(|&i| &s.prs[i]).find(|pr| pr.open_threads > 0).unwrap().id
    };
    let view = act(&mut page, Act::OpenPr(id.to_string())).unwrap();
    assert_eq!((view.screen.as_str(), view.pr.as_ref().unwrap().id), ("pr", id));

    let files: Vec<(String, usize)> = page
        .rt
        .state
        .detail
        .as_ref()
        .unwrap()
        .files
        .iter()
        .map(|f| (f.path.trim_start_matches('/').to_owned(), f.new_text.lines().count()))
        .collect();
    let (path, lines) = files.iter().max_by_key(|(_, lines)| *lines).unwrap();
    let last = *lines as u32;
    for line in [None, Some(last)] {
        let view = act(&mut page, Act::File { path: path.clone(), line }).unwrap();
        let pr = view.pr.unwrap();
        assert_eq!((pr.page.as_str(), pr.file.as_deref()), ("files", Some(path.as_str())), "line {line:?}");
    }
    let shown = page
        .rt
        .state
        .detail
        .as_ref()
        .unwrap()
        .files
        .iter()
        .find(|f| f.path.trim_start_matches('/') == path)
        .unwrap()
        .new_text
        .lines()
        .last()
        .unwrap()
        .trim()
        .to_owned();
    assert!(shown.is_empty() || page.says(&shown), "the last line is not on the screen: {shown}");
    let short = path.rsplit('/').next().unwrap().to_owned();
    act(&mut page, Act::File { path: short, line: Some(1) }).unwrap();
    assert!(act(&mut page, Act::File { path: path.clone(), line: Some(last + 1) }).unwrap_err().contains("last line"));
    assert!(act(&mut page, Act::File { path: "no/such.rs".into(), line: None }).unwrap_err().contains("no changed file"));

    let thread = page.rt.state.threads[0].id;
    let pr = act(&mut page, Act::Thread(thread)).unwrap().pr.unwrap();
    assert_eq!((pr.page.as_str(), pr.thread), ("overview", Some(thread)));
    assert!(act(&mut page, Act::Thread(9_999_999)).unwrap_err().contains("no thread"));
    assert_eq!(act(&mut page, Act::Page(PrTabPage::Activity)).unwrap().pr.unwrap().page, "activity");
}

#[test]
fn an_act_closes_a_dialog_but_never_loses_text() {
    let mut page = page("work");
    page.rt.update(|s, tx| s.open_settings(tx));
    assert!(!act(&mut page, Act::Show(Place::Prs)).unwrap().dialog);
    assert!(page.rt.state.settings.is_none());

    act(&mut page, Act::Show(Place::Work)).unwrap();
    let index = page.rt.state.visible[0];
    let key = page.rt.state.item_key(index);
    page.rt.update(move |s, _| {
        s.select_item(index);
        s.draft.as_mut().unwrap().title = TextEdit::new("Half done");
        s.open_review();
    });
    assert!(page.rt.state.has_dialog());
    act(&mut page, Act::Show(Place::Prs)).unwrap();
    assert!(!page.rt.state.has_dialog() && page.rt.state.edited_keys().contains(&key), "the draft must stay");

    act(&mut page, Act::Show(Place::Work)).unwrap();
    page.rt.update(|s, _| {
        s.marked.insert(s.item_key(s.visible[1]));
        s.open_many();
        s.many.as_mut().unwrap().remaining = TextEdit::new("4");
    });
    assert!(act(&mut page, Act::Show(Place::Home)).unwrap_err().contains("not sent"));
    assert!(page.rt.state.many.is_some() && page.rt.state.screen == Screen::Work);
    assert!(act(&mut page, Act::State).unwrap().dialog, "reading the state needs no way");
    page.rt.update(|s, _| s.many.as_mut().unwrap().remaining = TextEdit::new(""));
    act(&mut page, Act::Show(Place::Home)).unwrap();
}

static ASKED: Mutex<Vec<(u32, Read)>> = Mutex::new(Vec::new());

fn live() -> App {
    let mut app = App::empty(Mode::Live);
    app.receive(demo::snapshot());
    app.dash.settings.agents = true;
    app.screen = Screen::Work;
    app.library.reader = Some(Arc::new(|ticket, read| ASKED.lock().unwrap().push((ticket, read))));
    app
}

#[test]
fn an_unknown_id_is_read_first_and_a_later_act_wins() {
    let mut page = Page::new(live, true);
    let find = || {
        let mut asked = ASKED.lock().unwrap();
        let at = asked.iter().position(|(_, read)| matches!(read, Read::Any(_))).expect("nothing was asked");
        asked.remove(at).0
    };
    let found = |id: u32| {
        let mut item = demo::snapshot().work_items[0].clone();
        item.id = id;
        Matches { items: vec![item], ..Matches::default() }
    };
    let view = act(&mut page, Act::OpenItem("777001".into())).unwrap();
    assert!(view.loading && view.screen == "work");
    let ticket = find();
    page.rt.update(move |s, tx| s.receive_read(ticket, Ok(Data::Any(found(777_001))), tx));
    page.settle();
    assert_eq!((page.rt.state.screen, page.rt.state.agent_view().item.unwrap().id), (Screen::Item, 777_001));

    act(&mut page, Act::OpenItem("777002".into())).unwrap();
    act(&mut page, Act::Show(Place::Prs)).unwrap();
    let ticket = find();
    page.rt.update(move |s, tx| s.receive_read(ticket, Ok(Data::Any(found(777_002))), tx));
    page.settle();
    assert_eq!(page.rt.state.screen, Screen::PrList, "an old answer must not move the window");

    act(&mut page, Act::OpenItem("777003".into())).unwrap();
    let ticket = find();
    page.rt.update(move |s, tx| s.receive_read(ticket, Ok(Data::Any(Matches::default())), tx));
    page.settle();
    assert!(page.rt.state.agent_reply().unwrap_err().contains("777003"));
}
