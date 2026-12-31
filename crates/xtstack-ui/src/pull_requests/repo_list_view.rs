//! The Repos screen: repositories with open pull requests, grouped by project.

use rune::{El, ScrollSpec, Tx, col, el, row};
use rune_kit::Kit;
use xtstack_core::connectors::provider::{Provider, org_name};

use crate::app::App;
use crate::board::board_state::RepoLine;
use crate::shell::sync_view::no_account;
use crate::widgets::controls::{card, note, rule, screen_title, words};
use crate::widgets::theme::{Role, active, corner, space, tone};
use crate::widgets::type_styles::{body_semibold_style, body_small_medium_style, body_style, code_style, data_style};

/// A tinted pill with one fact about a repository.
fn tag(k: &Kit, role: Role, text: String) -> El {
    let hue = role.tone(active().theme, k.dark);
    row().h(22.0).px(space::DENSE).items_center().radius(corner::PILL).fill(hue.tint).border(1.0, hue.stroke.alpha(0.4)).child(words(
        text,
        body_small_medium_style(),
        hue.label,
    ))
}

fn line(k: &Kit, at: usize, repo: &RepoLine) -> El {
    let t = tone(k.dark);
    let path = match Provider::of(&repo.org) {
        Provider::AzureDevOps => format!("{}/{}", repo.org, repo.repo),
        _ => org_name(&repo.org).to_owned(),
    };
    let open = format!("{} open", repo.open);
    let facts = [
        (repo.to_review, Role::Orange, format!("{} to review", repo.to_review)),
        (repo.mine, Role::Purple, format!("{} yours", repo.mine)),
        (repo.conflicts, Role::Red, format!("{} in conflict", repo.conflicts)),
    ];
    let tags = facts.iter().filter(|f| f.0 > 0).map(|f| f.2.as_str());
    let spoken = [path.as_str(), &repo.latest].into_iter().chain(tags).chain([open.as_str()]).collect::<Vec<_>>().join(" ");
    let name = repo.repo.clone();
    row()
        .key(format!("repo-{at}"))
        .w_full()
        .min_h(56.0)
        .px(space::XL)
        .py(space::MD)
        .gap(space::LG)
        .items_center()
        .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
        .hover_fill(t.ink.alpha(0.04))
        .role("button")
        .label(spoken)
        .focusable(true)
        .focus_ring(2.0, -2.0, t.marker)
        .on_press(move |s: &mut App, tx: &mut Tx| s.open_repo(&name, tx))
        .child(
            col()
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .child(words(path.clone(), code_style(), t.ink).w_full().truncate().help(path))
                .child(words(repo.latest.clone(), body_style(), t.second).w_full().truncate()),
        )
        .children(facts.into_iter().filter(|f| f.0 > 0).map(|(_, role, text)| tag(k, role, text)))
        .child(words(open, data_style(), t.second))
}

pub fn view(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let page = col().key("repos").w_full().grow(1.0).min_h(0.0);
    if s.needs_account() {
        return page.child(no_account(k));
    }
    let groups = s.repo_groups();
    let total: usize = groups.iter().map(|(_, repos)| repos.len()).sum();
    let head = row()
        .w_full()
        .h(56.0)
        .px(space::XL)
        .gap(space::LG)
        .items_center()
        .child(screen_title("Repos", t.ink).key("screen-title").role("heading"))
        .child(words(format!("{total} with open pull requests"), data_style(), t.second).key("repos-meta").truncate());
    let mut list = col()
        .key("repo-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(space::XL)
        .py(space::XL)
        .gap(space::XL)
        .scroll(ScrollSpec { stick_bottom: false })
        .role("region")
        .label("Repositories");
    if groups.is_empty() {
        list = list.child(note(k, if s.loading { "Reading your repositories." } else { "No repository has an open pull request." }));
    }
    let mut at = 0;
    for (number, (name, repos)) in groups.iter().enumerate() {
        let hue = Role::ALL[number % Role::ALL.len()];
        let mut panel = card(k).role("group").label(name.clone()).child(
            row()
                .w_full()
                .h(44.0)
                .px(space::XL)
                .gap(space::DENSE)
                .items_center()
                .child(el().size(8.0, 8.0).radius(corner::PILL).fill(hue.solid()).a11y_hidden())
                .child(words(format!("{}. {name}", number + 1), body_semibold_style(), t.ink).truncate())
                .child(row().grow(1.0))
                .child(words(repos.len().to_string(), data_style(), t.second)),
        );
        for repo in repos {
            panel = panel.child(line(k, at, repo));
            at += 1;
        }
        list = list.child(panel);
    }
    page.child(head).child(rule(k)).child(list)
}
