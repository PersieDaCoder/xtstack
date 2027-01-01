mod support;

use std::sync::{Arc, Mutex};

use rune::{Key, Mods};
use support::Page;
use xtstack_core::ado_http::client::{AdoError, ErrorKind};
use xtstack_core::data::read_dispatch::{Data, Read};
use xtstack_core::data::write_dispatch::{Receipt, Row, Write};
use xtstack_core::data::write_edits::{FieldEdit, FieldValue, ItemRel, LinkEdit, Spot, Upload, field};
use xtstack_core::data::write_errors::WriteError;
use xtstack_core::html::mention;
use xtstack_core::model::{FileRef, Hours, KindInfo, Person, Project, WorkItem};
use xtstack_ui::app::{App, Mode, Pad, Screen};
use xtstack_ui::demo;

const ME: &str = "alex.demo@example.com";

thread_local! {
    static SENT: Arc<Mutex<Vec<(u32, Write)>>> = Arc::default();
    static ASKED: Arc<Mutex<Vec<(u32, Read)>>> = Arc::default();
}

fn live() -> App {
    let mut app = App::empty(Mode::Live);
    app.receive(demo::snapshot());
    app.keyring.book = demo::book();
    app.keyring.loaded = true;
    for (org, project) in [("north-demo", "orchard"), ("river-demo", "lantern"), ("summit-demo", "compass")] {
        let kinds: Vec<KindInfo> = ["User Story", "Task", "Bug", "Feature", "Epic"].map(demo::kind).into();
        app.library.kinds.insert((org.into(), project.into()), kinds);
    }
    app.screen = Screen::Work;
    let (sent, asked) = (SENT.with(Clone::clone), ASKED.with(Clone::clone));
    app.out.writer = Some(Arc::new(move |ticket, write, _| sent.lock().unwrap().push((ticket, write))));
    app.library.reader = Some(Arc::new(move |ticket, read| asked.lock().unwrap().push((ticket, read))));
    app.item_loader = Some(Arc::new(|_| {}));
    app
}

fn feed(page: &mut Page) {
    loop {
        let asked: Vec<(u32, Read)> = ASKED.with(|a| a.lock().unwrap().drain(..).collect());
        if asked.is_empty() {
            return;
        }
        for (ticket, read) in asked {
            page.rt.update(|s, tx| {
                let data = demo::read(s, &read);
                s.receive_read(ticket, data, tx);
            });
        }
        page.settle();
    }
}

fn page() -> Page {
    SENT.with(|s| s.lock().unwrap().clear());
    ASKED.with(|s| s.lock().unwrap().clear());
    let mut page = Page::new(live, true);
    feed(&mut page);
    page
}

fn open(page: &mut Page, fits: impl Fn(&WorkItem) -> bool) -> WorkItem {
    let at = page.rt.state.items.iter().position(fits).unwrap();
    page.rt.update(|s, _| s.open_item(at));
    let item = page.rt.state.items[at].clone();
    page.rt.update(|s, _| {
        let detail = demo::item_detail(&s.items[..s.listed], &item);
        s.receive_item(&item.org, item.id, Ok(detail));
    });
    page.settle();
    feed(page);
    item
}

fn sent() -> Vec<Write> {
    SENT.with(|s| s.lock().unwrap().iter().map(|s| s.1.clone()).collect())
}

fn last() -> Write {
    sent().pop().expect("nothing was sent")
}

fn answer(page: &mut Page, result: Result<Receipt, WriteError>) {
    let ticket = SENT.with(|s| s.lock().unwrap().last().unwrap().0);
    page.rt.update(|s, tx| s.receive_write(ticket, result, tx));
    page.settle();
}

fn refused(unsure: bool) -> WriteError {
    WriteError::Ado(Box::new(AdoError {
        kind: ErrorKind::Network,
        status: None,
        account: "alex".into(),
        org: "north-demo".into(),
        key: "work".into(),
        operation: "save",
        target: "item".into(),
        hint: "no reply".into(),
        retry_after: None,
        unsure,
    }))
}

fn place(item: &WorkItem) -> Project {
    Project { org: item.org.clone(), project: item.project.clone(), account: ME.into() }
}

fn spot(item: &WorkItem) -> Spot {
    Spot { place: place(item), id: item.id }
}

fn reach(page: &mut Page, key: &str) {
    page.rt.update(|_, tx| tx.scroll_into_view(key.to_owned()));
    page.settle();
    page.click(key);
}

fn pick(page: &mut Page, chooser: &str, words: &str) {
    reach(page, &format!("{chooser}-trigger"));
    page.typed(words);
    feed(page);
    page.press(Key::Down, Mods::default());
    page.press(Key::Enter, Mods::default());
}

fn send_changes(page: &mut Page) -> xtstack_core::data::write_edits::ItemPatch {
    page.click("review-changes");
    page.click("review-confirm");
    let Write::Update(patch) = last() else { panic!("{:?}", last()) };
    patch
}

fn mine(item: &WorkItem) -> bool {
    item.kind == "Task" && item.state == "Active" && item.id.is_multiple_of(2)
}

#[test]
fn the_pickers_send_person_sprint_area_tag_priority_and_a_list_field() {
    let mut page = page();
    let item = open(&mut page, mine);
    pick(&mut page, "pick-assignee", "Kim");
    pick(&mut page, "pick-sprint", "Sprint 43");
    pick(&mut page, "pick-area", "Api");
    pick(&mut page, "pick-priority", "1");
    pick(&mut page, "pick-tag", "brand-new");
    pick(&mut page, "pick-extra-0", "Testing");
    let patch = send_changes(&mut page);
    let kim = demo::person("Kim Example");
    let mut tags: Vec<String> = item.tags.split(';').map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).collect();
    tags.push("brand-new".into());
    let wanted = [
        FieldEdit::assignee(Some(kim)),
        FieldEdit::text(field::ITERATION, &format!("{}\\Sprint 43", item.project)),
        FieldEdit::text(field::AREA, &format!("{}\\Api", item.project)),
        FieldEdit::tags(&tags),
        FieldEdit::new(field::PRIORITY, Some(FieldValue::Number(1.0))),
        FieldEdit::text(field::ACTIVITY, "Testing"),
    ];
    assert_eq!((patch.place.clone(), patch.id, patch.rev, patch.links.len()), (place(&item), item.id, item.rev, 0));
    assert_eq!(patch.edits.len(), wanted.len(), "{:?}", patch.edits);
    for edit in wanted {
        assert!(patch.edits.contains(&edit), "{edit:?} is not in {:?}", patch.edits);
    }
}

#[test]
fn a_sign_in_name_works_when_the_people_search_is_refused() {
    let mut page = page();
    open(&mut page, mine);
    reach(&mut page, "pick-assignee-trigger");
    page.typed("new.person@example.com");
    let asked: Vec<u32> = ASKED.with(|a| a.lock().unwrap().drain(..).map(|a| a.0).collect());
    for ticket in asked {
        page.rt.update(|s, tx| s.receive_read(ticket, Err("401".into()), tx));
    }
    page.settle();
    page.press(Key::Down, Mods::default());
    page.press(Key::Enter, Mods::default());
    let patch = send_changes(&mut page);
    assert_eq!(
        patch.edits,
        [FieldEdit::assignee(Some(Person {
            id: String::new(),
            name: "new.person@example.com".into(),
            unique: "new.person@example.com".into()
        }))]
    );
}

#[test]
fn a_new_parent_and_links_go_out_with_the_update() {
    let mut page = page();
    let item = open(&mut page, mine);
    let key = page.rt.state.selected.clone().unwrap();
    let known = page
        .rt
        .state
        .items
        .iter()
        .map(|i| i.id)
        .find(|id| {
            *id != item.id
                && !page.rt.state.details[&key]
                    .links
                    .iter()
                    .any(|l| matches!(&l.target, xtstack_core::model::LinkTarget::Item(t) if t.id == *id))
        })
        .expect("no known item to link");
    pick(&mut page, "pick-parent", "987654");
    reach(&mut page, "link-add");
    page.typed(&known.to_string());
    page.press(Key::Enter, Mods::default());
    reach(&mut page, "link-add");
    page.typed("https://example.com/notes");
    reach(&mut page, "link-ok");
    let remove = page.all().into_iter().filter_map(|e| e.key).find(|k| k.starts_with("link-") && k.ends_with("-remove")).unwrap();
    reach(&mut page, &remove);
    assert!(page.says("Will be removed"));
    let patch = send_changes(&mut page);
    assert_eq!((patch.id, patch.edits.len()), (item.id, 0));
    assert_eq!(patch.links[0], LinkEdit::Parent(Some(987_654)));
    assert!(patch.links.contains(&LinkEdit::Item { rel: ItemRel::Related, id: known }));
    assert!(patch.links.contains(&LinkEdit::Web { url: "https://example.com/notes".into(), comment: String::new() }));
    assert!(patch.links.iter().any(|l| matches!(l, LinkEdit::Remove { .. })) && patch.links.len() == 4, "{:?}", patch.links);
}

#[test]
fn a_wrong_link_says_what_to_enter() {
    let mut page = page();
    let item = open(&mut page, mine);
    reach(&mut page, "link-add");
    page.typed("not a link");
    reach(&mut page, "link-ok");
    assert!(page.under("notice").contains("Enter an ID"));
    page.rt.update(|s, _| s.linker.as_mut().unwrap().text.replace_text(item.id.to_string()));
    reach(&mut page, "link-ok");
    assert!(page.under("notice").contains("cannot link to itself"));
    assert!(page.rt.state.draft.as_ref().unwrap().links.is_empty());
}

#[test]
fn a_pull_request_url_links_the_item_as_the_code_account() {
    let mut page = page();
    let item = open(&mut page, mine);
    let pr = page.rt.state.prs.iter().find(|p| p.org == item.org).unwrap().clone();
    reach(&mut page, "link-add");
    let url = xtstack_ui::app::pr_url(&pr);
    page.rt.update(|s, _| s.linker.as_mut().unwrap().text.replace_text(&url));
    reach(&mut page, "link-ok");
    page.click("plan-confirm");
    let Write::LinkItems { pr: key, add, remove, before } = last() else { panic!("{:?}", last()) };
    assert_eq!((key.id, key.place.account.as_str()), (pr.id, "robin.demo@example.com"));
    assert_eq!((add, remove.len(), before.len()), (vec![spot(&item)], 0, 0));
}

fn write_comment(page: &mut Page, text: &str) {
    page.click("comment-new");
    page.typed(text);
}

#[test]
fn a_comment_is_reviewed_sent_and_kept_until_it_is_saved() {
    let mut page = page();
    let item = open(&mut page, mine);
    assert!(page.disabled("comment-add"));
    write_comment(&mut page, "Done on SIT");
    page.press(Key::Enter, Mods::default());
    assert!(!page.has("plan-dialog") && sent().is_empty());
    page.press(Key::Backspace, Mods::default());
    page.click("comment-add");
    assert!(
        page.under("plan-dialog").contains(&format!("Writing as {ME} to {}", item.org))
            && page.under("plan-dialog").contains("Done on SIT")
    );
    page.press(Key::Enter, Mods::default());
    assert!(sent().is_empty());
    page.cmd(Key::Enter);
    assert_eq!(last(), Write::Comment { spot: spot(&item), html: "<p>Done on SIT</p>".into() });
    answer(&mut page, Err(refused(false)));
    assert!(page.has("send-error"));
    page.click("plan-cancel");
    assert_eq!(page.rt.state.talk().unwrap().text.text.trim(), "Done on SIT");
    page.click("comment-add");
    page.click("plan-confirm");
    let comment = page.rt.state.forms.values().next().unwrap().comments.first().cloned();
    let made = xtstack_core::model::ItemComment {
        id: 1,
        version: 1,
        author: demo::person("Alex Demo"),
        html: "<p>Done on SIT</p>".into(),
        source: None,
        mine: true,
        when: "2026-12-26T00:00:00Z".into(),
    };
    answer(&mut page, Ok(Receipt::Comment(comment.unwrap_or(made))));
    assert!(page.rt.state.talk().is_none_or(|t| t.text.text.trim().is_empty()));
}

#[test]
fn own_comments_can_be_changed_and_deleted_and_others_cannot() {
    let mut page = page();
    let item = open(&mut page, |i| demo::item_detail(&demo::snapshot().work_items, i).comments.len() == 3);
    let key = page.rt.state.selected.clone().unwrap();
    let comments = page.rt.state.forms[&key].comments.clone();
    let at = comments.iter().position(|c| c.mine).unwrap();
    assert_eq!(page.all().iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("comment-change-"))).count(), 1);
    page.click(&format!("comment-change-{at}"));
    page.typed("X");
    page.click_scrolled("comment-save");
    page.click("plan-confirm");
    let Write::EditComment { spot: at_item, comment, version, html } = last() else { panic!("{:?}", last()) };
    assert_eq!((at_item, comment, version), (spot(&item), comments[at].id, 1));
    assert!(html.contains('X') && html.contains("<li>Update the filter</li>"), "{html}");
    answer(&mut page, Err(refused(false)));
    page.click("plan-cancel");
    page.click("comment-cancel");
    page.click(&format!("comment-delete-{at}"));
    assert!(page.under("plan-warn").contains("does not come back"));
    page.click("plan-confirm");
    assert_eq!(last(), Write::DeleteComment { spot: spot(&item), comment: comments[at].id });
}

#[test]
fn a_mention_sends_the_id_of_the_person() {
    let mut page = page();
    let item = open(&mut page, mine);
    write_comment(&mut page, "Hi ");
    pick(&mut page, "mention-comment-new", "Kim");
    page.click("comment-add");
    page.click("plan-confirm");
    let Write::Comment { spot: at, html } = last() else { panic!("{:?}", last()) };
    let kim = demo::person("Kim Example");
    assert_eq!(at, spot(&item));
    assert!(html.contains(&mention(&kim.id, &kim.name)), "{html}");
}

fn shot() -> Arc<[u8]> {
    Arc::from(&include_bytes!("../src/demo/shot.png")[..])
}

fn paste(page: &mut Page) {
    page.rt.update(|s, _| {
        let id = s.add_shot("shot.png", shot());
        s.pad_mut(Pad::Comment).unwrap().insert_pill(id, "shot.png");
    });
    page.settle();
}

#[test]
fn a_pasted_picture_is_uploaded_first_and_only_once() {
    let mut page = page();
    let item = open(&mut page, mine);
    write_comment(&mut page, "See ");
    paste(&mut page);
    page.click("comment-add");
    page.click("plan-confirm");
    assert_eq!(last(), Write::UploadFile { place: place(&item), file: Upload { name: "shot.png".into(), bytes: shot(), url: None } });
    let url = format!("https://dev.azure.com/{}/_apis/wit/attachments/1?fileName=shot.png", item.org);
    answer(&mut page, Ok(Receipt::File(FileRef { url: url.clone(), name: "shot.png".into(), size: 1 })));
    let Write::Comment { html, .. } = last() else { panic!("{:?}", last()) };
    assert!(html.contains(&url) && !html.contains("local:"), "{html}");
    answer(&mut page, Err(refused(false)));
    page.click("plan-confirm");
    assert_eq!(sent().iter().filter(|w| matches!(w, Write::UploadFile { .. })).count(), 1);
    assert_eq!(sent().len(), 3);
}

#[test]
fn a_comment_picture_is_read_and_shown_in_the_item() {
    let mut page = page();
    let at = page.rt.state.items.iter().position(|i| demo::item_detail(&demo::snapshot().work_items, i).comments.len() == 3).unwrap();
    page.rt.update(|s, _| s.open_item(at));
    let item = page.rt.state.items[at].clone();
    let detail = demo::item_detail(&demo::snapshot().work_items, &item);
    page.rt.update(|s, _| s.receive_item(&item.org, item.id, Ok(detail)));
    page.settle();
    let id = "0f0f0f0f-0000-1111-2222-333333333333";
    let placeholder = format!("<p>Evidence:</p><img src=\"\u{0006}/{id}?fileName=shot.png\" alt=\"Evidence screenshot\">");
    let body = xtstack_core::html::resolve_attachments(&placeholder, &item.org, &item.project);
    let url = format!("https://dev.azure.com/{}/{}/_apis/wit/attachments/{id}?fileName=shot.png", item.org, item.project);
    let asked: Vec<(u32, Read)> = ASKED.with(|a| a.lock().unwrap().drain(..).collect());
    for (ticket, read) in asked {
        page.rt.update(|s, tx| {
            let mut data = demo::read(s, &read);
            if let Ok(Data::Form(form)) = &mut data {
                form.comments[0].html.clone_from(&body);
            }
            s.receive_read(ticket, data, tx);
        });
    }
    page.settle();
    let asked: Vec<(u32, Read)> = ASKED.with(|a| a.lock().unwrap().clone());
    assert!(
        asked.iter().any(|(_, r)| matches!(r, Read::File { place, url: u, .. } if u == &url && place.org == item.org)),
        "the comment picture is read: {asked:?}"
    );
    feed(&mut page);
    for _ in 0..200 {
        page.settle();
        if page.rt.state.picture(&url).is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(page.rt.state.picture(&url).is_some(), "the comment picture is decoded");
    reach(&mut page, "comment-0");
    assert!(
        page.all().iter().any(|e| e.role == "img" && e.label.as_deref() == Some("Evidence screenshot")),
        "the comment picture is shown"
    );
    assert!(!page.says("Picture"), "the missing-picture fallback is gone");
}

#[test]
fn a_failed_upload_sends_no_comment_and_keeps_the_text() {
    let mut page = page();
    open(&mut page, mine);
    write_comment(&mut page, "See ");
    paste(&mut page);
    page.click("comment-add");
    page.click("plan-confirm");
    answer(&mut page, Err(refused(true)));
    assert!(page.under("send-error").contains("nothing was saved"));
    assert!(sent().iter().all(|w| matches!(w, Write::UploadFile { .. })));
    page.click("plan-cancel");
    assert!(page.rt.state.talk().unwrap().text.text.contains("See"));
}

#[test]
fn files_are_attached_through_a_review_and_only_the_rest_is_sent_again() {
    let mut page = page();
    let item = open(&mut page, mine);
    let dir = std::env::temp_dir().join(format!("xtstack-files-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("log.txt");
    std::fs::write(&path, b"DEMO log").unwrap();
    page.rt.update(|s, _| s.attach_paths(std::slice::from_ref(&path)));
    page.settle();
    assert!(page.under("plan-dialog").contains("log.txt, 1 KB"));
    page.click("plan-confirm");
    let file = Upload { name: "log.txt".into(), bytes: Arc::from(&b"DEMO log"[..]), url: None };
    assert_eq!(last(), Write::AttachFiles { spot: spot(&item), rev: item.rev, files: vec![file.clone()] });
    let half = Upload { url: Some("https://dev.azure.com/x".into()), ..file };
    answer(&mut page, Err(WriteError::NotAttached { files: vec![half.clone()], cause: Box::new(refused(false)) }));
    page.click("plan-confirm");
    assert_eq!(last(), Write::AttachFiles { spot: spot(&item), rev: item.rev, files: vec![half] });
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_file_is_removed_with_the_update() {
    let mut page = page();
    let item = open(&mut page, mine);
    let url = page.rt.state.forms[&page.rt.state.selected.clone().unwrap()].files[0].url.clone();
    page.rt.update(|_, tx| tx.scroll_into_view("file-remove-0".to_owned()));
    page.settle();
    page.click("file-remove-0");
    let patch = send_changes(&mut page);
    assert_eq!((patch.id, patch.links), (item.id, vec![LinkEdit::Remove { rel: "AttachedFile".into(), url }]));
}

#[test]
fn a_story_is_broken_down_in_one_write_and_a_retry_sends_the_rest() {
    let mut page = page();
    let story = open(&mut page, |i| i.kind == "User Story" && i.state != "Closed");
    page.click("break-down");
    assert!(page.disabled("split-review"));
    page.typed("FE: list");
    page.click("split-hours-0");
    page.typed("6");
    page.click("split-title-1");
    page.typed("BE: api");
    page.click("split-review");
    assert!(!page.has("plan-dialog") && page.under("split-dialog").contains("Task 2 needs an estimate"));
    page.click("split-hours-1");
    page.typed("1.5");
    page.click("split-done-1");
    page.typed("Tests pass");
    page.cmd(Key::Enter);
    assert!(page.under("plan-dialog").contains(&format!("Writing as {ME}")));
    page.click("plan-confirm");
    let Write::Create { place: at, items, before } = last() else { panic!("{:?}", last()) };
    assert_eq!((at, items.len(), before.len()), (place(&story), 2, 0));
    let person = FieldEdit::assignee(Some(Person { id: String::new(), name: "Alex Demo".into(), unique: ME.into() }));
    let edits = |hours: f64, tag: &str| {
        vec![
            FieldEdit::text(field::ITERATION, &story.iteration),
            FieldEdit::text(field::AREA, &story.area),
            person.clone(),
            FieldEdit::hours(field::ESTIMATE, Hours::new(hours)),
            FieldEdit::hours(field::REMAINING, Hours::new(hours)),
            FieldEdit::tags(&[tag.to_owned()]),
        ]
    };
    assert_eq!((items[0].title.as_str(), items[0].kind.as_str(), items[0].parent), ("FE: list", "Task", Some(story.id)));
    assert_eq!((&items[0].edits, &items[1].edits), (&edits(6.0, "FE"), &edits(1.5, "BE")));
    assert!(items[1].description.contains("Tests pass"));
    let made = WorkItem { id: 990_001, rev: 1, title: "FE: list".into(), kind: "Task".into(), ..story.clone() };
    answer(&mut page, Ok(Receipt::Items(vec![Row::Done(made), Row::Failed(refused(false))])));
    assert!(page.under("plan-dialog").contains("1 of 2 are saved"));
    page.click("plan-confirm");
    let Write::Create { items: again, before, .. } = last() else { panic!("{:?}", last()) };
    assert_eq!(again.len(), 2);
    assert!(matches!(before[0], Row::Done(_)) && matches!(before[1], Row::Failed(_)));
    answer(&mut page, Err(refused(false)));
    page.click("plan-cancel");
    let titles: Vec<String> =
        page.rt.state.split.as_ref().unwrap().rows.iter().filter(|r| !r.is_empty()).map(|r| r.title.text.clone()).collect();
    assert_eq!(titles, ["BE: api"]);
}

#[test]
fn marked_items_change_in_one_review() {
    let mut page = page();
    let picked: Vec<usize> = page
        .rt
        .state
        .items
        .iter()
        .enumerate()
        .filter(|(_, i)| {
            i.org == "north-demo"
                && i.kind == "Task"
                && i.state == "Active"
                && !i.iteration.ends_with("43")
                && i.remaining_work != Hours::new(2.0)
        })
        .map(|(n, _)| n)
        .take(2)
        .collect();
    let items: Vec<WorkItem> = picked.iter().map(|&i| page.rt.state.items[i].clone()).collect();
    for &at in &picked {
        page.rt.update(|s, tx| {
            s.select_item(at);
            s.focus_screen(tx);
        });
        page.settle();
        page.press(Key::Text("x".into()), Mods::default());
    }
    assert!(page.under("marks").contains("2 selected"));
    page.click("marks-change");
    assert!(page.disabled("many-review"));
    pick(&mut page, "many-sprint", "Sprint 43");
    page.click("many-remaining");
    page.typed("2");
    page.click("many-review");
    assert!(items.iter().all(|i| page.under("plan-dialog").contains(&i.id.to_string())));
    page.click("plan-confirm");
    let Write::UpdateMany { patches, before } = last() else { panic!("{:?}", last()) };
    assert_eq!((patches.len(), before.len()), (2, 0));
    for patch in &patches {
        let item = items.iter().find(|i| i.id == patch.id).unwrap();
        assert_eq!((patch.place.clone(), patch.rev), (place(item), item.rev));
        assert_eq!(patch.edits.len(), 2, "{:?}", patch.edits);
        assert!(
            patch.edits.contains(&FieldEdit::text(field::ITERATION, "Orchard\\Sprint 43"))
                && patch.edits.contains(&FieldEdit::hours(field::REMAINING, Hours::new(2.0))),
            "{:?}",
            patch.edits
        );
    }
    let rows: Vec<Row<WorkItem>> =
        patches.iter().map(|p| Row::Done(WorkItem { rev: p.rev + 1, ..items.iter().find(|i| i.id == p.id).unwrap().clone() })).collect();
    answer(&mut page, Ok(Receipt::Items(rows)));
    assert!(!page.has("plan-dialog") && !page.has("many-dialog") && !page.has("marks"));
}

#[test]
fn marks_in_two_projects_do_not_open_the_dialog() {
    let mut page = page();
    page.rt.update(|s, _| {
        let a = s.items.iter().position(|i| i.org == "north-demo").unwrap();
        let b = s.items.iter().position(|i| i.org == "river-demo").unwrap();
        for at in [a, b] {
            let key = s.item_key(at);
            s.flip_mark(&key);
        }
        s.open_many();
    });
    page.settle();
    assert!(page.under("notice").contains("different projects") && !page.has("many-dialog"));
}
