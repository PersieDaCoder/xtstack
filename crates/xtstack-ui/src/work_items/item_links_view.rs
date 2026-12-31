use rune::{El, Tx, col, row};
use rune_kit::{Kit, TextInput};
use xtstack_core::connectors::provider::Provider;
use xtstack_core::data::write_edits::{ItemRel, LinkEdit};
use xtstack_core::model::{ItemLink, ItemRef, LinkTarget, Relation};

use crate::app::App;
use crate::shell::urls::repo_url;
use crate::widgets::browse::browse;
use crate::widgets::controls::{Look, Picker, dot, field, note, picker, picture, pill, section_title, status, words};
use crate::widgets::theme::{space, tone};
use crate::widgets::type_styles::{body_style, data_style};
use crate::work_items::item_comments_view::small;
use crate::work_items::item_detail_view::section;
use crate::work_items::item_draft_state::{RELS, link_name, rel_name};
use crate::work_items::item_links_state::size_text;

pub(crate) fn files(s: &App, k: &Kit, index: usize) -> El {
    let t = tone(k.dark);
    let Some(form) = s.form_of(index) else {
        return col();
    };
    let takes_files = s.can_write() && Provider::of(&s.items[index].org).abilities().files;
    if form.files.is_empty() {
        let mut line = row()
            .key("item-files")
            .w_full()
            .min_h(28.0)
            .gap(space::MD)
            .flex_wrap()
            .items_center()
            .child(section_title("Files", t.ink))
            .child(words("0", data_style(), t.second))
            .child(note(k, "No files."))
            .child(row().grow(1.0));
        if takes_files {
            let paste =
                pill(k, "Paste a screenshot", Look::Quiet).on_press(|s: &mut App, tx: &mut Tx| s.paste_file(tx)).build(k).key("file-paste");
            let attach =
                pill(k, "Attach files", Look::Quiet).on_press(|s: &mut App, tx: &mut Tx| s.choose_files(tx)).build(k).key("file-attach");
            line = line.child(attach).child(paste);
        }
        return line.on_drop_files(|s: &mut App, paths, _| s.attach_paths(paths));
    }
    let mut out = section(k, "Files", Some(form.files.len().to_string()), "item-files");
    let count = form.files.len();
    for (i, file) in form.files.iter().enumerate() {
        let gone = s.is_removing(&file.url);
        let (url, name, open) = (file.url.clone(), file.name.clone(), file.url.clone());
        let mut line = row()
            .w_full()
            .min_h(28.0)
            .gap(space::MD)
            .items_center()
            .child(
                col()
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .child(words(file.name.clone(), body_style(), if gone { t.second } else { t.ink }).truncate()),
            )
            .child(words(if gone { "Will be removed".to_owned() } else { size_text(file.size) }, data_style(), t.second))
            .child(small(k, "Open", format!("file-open-{i}"), format!("Open {}", file.name), move |s, tx| browse(s, tx, &open)))
            .child(small(k, "Save", format!("file-save-{i}"), format!("Save {}", file.name), move |s, tx| s.save_file(&url, &name, tx)));
        if s.can_write() {
            let url = file.url.clone();
            line = line.child(small(
                k,
                if gone { "Keep" } else { "Remove" },
                format!("file-remove-{i}"),
                format!("{} {}", if gone { "Keep" } else { "Remove" }, file.name),
                move |s, _| s.flip_link("AttachedFile", &url),
            ));
        }
        // The last file in a read-only list closes on the section rule below it, so it draws no line.
        let block = col()
            .key(format!("file-{i}"))
            .w_full()
            .gap(space::SM)
            .pb(space::DENSE)
            .child(line)
            .children(s.picture(&file.url).map(|p| picture(p, 320.0, 200.0, &file.name)));
        let last_read_only = i + 1 == count && !takes_files;
        out = out.child(if last_read_only { block } else { block.border_sides([0.0, 0.0, 1.0, 0.0], t.hairline) });
    }
    if !takes_files {
        return out;
    }
    let paste = pill(k, "Paste a screenshot", Look::Quiet).on_press(|s: &mut App, tx: &mut Tx| s.paste_file(tx)).build(k).key("file-paste");
    let attach = pill(k, "Attach files", Look::Quiet).on_press(|s: &mut App, tx: &mut Tx| s.choose_files(tx)).build(k).key("file-attach");
    out.child(row().w_full().gap(space::XS).items_center().child(attach).child(paste))
        .child(note(k, "You can also drop files here."))
        .on_drop_files(|s: &mut App, paths, _| s.attach_paths(paths))
}

fn reference(k: &Kit, key: String, target: &ItemRef, relation: Option<&str>) -> El {
    let t = tone(k.dark);
    let title = if target.title.is_empty() { "Open to read".to_owned() } else { target.title.clone() };
    let kind = if target.kind.is_empty() { "Work item" } else { &target.kind };
    let about = match relation {
        Some(relation) => format!("{relation} \u{00B7} {kind} {}", target.id),
        None => format!("{kind} {}", target.id),
    };
    let mut second =
        row().w_full().gap(space::MD).items_center().child(words(about.clone(), body_style(), t.second)).child(row().grow(1.0));
    if !target.state.is_empty() {
        second = second.child(status(k, &target.state));
    }
    let wanted = target.clone();
    pressable(k, key, format!("{title} {about} {}", target.state))
        .on_press(move |s: &mut App| s.follow(&wanted))
        .child(words(title, body_style(), t.ink).wrap())
        .child(second)
}

/// A flat hairline row in the sidebar: no box, no rounded card; hover tints the row.
fn pressable(k: &Kit, key: String, name: String) -> El {
    let t = tone(k.dark);
    col()
        .key(key)
        .w_full()
        .py(space::DENSE)
        .gap(space::XS)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
        .hover_fill(t.ink.alpha(0.05))
        .role("button")
        .label(name.trim().to_owned())
        .focusable(true)
}

fn link(s: &App, k: &Kit, i: usize, org: &str, link: &ItemLink) -> El {
    let t = tone(k.dark);
    let key = format!("link-{i}");
    let two_lines = |shell: El, title: String| {
        shell.child(words(title, body_style(), t.ink).wrap()).child(words(link.relation.clone(), body_style(), t.second))
    };
    let plain = || col().key(key.clone()).w_full().py(space::DENSE).gap(space::XS).border_sides([0.0, 0.0, 1.0, 0.0], t.hairline);
    match &link.target {
        LinkTarget::Item(target) => reference(k, key, target, Some(&link.relation)),
        LinkTarget::PullRequest { project, repo, id } => {
            let known = s.known_pr(org, *id).map(|at| (s.pr_key(at), s.prs[at].title.clone()));
            let title = known.as_ref().map_or_else(|| format!("Pull request {id}"), |(_, title)| format!("{id} {title}"));
            let (open, url) = (known.map(|(key, _)| key), repo_url(org, project, repo, &format!("pullrequest/{id}")));
            let shell = pressable(k, key, format!("{title} {}", link.relation)).on_press(move |s: &mut App, tx: &mut Tx| match &open {
                Some(key) => s.open_pr_key(key),
                None => browse(s, tx, &url),
            });
            two_lines(shell, title)
        }
        LinkTarget::Commit { project, repo, sha } => {
            let title = format!("Commit {}", sha.get(..8).unwrap_or(sha));
            let url = repo_url(org, project, repo, &format!("commit/{}", sha.chars().filter(char::is_ascii_hexdigit).collect::<String>()));
            two_lines(
                pressable(k, key, format!("{title} {}", link.relation)).on_press(move |s: &mut App, tx: &mut Tx| browse(s, tx, &url)),
                title,
            )
        }
        LinkTarget::Branch(name) | LinkTarget::File(name) | LinkTarget::Address(name) | LinkTarget::Other(name) => plain()
            .child(words(name.clone(), body_style(), t.ink).wrap_anywhere().selectable(true))
            .child(words(link.relation.clone(), body_style(), t.second)),
    }
}

fn removable(s: &App, k: &Kit, key: String, shown: El, relation: Option<&Relation>, name: &str) -> El {
    let Some(relation) = relation.filter(|_| s.can_write()) else {
        return shown;
    };
    let gone = s.is_removing(&relation.url);
    let (rel, url) = (relation.rel.clone(), relation.url.clone());
    let word = if gone { "Keep" } else { "Remove" };
    let button = small(k, word, format!("{key}-remove"), format!("{word} the link to {name}"), move |s, _| s.flip_link(&rel, &url));
    col().key(format!("{key}-line")).w_full().pb(space::SM).child(shown).child(
        row()
            .w_full()
            .items_center()
            .children(gone.then(|| words("Will be removed", body_style(), tone(k.dark).danger)))
            .child(row().grow(1.0))
            .child(button),
    )
}

fn new_links(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let mut out = col().w_full().gap(space::MD);
    let added = s.draft.iter().flat_map(|d| d.links.iter()).filter(|l| !matches!(l, LinkEdit::Remove { .. }));
    for (i, link) in added.enumerate() {
        let (name, gone) = (link_name(link), link.clone());
        let undo = small(k, "Undo", format!("new-link-{i}-undo"), format!("Undo {name}"), move |s, _| {
            if let Some(draft) = &mut s.draft {
                draft.links.retain(|l| *l != gone)
            }
        });
        out = out.child(
            row()
                .key(format!("new-link-{i}"))
                .w_full()
                .gap(space::MD)
                .items_center()
                .child(dot(t.marker))
                .child(col().w(0.0).grow(1.0).min_w(0.0).child(words(name, body_style(), t.ink).wrap_anywhere()))
                .child(undo),
        );
    }
    let Some(linker) = &s.linker else {
        return out.child(
            row().child(
                pill(k, "Add link", Look::Quiet)
                    .on_press(|s: &mut App, tx: &mut Tx| s.start_link(ItemRel::Related, tx))
                    .build(k)
                    .key("link-add"),
            ),
        );
    };
    let options = RELS.iter().enumerate().map(|(i, r)| (rel_name(*r).to_owned(), i == linker.rel)).collect();
    let choose = |s: &mut App, i: usize| {
        if let Some(linker) = &mut s.linker {
            linker.rel = i;
        }
    };
    let rel =
        picker(s, k, Picker { key: "link-rel", name: "Link type", caption: rel_name(RELS[linker.rel]).into(), options, choose }, layer);
    let input = TextInput::new(&linker.text)
        .plain()
        .width(None)
        .label("ID or address")
        .placeholder("ID, item or PR address, web address")
        .on_edit_opt(|s: &mut App| s.linker.as_mut().map(|l| &mut l.text))
        .on_key(|s: &mut App, ev, tx: &mut Tx| match ev.key {
            rune::Key::Enter if !ev.mods.cmd => {
                s.add_link();
                true
            }
            rune::Key::Escape => {
                s.linker = None;
                true
            }
            _ => s.on_confirm_key(ev, tx),
        })
        .build(k)
        .key("link-text");
    let cancel = pill(k, "Cancel", Look::Quiet).on_press(|s: &mut App| s.linker = None).build(k).key("link-cancel");
    let add = pill(k, "Add", Look::Outline).on_press(|s: &mut App| s.add_link()).build(k).key("link-ok");
    out.child(row().w_full().child(rel))
        .child(field(k, linker.text.focused, input))
        .child(row().w_full().gap(space::MD).child(row().grow(1.0)).child(cancel).child(add))
}

pub(crate) fn family(s: &App, k: &Kit, index: usize, layer: &mut Vec<El>) -> El {
    let out = col().w_full().gap(space::XL);
    let key = s.item_key(index);
    let Some(detail) = s.details.get(&key) else {
        return if s.item_loading.contains(&key) { out.child(note(k, "Reading children and links.")) } else { out };
    };
    let left: f64 = detail.children.iter().filter_map(|c| c.remaining).map(|h| h.get()).sum();
    let mut count = detail.children.len().to_string();
    if detail.children.iter().any(|c| c.remaining.is_some()) {
        count = format!("{count} \u{00B7} {left} h remaining");
    }
    let mut children = section(k, "Children", Some(count), "item-children");
    if detail.children.is_empty() {
        children = children.child(note(k, "No children."));
    }
    for (i, target) in detail.children.iter().enumerate() {
        children = children.child(reference(k, format!("child-{i}"), target, None));
    }
    let mut links = section(k, "Links", Some(detail.links.len().to_string()), "item-links");
    if detail.links.is_empty() {
        links = links.child(note(k, "No links."));
    }
    for (i, entry) in detail.links.iter().enumerate() {
        let shown = link(s, k, i, &detail.item.org, entry);
        links = links.child(removable(s, k, format!("link-{i}"), shown, s.relation_for(entry), &entry.relation));
    }
    if s.can_write() {
        links = links.child(new_links(s, k, layer));
        if s.items[index].kind != "Task" {
            let split = pill(k, "Break down", Look::Quiet)
                .help("Write several tasks for this item")
                .on_press(|s: &mut App, tx: &mut Tx| s.open_split(tx))
                .build(k)
                .key("break-down");
            let add = pill(k, "Add task", Look::Quiet).on_press(|s: &mut App, tx: &mut Tx| s.add_task_here(tx)).build(k).key("child-add");
            children = children.child(row().w_full().gap(space::XS).items_center().child(add).child(split));
        }
    }
    out.child(children).child(links)
}
