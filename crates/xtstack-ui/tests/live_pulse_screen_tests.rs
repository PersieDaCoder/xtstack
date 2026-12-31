//! What others change in Azure DevOps shows without a sync.
use std::sync::{Arc, Mutex};

use rune::{TextEdit, Tx};
use xtstack_core::data::live_pulse::{Pulse, PulseAsk, Talked, Trouble};
use xtstack_core::data::read_dispatch::Read;
use xtstack_core::home::read_home::HomeAsk;
use xtstack_core::model::{PrStatus, PullRequest, Vote};
use xtstack_core::work_items::read_item_lists::ItemLists;
use xtstack_ui::app::{App, Screen, key_of};

type Asks<T> = Arc<Mutex<Vec<T>>>;

struct Seen {
    pulses: Asks<PulseAsk>,
    homes: Asks<HomeAsk>,
    lists: Asks<()>,
}

fn app() -> (App, Seen) {
    let mut app = App::demo();
    app.dash.clock = Some(1_800_000_000_000);
    let seen = Seen { pulses: Asks::default(), homes: Asks::default(), lists: Asks::default() };
    let (pulses, homes, lists) = (seen.pulses.clone(), seen.homes.clone(), seen.lists.clone());
    app.live.loader = Some(Arc::new(move |ask| pulses.lock().unwrap().push(ask)));
    app.dash.loader = Some(Arc::new(move |ask| homes.lock().unwrap().push(ask)));
    app.refresher = Some(Arc::new(move || lists.lock().unwrap().push(())));
    (app, seen)
}

fn later(app: &mut App, millis: i64) {
    app.dash.clock = app.dash.clock.map(|at| at + millis);
    app.tick(0.0, &mut Tx::default());
}

#[test]
fn it_looks_every_few_seconds_and_at_once_when_you_come_back() {
    let (mut app, seen) = app();
    let asked = || seen.pulses.lock().unwrap().len();
    later(&mut app, 0);
    assert_eq!(asked(), 1);
    later(&mut app, 60_000);
    assert_eq!(asked(), 1, "one at a time");
    app.receive_pulse(Ok(Pulse::default()));
    later(&mut app, 1_000);
    assert_eq!(asked(), 1);
    later(&mut app, 1_000);
    assert_eq!(asked(), 2);
    app.look_live(false);
    app.receive_pulse(Ok(Pulse::default()));
    later(&mut app, 4_000);
    assert_eq!(asked(), 2, "slower beside another window");
    later(&mut app, 1_000);
    assert_eq!(asked(), 3);
    later(&mut app, 10 * 60_000);
    app.receive_pulse(Ok(Pulse::default()));
    later(&mut app, 20_000);
    assert_eq!(asked(), 3, "slow when you do not come back");
    app.look_live(true);
    later(&mut app, 0);
    assert_eq!(asked(), 4);
    app.receive_pulse(Err("offline".into()));
    later(&mut app, 9_000);
    assert_eq!(asked(), 4, "it waits after an error");
}

#[test]
fn a_changed_item_shows_at_once_and_only_once() {
    let (mut app, seen) = app();
    let mut item = app.items[0].clone();
    (item.rev, item.title) = (item.rev + 1, "Renamed in the browser".into());
    app.receive_pulse(Ok(Pulse { items: vec![item.clone()], ..Pulse::default() }));
    assert_eq!(app.items[0].title, "Renamed in the browser");
    assert_eq!(seen.homes.lock().unwrap().len(), 1);
    app.receive_pulse(Ok(Pulse { items: vec![item], ..Pulse::default() }));
    assert_eq!(seen.homes.lock().unwrap().len(), 1);
    assert!(seen.lists.lock().unwrap().is_empty(), "the same list still holds");
}

#[test]
fn a_new_item_or_a_new_state_reads_the_lists_once() {
    let (mut app, seen) = app();
    let mut item = app.items[0].clone();
    (item.id, item.rev) = (987_654, 1);
    app.receive_pulse(Ok(Pulse { items: vec![item.clone()], ..Pulse::default() }));
    assert_eq!(seen.lists.lock().unwrap().len(), 1);
    app.refreshing = false;
    app.receive_pulse(Ok(Pulse { items: vec![item], ..Pulse::default() }));
    assert_eq!(seen.lists.lock().unwrap().len(), 1);
}

#[test]
fn an_edit_that_is_not_saved_stays() {
    let (mut app, _) = app();
    app.show(Screen::Work, &mut Tx::default());
    app.select_item(0);
    app.draft.as_mut().unwrap().title = TextEdit::new("My words");
    let mut item = app.items[0].clone();
    (item.rev, item.title) = (item.rev + 1, "Their words".into());
    app.receive_pulse(Ok(Pulse { items: vec![item], ..Pulse::default() }));
    assert_eq!(app.draft.as_ref().unwrap().title.text, "My words");
}

#[test]
fn a_changed_pull_request_and_a_new_comment_show_at_once() {
    let (mut app, seen) = app();
    let pr = app.prs.iter().find(|p| p.status == PrStatus::Active).unwrap().clone();
    let looks = |title: &str, mark: u64, open: u32, talk: u64| {
        let mut fresh = pr.clone();
        fresh.title = title.into();
        Ok(Pulse {
            prs: Some(vec![(fresh, mark)]),
            threads: vec![Talked { key: pr.key(), open, latest: String::new(), mark: talk }],
            ..Pulse::default()
        })
    };
    app.receive_pulse(looks(&pr.title, 1, pr.open_threads, 1));
    assert!(seen.homes.lock().unwrap().is_empty(), "the first look only learns");
    app.receive_pulse(looks("New title", 2, 9, 2));
    let shown = app.prs.iter().find(|p| p.id == pr.id && p.org == pr.org).unwrap();
    assert_eq!((shown.title.as_str(), shown.open_threads), ("New title", 9));
    let homes = seen.homes.lock().unwrap();
    assert_eq!(homes.len(), 1);
    assert!(!homes[0].deep && homes[0].changed.contains(&(pr.org.clone(), pr.id)));
}

fn renamed(app: &App) -> xtstack_core::model::WorkItem {
    let mut item = app.items[0].clone();
    (item.rev, item.title) = (item.rev + 1, "Renamed in the browser".into());
    item
}

#[test]
fn a_refresh_that_started_before_the_change_does_not_undo_it() {
    let (mut app, _) = app();
    let old = xtstack_ui::demo::snapshot();
    let item = renamed(&app);
    app.receive_pulse(Ok(Pulse { items: vec![item.clone()], ..Pulse::default() }));
    app.receive_early(old.clone());
    app.receive(old);
    let shown = app.items.iter().find(|i| i.id == item.id && i.org == item.org).unwrap();
    assert_eq!((shown.rev, shown.title.as_str()), (item.rev, "Renamed in the browser"));
}

#[test]
fn an_old_reply_for_one_item_is_not_shown() {
    let (mut app, _) = app();
    let item = renamed(&app);
    let old = app.items[0].clone();
    app.adopt(item.clone());
    app.adopt(old);
    assert_eq!(app.items[0].rev, item.rev);
}

#[test]
fn a_vote_in_the_browser_is_not_a_vote_to_send() {
    let (mut app, _) = app();
    let index = app.prs.iter().position(|p| p.status == PrStatus::Active).unwrap();
    let key = app.pr_key(index);
    app.open_pr_key(&key);
    let pr = app.open_pr.clone().unwrap();
    let vote = if app.vote == Vote::Approved { Vote::Rejected } else { Vote::Approved };
    let look = |vote: Vote, mark: u64| {
        Ok(Pulse { prs: Some(vec![(PullRequest { my_vote: Some(vote), ..pr.clone() }, mark)]), ..Pulse::default() })
    };
    app.receive_pulse(look(app.old_vote(), 1));
    app.receive_pulse(look(vote, 2));
    assert_eq!((app.vote, app.old_vote()), (vote, vote));
    app.vote = Vote::Waiting;
    app.receive_pulse(look(Vote::NoVote, 3));
    assert_eq!((app.vote, app.old_vote()), (Vote::Waiting, Vote::NoVote), "your own choice stays");
}

#[test]
fn the_first_look_at_the_open_pull_request_finds_a_missed_comment() {
    let (mut app, seen) = app();
    let pr = app.prs.iter().find(|p| p.status == PrStatus::Active && p.threads_loaded).unwrap().clone();
    let talk = Talked { key: pr.key(), open: pr.open_threads + 5, latest: String::new(), mark: 1 };
    app.receive_pulse(Ok(Pulse { threads: vec![talk], ..Pulse::default() }));
    assert_eq!(app.prs.iter().find(|p| p.id == pr.id && p.org == pr.org).unwrap().open_threads, pr.open_threads + 5);
    assert_eq!(seen.homes.lock().unwrap().len(), 1);
}

#[test]
fn a_comment_during_an_overview_read_is_read_after_it() {
    let (mut app, _) = app();
    let index = app.prs.iter().position(|p| p.status == PrStatus::Active).unwrap();
    let key = app.pr_key(index);
    app.open_pr_key(&key);
    app.show(Screen::PrReview, &mut Tx::default());
    let reads: Asks<u32> = Asks::default();
    let asked = reads.clone();
    app.library.reader = Some(Arc::new(move |ticket, read| {
        if matches!(read, Read::Overview(_)) {
            asked.lock().unwrap().push(ticket);
        }
    }));
    app.need_overview();
    let key = app.open_pr.as_ref().unwrap().key();
    let talk =
        |mark: u64| Ok(Pulse { threads: vec![Talked { key: key.clone(), open: 1, latest: String::new(), mark }], ..Pulse::default() });
    app.receive_pulse(talk(1));
    app.receive_pulse(talk(2));
    assert_eq!(reads.lock().unwrap().len(), 1, "one at a time");
    let first = reads.lock().unwrap()[0];
    app.receive_read(first, Err("late".into()), &mut Tx::default());
    later(&mut app, 0);
    assert_eq!(reads.lock().unwrap().len(), 2);
}

#[test]
fn a_reader_in_trouble_waits_alone_and_focus_does_not_end_the_wait() {
    let (mut app, seen) = app();
    later(&mut app, 0);
    let slow = Trouble { reader: "a/one".into(), refused: false, items_only: false, retry_after: Some(300) };
    app.receive_pulse(Ok(Pulse { looked: vec![("b/two".into(), Some(1_800_000_000_000))], trouble: vec![slow], ..Pulse::default() }));
    app.look_live(false);
    app.look_live(true);
    later(&mut app, 0);
    let ask = seen.pulses.lock().unwrap().last().unwrap().clone();
    assert_eq!(seen.pulses.lock().unwrap().len(), 2, "the other reader goes on");
    assert_eq!(ask.skip, ["a/one"]);
    assert_eq!(ask.since_by.keys().collect::<Vec<_>>(), ["b/two"]);
    app.receive_pulse(Ok(Pulse::default()));
    later(&mut app, 301_000);
    assert!(seen.pulses.lock().unwrap().last().unwrap().skip.is_empty());
}

#[test]
fn edits_of_an_item_outside_the_lists_read_only_the_items_and_only_once() {
    let (mut app, seen) = app();
    let light: Asks<()> = Asks::default();
    let asked = light.clone();
    app.live.lister = Some(Arc::new(move |_| asked.lock().unwrap().push(())));
    let mut item = app.items[0].clone();
    item.id = 987_654;
    let prs = app.prs.len();
    for rev in 1..=5 {
        item.rev = rev;
        app.receive_pulse(Ok(Pulse { items: vec![item.clone()], ..Pulse::default() }));
        if rev == 1 {
            app.receive_items(Ok(ItemLists { items: xtstack_ui::demo::snapshot().work_items, ..ItemLists::default() }));
        }
    }
    assert_eq!((light.lock().unwrap().len(), seen.lists.lock().unwrap().len()), (1, 0));
    assert_eq!(app.prs.len(), prs, "the pull requests stay");
}

#[test]
fn a_list_that_is_not_complete_removes_nothing() {
    let (mut app, seen) = app();
    let pr = app.prs.iter().find(|p| p.status == PrStatus::Active).unwrap().clone();
    let org = pr.org.to_lowercase();
    app.receive_pulse(Ok(Pulse { prs: Some(vec![(pr, 1)]), whole: vec![org.clone()], ..Pulse::default() }));
    app.receive_pulse(Ok(Pulse { prs: Some(Vec::new()), ..Pulse::default() }));
    assert!(seen.lists.lock().unwrap().is_empty());
    app.receive_pulse(Ok(Pulse { prs: Some(Vec::new()), whole: vec![org], ..Pulse::default() }));
    assert_eq!(seen.lists.lock().unwrap().len(), 1);
}

#[test]
fn a_full_refresh_that_waits_for_a_dialog_reads_nothing_again_and_again() {
    let (mut app, seen) = app();
    let clears: Asks<()> = Asks::default();
    let cleared = clears.clone();
    app.freshen = Some(Arc::new(move || cleared.lock().unwrap().push(())));
    let pr = app.prs.iter().find(|p| p.status == PrStatus::Active).unwrap().clone();
    let org = pr.org.to_lowercase();
    app.receive_pulse(Ok(Pulse { prs: Some(Vec::new()), whole: vec![org.clone()], ..Pulse::default() }));
    app.show_keys = true;
    app.receive_pulse(Ok(Pulse { prs: Some(vec![(pr, 1)]), whole: vec![org], ..Pulse::default() }));
    for _ in 0..30 {
        app.receive_home(Err("done".into()));
        app.receive_pulse(Ok(Pulse::default()));
        later(&mut app, 3_000);
    }
    let count = |asks: &Asks<()>| asks.lock().unwrap().len();
    let about = seen.homes.lock().unwrap().iter().filter(|ask| !ask.deep).count();
    assert!(about <= 1 && count(&clears) == 0 && count(&seen.lists) == 0, "{about} {}", count(&clears));
    app.show_keys = false;
    later(&mut app, 0);
    assert_eq!((count(&clears), count(&seen.lists)), (1, 1));
}

#[test]
fn a_reader_that_does_not_answer_keeps_its_items_and_starts_no_large_read() {
    let (mut app, seen) = app();
    app.dash.loader = None;
    let light: Asks<Vec<String>> = Asks::default();
    let asked = light.clone();
    app.live.lister = Some(Arc::new(move |skip| asked.lock().unwrap().push(skip)));
    let (org, project) = (app.items[0].org.clone(), app.items[0].project.clone());
    let old = app.listed;
    let items: Vec<_> = xtstack_ui::demo::snapshot().work_items.into_iter().filter(|i| i.org != org || i.project != project).collect();
    assert!(!items.is_empty() && items.len() < old);
    app.receive_items(Ok(ItemLists { items, missing: vec![(org, project)], again: true }));
    assert_eq!(app.listed, old);
    app.receive_items(Err("offline".into()));
    assert_eq!(app.listed, old);
    later(&mut app, 0);
    assert!(light.lock().unwrap().is_empty(), "not at once");
    later(&mut app, 30_000);
    assert_eq!((light.lock().unwrap().len(), seen.lists.lock().unwrap().len()), (1, 0));
}

#[test]
fn new_item_lists_leave_the_filter_alone() {
    let (mut app, _) = app();
    (app.work_filter.people_open, app.work_filter.people_query) = (true, "ann".into());
    let first = key_of(&app.items[0].org, app.items[0].id);
    app.work_filter.keys = Some([first].into());
    app.receive_items(Ok(ItemLists { items: xtstack_ui::demo::snapshot().work_items, ..ItemLists::default() }));
    assert!(app.work_filter.people_open && app.work_filter.people_query == "ann");
    assert_eq!(app.work_filter.keys.as_ref().unwrap().len(), 1);
}

#[test]
fn a_return_to_the_window_ends_the_wait_after_a_network_error() {
    let (mut app, seen) = app();
    later(&mut app, 0);
    let trouble = |reader: &str, refused: bool| Trouble { reader: reader.into(), refused, items_only: false, retry_after: None };
    app.receive_pulse(Ok(Pulse { trouble: vec![trouble("a/one", false), trouble("b/two", true)], failed: true, ..Pulse::default() }));
    app.look_live(true);
    later(&mut app, 0);
    assert_eq!(seen.pulses.lock().unwrap().last().unwrap().skip, ["b/two"]);
}

#[test]
fn a_new_item_of_a_reader_that_waits_is_listed_when_the_wait_ends() {
    let run = |refused: bool| {
        let (mut app, _) = app();
        app.dash.loader = None;
        later(&mut app, 0);
        let light: Asks<Vec<String>> = Asks::default();
        let asked = light.clone();
        app.live.lister = Some(Arc::new(move |skip| asked.lock().unwrap().push(skip)));
        let mut item = app.items[0].clone();
        (item.id, item.rev) = (987_654, 1);
        let trouble = Trouble { reader: "a/one".into(), refused, items_only: false, retry_after: (!refused).then_some(60) };
        app.receive_pulse(Ok(Pulse { items: vec![item.clone()], trouble: vec![trouble], ..Pulse::default() }));
        let answer = |app: &mut App| {
            app.receive_items(Ok(ItemLists {
                items: app.items[..app.listed].to_vec(),
                missing: vec![("a".into(), String::new())],
                again: false,
            }))
        };
        answer(&mut app);
        later(&mut app, 59_000);
        assert_eq!(*light.lock().unwrap(), [["a/one"]], "not before the end");
        item.id += 1;
        app.receive_pulse(Ok(Pulse { items: vec![item], ..Pulse::default() }));
        assert_eq!(light.lock().unwrap().len(), 2, "a change elsewhere does not wait");
        answer(&mut app);
        for _ in 0..60 {
            later(&mut app, 4_000);
            app.receive_items(Ok(ItemLists { items: app.items[..app.listed].to_vec(), ..ItemLists::default() }));
        }
        let asked = light.lock().unwrap().clone();
        asked
    };
    let asked = run(false);
    assert_eq!(asked.len(), 3);
    assert!(asked[2].is_empty(), "now it is asked too");
    assert_eq!(run(true).len(), 2, "a refused reader is not asked again and again");
}
