use rune::{El, ScrollSpec, col, row};
use xtstack_core::connectors::provider::item_name;
use xtstack_core::model::PrOverview;
use xtstack_kit::base::Kit;

use crate::app::{App, short_time};
use crate::pull_requests::pr_dialogs_view::input;
use crate::pull_requests::pr_overview_view::{line, overview_missing, padded};
use crate::pull_requests::pr_page_state::{PrPage, check_name};
use crate::pull_requests::pr_status_view::check_color;
use xtstack_kit::buttons::{quiet, quiet_if};
use xtstack_kit::controls::{chip, dot, note, person_avatar, rule, words};
use xtstack_kit::surfaces::{card_rows, section_card};
use xtstack_kit::theme::{space, tone};
use xtstack_kit::type_styles::{body_style, data_style};

fn checks(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let builds: Vec<_> = o.checks.iter().filter(|c| c.build.is_some()).collect();
    let extra = s.pulls.builds.iter().filter(|b| builds.iter().all(|c| c.build != Some(b.id))).count();
    let mut entries: Vec<El> = Vec::new();
    if builds.is_empty() && extra == 0 {
        entries.push(padded(note(k, "No builds.")));
    }
    let mut order = builds.clone();
    order.sort_by_key(|c| (!c.failed(), c.passes(), !c.blocking));
    for (i, check) in order.into_iter().enumerate() {
        let (mark, ink) = check_color(k, check.state);
        let mut entry = line(format!("check-{i}"))
            .child(row().w(112.0).gap(space::SM).items_center().child(dot(mark)).child(words(check_name(check.state), body_style(), ink)))
            .child(col().w(0.0).grow(1.0).min_w(0.0).child(words(check.name.clone(), body_style(), t.ink).wrap()))
            .children((!check.blocking).then(|| words("Optional", body_style(), t.second)));
        let url =
            check.url.clone().or_else(|| check.build.and_then(|id| s.pulls.builds.iter().find(|b| b.id == id)).map(|b| b.url.clone()));
        if let Some(url) = url {
            entry = entry.child(quiet(k, "check-open", "Open", "", move |s, tx| crate::widgets::browse::browse(s, tx, &url)));
        }
        entries.push(entry);
    }
    for build in &s.pulls.builds {
        if builds.iter().any(|c| c.build == Some(build.id)) {
            continue;
        }
        let bad = build.result == "failed";
        let result = if build.result.is_empty() { build.status.clone() } else { build.result.clone() };
        let url = build.url.clone();
        entries.push(
            line(format!("build-{}", build.id))
                .child(
                    row()
                        .w(112.0)
                        .gap(space::SM)
                        .items_center()
                        .child(dot(if bad { t.danger } else { t.active_dot }))
                        .child(words(result, body_style(), if bad { t.danger } else { t.ink }).truncate()),
                )
                .child(
                    col()
                        .w(0.0)
                        .grow(1.0)
                        .min_w(0.0)
                        .child(words(format!("{} {}", build.name, build.number), body_style(), t.ink).truncate()),
                )
                .child(words(short_time(&build.finished), data_style(), t.second))
                .child(quiet(k, "build-open", "Open", "", move |s, tx| crate::widgets::browse::browse(s, tx, &url))),
        );
    }
    section_card(k, "Builds", Some(builds.len() + extra), "pr-checks", Vec::new(), card_rows(k, entries))
}

pub(crate) fn items(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let mut entries: Vec<El> = Vec::new();
    if o.items.is_empty() {
        entries.push(padded(note(k, "No linked work items.")));
    }
    for (i, item) in o.items.iter().enumerate() {
        let (open, cut) = (item.clone(), item.clone());
        let mut entry = line(format!("pr-item-{i}"))
            .child(words(item_name(&item.org, item.id), data_style(), t.second))
            .child(col().w(0.0).grow(1.0).min_w(0.0).child(words(item.title.clone(), body_style(), t.ink).wrap()))
            .child(xtstack_kit::controls::status(k, &item.state))
            .child(quiet(k, "pr-item-open", "Open", "", move |s: &mut App, tx| s.open_reference(&open, tx)));
        if s.can_write() {
            entry = entry.child(quiet(k, "pr-item-cut", "Unlink", "", move |s: &mut App, _| s.plan_unlink(&cut)));
        }
        entries.push(entry);
    }
    let mut body = col().w_full().child(card_rows(k, entries));
    if s.can_write() {
        let link = row()
            .w_full()
            .gap(space::MD)
            .items_center()
            .child(col().w(0.0).grow(1.0).min_w(0.0).child(input(
                k,
                "pr-link",
                "Link work items",
                "Link work items: IDs or URLs",
                &s.pulls.link,
                |s| Some(&mut s.pulls.link),
                |_| (),
                App::plan_link_items,
            )))
            .child(quiet_if(k, "pr-link-add", "Link", "", !s.pulls.link.text.trim().is_empty(), |s: &mut App, _| s.plan_link_items()));
        body = body.child(rule(k)).child(padded(link));
    }
    section_card(k, "Work items", Some(o.items.len()), "pr-items", Vec::new(), body)
}

fn commits(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let mut entries: Vec<El> = Vec::new();
    if o.commits.is_empty() {
        entries.push(padded(note(k, "No commits.")));
    }
    for (i, commit) in o.commits.iter().take(40).enumerate() {
        entries.push(
            line(format!("commit-{i}"))
                .child(words(commit.sha.get(..8).unwrap_or(&commit.sha).to_owned(), data_style(), t.second))
                .child(
                    col()
                        .w(0.0)
                        .grow(1.0)
                        .min_w(0.0)
                        .child(words(commit.message.lines().next().unwrap_or_default().to_owned(), body_style(), t.ink).truncate())
                        .child(person_avatar(s, k, &commit.author, body_style(), t.second, 22.0)),
                )
                .child(words(short_time(&commit.when), data_style(), t.second)),
        );
    }
    section_card(k, "Commits", Some(o.commits.len()), "pr-commits", Vec::new(), card_rows(k, entries))
}

fn pushes(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let latest = o.latest();
    let mut entries: Vec<El> = Vec::new();
    if o.iterations.is_empty() {
        entries.push(padded(note(k, "No pushes.")));
    }
    for push in o.iterations.iter().rev().take(20) {
        let id = push.id;
        let mut entry = line(format!("push-{id}"))
            .child(words(format!("Push {id}"), body_style(), t.ink))
            .child(col().w(0.0).grow(1.0).min_w(0.0).child(person_avatar(s, k, &push.author.name, body_style(), t.second, 22.0)));
        if o.reviewed == Some(id) {
            entry = entry.child(chip(k, "Your last comment"));
        }
        entry = entry.child(words(short_time(&push.when), data_style(), t.second));
        if id < latest && !s.pr_loading {
            entry = entry.child(quiet(k, "push-since", "Changes since", "", move |s: &mut App, _| {
                s.show_page(PrPage::Files);
                s.compare(id, latest);
            }));
        }
        entries.push(entry);
    }
    section_card(k, "Pushes", Some(o.iterations.len()), "pr-pushes", Vec::new(), card_rows(k, entries))
}

pub fn activity(s: &App, k: &Kit, _: &mut Vec<El>) -> El {
    if let Some(missing) = overview_missing(s, k) {
        return missing;
    }
    let o = s.pulls.overview.as_ref().expect("overview checked above");
    let body = col().w_full().gap(space::XL).child(checks(s, k, o)).child(pushes(s, k, o)).child(commits(s, k, o));
    col()
        .key("pr-activity")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .role("document")
        .label("Pull request activity")
        .focusable(true)
        .px(space::XL)
        .py(space::XL)
        .child(body)
}
