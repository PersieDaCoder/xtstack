use rune::{Color, El, Key, Mods, ScrollSpec, TextStyle, Tx, col, row};
use rune_kit::Kit;
use xtstack_core::dates::{Day, millis};
use xtstack_core::home::{HomeRow, ItemWatch, PrWatch, Target};
use xtstack_core::model::{CheckState, PrKey, PrStatus, Vote};

use crate::app::{App, PrPage};
use crate::dash::{LINE_H, age};
use crate::glance::{CARD, card, pad};
use crate::parts::{avatar_at, dot, label, person_avatar, person_avatar_fit, section_title, words};
use crate::theme::{
    Tone, body_semibold_style, body_small_style, body_style, data_style, figure_small_style, space,
    tone,
};

pub const WHO_W: f32 = 112.0;
pub const FACT_W: f32 = 56.0;
pub const REASON_W: f32 = 158.0;
pub const AGE_W: f32 = 32.0;

const STALE: i64 = 3;

fn here(s: &App, org: &str, project: &str) -> bool {
    s.current_project()
        .is_none_or(|p| p.org.eq_ignore_ascii_case(org) && p.project.eq_ignore_ascii_case(project))
}

fn open_items(s: &App) -> impl Iterator<Item = &ItemWatch> {
    let open = |w: &&ItemWatch| {
        w.done.is_none()
            && !["completed", "resolved", "removed"].contains(&w.category.to_lowercase().as_str())
    };
    s.dash
        .data
        .iter()
        .flat_map(|d| &d.items)
        .filter(open)
        .filter(|w| here(s, &w.item.org, &w.item.project))
}

fn watch_of<'a>(s: &'a App, key: &PrKey) -> Option<&'a PrWatch> {
    s.dash
        .data
        .as_ref()?
        .prs
        .iter()
        .find(|w| w.pr.id == key.id && w.pr.org.eq_ignore_ascii_case(&key.place.org))
}

fn press(
    shell: El,
    t: &Tone,
    label: String,
    open: impl Fn(&mut App, &mut Tx) + Clone + 'static,
) -> El {
    let enter = open.clone();
    shell
        .w_full()
        .px(space::XL)
        .radius(CARD)
        .role("button")
        .label(label)
        .focusable(true)
        .hover_fill(t.ink.alpha(0.04))
        .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
        .on_press(move |s: &mut App, tx: &mut Tx| open(s, tx))
        .on_key_preview(move |s: &mut App, ev, tx: &mut Tx| {
            let hit = ev.key == Key::Enter && ev.mods == Mods::default();
            if hit {
                enter(s, tx);
            }
            hit
        })
}

fn head(t: &Tone, name: &'static str, count: usize) -> El {
    row()
        .w_full()
        .h(40.0)
        .px(space::XL)
        .gap(space::LG)
        .items_center()
        .child(section_title(name, t.ink).role("heading"))
        .children((count > 0).then(|| words(count.to_string(), data_style(), t.second)))
}

fn panel(k: &Kit, key: &'static str, name: &'static str, count: usize) -> El {
    card(k)
        .key(key)
        .w_full()
        .role("group")
        .label(name)
        .border(1.0, tone(k.dark).hairline)
        .child(head(&tone(k.dark), name, count))
}

fn when(days: i64) -> String {
    match days {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        d if d < 0 => format!(
            "{} late",
            if d == -1 {
                "1 day".into()
            } else {
                format!("{} days", -d)
            }
        ),
        d => format!("In {d} days"),
    }
}

pub fn due(s: &App, k: &Kit, tight: bool) -> El {
    let t = tone(k.dark);
    let mut dated: Vec<(i64, &ItemWatch)> = open_items(s)
        .filter_map(|w| {
            Some((
                Day::from_iso(w.item.finish_date.as_deref()?)?.since(s.today),
                w,
            ))
        })
        .collect();
    dated.sort_by_key(|(days, w)| (*days, w.item.priority.unwrap_or(9), w.item.id));
    let count = |test: fn(i64) -> bool| dated.iter().filter(|(d, _)| test(*d)).count();
    let steps = [
        ("Late", count(|d| d < 0), t.danger),
        ("Today", count(|d| d == 0), t.marker),
        ("Next 7 days", count(|d| (1..=7).contains(&d)), t.ink),
    ];
    let mut heads = row().w_full();
    for (name, count, ink) in steps {
        heads = heads.child(
            col()
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .child(words(
                    count.to_string(),
                    figure_small_style(),
                    if count == 0 { t.second } else { ink },
                ))
                .child(words(name, body_small_style(), t.second).truncate()),
        );
    }
    let mut out = card(k)
        .key("home-due")
        .w(0.0)
        .grow(1.0)
        .h_full()
        .px(pad(tight))
        .py(pad(tight))
        .gap(space::MD)
        .role("group")
        .label("Due dates")
        .child(section_title("Due dates", t.ink).role("heading"))
        .child(heads);
    let due: Vec<_> = dated.into_iter().filter(|(d, _)| *d <= 7).collect();
    if due.is_empty() {
        return out.child(
            words(
                "No open item is due in the next 7 days.",
                body_style(),
                t.second,
            )
            .wrap(),
        );
    }
    let mut list = col()
        .key("home-due-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .role("region")
        .label("Due items");
    for (days, w) in due {
        let (id, text, item) = (w.item.id, when(days), w.item.reference());
        list = list.child(
            press(
                row().key(format!("due-{}-{id}", w.item.org)),
                &t,
                format!("{id} {} {text}", w.item.title),
                move |s: &mut App, tx: &mut Tx| s.open_home_item(&item, tx),
            )
            .px(0.0)
            .h(36.0)
            .gap(space::DENSE)
            .items_center()
            .child(words(id.to_string(), data_style(), t.second))
            .child(
                col()
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .child(words(w.item.title.clone(), body_style(), t.ink).truncate()),
            )
            .child(words(
                text,
                body_style(),
                if days < 0 {
                    t.danger
                } else if days == 0 {
                    t.marker
                } else {
                    t.second
                },
            )),
        );
    }
    out = out.child(list);
    out
}

pub fn columns(k: &Kit, mine: bool) -> El {
    let t = tone(k.dark);
    let name = |text: &'static str, width: f32| row().w(width).child(label(text, t.second));
    row()
        .gap(space::LG)
        .items_center()
        .child(name(if mine { "Approved" } else { "Author" }, WHO_W))
        .child(name("Builds", FACT_W))
        .child(name("Threads", FACT_W))
}

pub fn cells(s: &App, k: &Kit, entry: &HomeRow) -> Option<(El, String)> {
    let t = tone(k.dark);
    let Target::Pr(key) = &entry.target else {
        return None;
    };
    let watch = watch_of(s, key)?;
    let voters: Vec<_> = watch.reviewers.iter().filter(|r| !r.declined).collect();
    let yes = voters
        .iter()
        .filter(|r| matches!(r.vote, Vote::Approved | Vote::ApprovedWithSuggestions))
        .count();
    let against = voters.iter().any(|r| r.vote == Vote::Rejected);
    let (who, who_ink) = match (watch.mine, voters.len()) {
        (false, _) => (watch.pr.author.clone(), t.second),
        (true, 0) => ("No reviewer".into(), t.second),
        (true, all) => (
            format!("{yes} of {all}"),
            if against {
                t.danger
            } else if yes == all {
                t.active
            } else {
                t.second
            },
        ),
    };
    let builds: Vec<_> = watch
        .checks
        .iter()
        .flatten()
        .filter(|c| c.build.is_some())
        .collect();
    let passed = builds.iter().filter(|c| c.passes()).count();
    let (build, build_ink) = if builds.is_empty() {
        ("\u{2013}".to_owned(), t.second)
    } else {
        (
            if passed == 0 && builds.iter().all(|c| !c.failed()) {
                if builds.iter().any(|c| c.state == CheckState::Running) {
                    "Running".to_owned()
                } else {
                    "Not run".to_owned()
                }
            } else {
                format!("{passed}/{}", builds.len())
            },
            if builds.iter().any(|c| c.failed()) {
                t.danger
            } else {
                t.second
            },
        )
    };
    let open = watch
        .threads
        .iter()
        .flatten()
        .filter(|c| c.is_open())
        .count();
    let threads = if watch.threads.is_none() {
        "\u{2013}".to_owned()
    } else {
        format!("{open} open")
    };
    let spoken = format!("{who} {build} {threads} ");
    let cell = |text: String, ink: Color, width: f32, font: TextStyle| {
        row()
            .w(width)
            .min_w(0.0)
            .child(words(text, font, ink).truncate())
    };
    let author = if watch.mine {
        cell(who.clone(), who_ink, WHO_W, body_style())
    } else {
        row().w(WHO_W).min_w(0.0).child(person_avatar_fit(
            s,
            k,
            &watch.pr.author,
            body_style(),
            t.second,
            22.0,
        ))
    };
    Some((
        row()
            .gap(space::LG)
            .items_center()
            .child(author)
            .child(cell(build, build_ink, FACT_W, data_style()))
            .child(cell(
                threads,
                if open > 0 { t.ink } else { t.second },
                FACT_W,
                body_style(),
            )),
        spoken,
    ))
}

pub fn name(text: &str, width: f32, ink: Color) -> El {
    let shell = row().w(width).min_w(0.0);
    let Some((repo, id)) = text.rsplit_once(' ') else {
        return shell.child(words(text.to_owned(), data_style(), ink).truncate());
    };
    shell
        .gap(space::SM)
        .child(
            row()
                .min_w(0.0)
                .shrink()
                .child(words(repo.to_owned(), data_style(), ink).truncate()),
        )
        .child(row().child(words(id.to_owned(), data_style(), ink)))
}

enum Held {
    Person { name: String, text: String },
    Status(&'static str),
}

fn held_by(watch: &PrWatch) -> Held {
    let mut quiet: Vec<_> = watch
        .reviewers
        .iter()
        .filter(|r| !r.declined && r.vote == Vote::NoVote)
        .collect();
    quiet.sort_by_key(|r| !r.required);
    if let Some(first) = quiet.first() {
        let more = if quiet.len() > 1 {
            format!(" +{}", quiet.len() - 1)
        } else {
            String::new()
        };
        return Held::Person {
            name: first.person.name.clone(),
            text: format!("{}{more}", first.person.name),
        };
    }
    if let Some(r) = watch
        .reviewers
        .iter()
        .find(|r| matches!(r.vote, Vote::Waiting | Vote::Rejected))
    {
        return Held::Person {
            name: r.person.name.clone(),
            text: format!("{} wants changes", r.person.name),
        };
    }
    if watch.reviewers.is_empty() || watch.reviewers.iter().all(|r| r.declined) {
        return Held::Status("No reviewer");
    }
    if let Some(text) = watch.check_state() {
        return Held::Status(text);
    }
    if watch.auto_complete {
        return Held::Status("Auto-complete is on");
    }
    Held::Status("Waiting")
}

fn held_cell(s: &App, k: &Kit, held: Held) -> El {
    let t = tone(k.dark);
    match held {
        Held::Person { name, text } => row()
            .w_full()
            .min_w(0.0)
            .gap(space::SM)
            .items_center()
            .child(avatar_at(s, k, &name, 22.0))
            .child(
                words(text, body_style(), t.second)
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate(),
            ),
        Held::Status(text) => row()
            .w_full()
            .min_w(0.0)
            .gap(space::SM)
            .items_center()
            .child(dot(t.outline))
            .child(
                words(text, body_style(), t.second)
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate(),
            ),
    }
}

pub fn waiting(s: &App, k: &Kit) -> Option<El> {
    let t = tone(k.dark);
    let mut held: Vec<&PrWatch> = s
        .dash
        .view
        .waiting
        .iter()
        .filter_map(|key| watch_of(s, key))
        .collect();
    held.sort_by(|a, b| {
        millis(b.pr.last_updated())
            .cmp(&millis(a.pr.last_updated()))
            .then_with(|| a.pr.id.cmp(&b.pr.id))
            .then_with(|| a.pr.org.cmp(&b.pr.org))
    });
    let mut out = panel(k, "home-waiting", "Waiting for others", held.len());
    for watch in held.iter().take(6) {
        let held = held_by(watch);
        let who = match &held {
            Held::Person { text, .. } => text.clone(),
            Held::Status(text) => (*text).to_owned(),
        };
        let (name, since) = (
            format!("{} {}", watch.pr.repo, watch.pr.id),
            age(s.now(), Some(watch.pr.last_updated())),
        );
        let key = watch.pr.key();
        // The half-width waiting panel cannot fit repo/id, title, holder and age on one line:
        // give the title its own full-width line, with the holder and age above it.
        out = out.child(
            press(
                col().key(format!("waiting-{}-{}", watch.pr.org, watch.pr.id)),
                &t,
                format!("{name} {} {who} {since}", watch.pr.title),
                move |s: &mut App, tx: &mut Tx| s.open_home_pr(&key, None, PrPage::Overview, tx),
            )
            .h(56.0)
            .justify_center()
            .gap(space::XS)
            .child(
                row()
                    .w_full()
                    .gap(space::MD)
                    .items_center()
                    .child(words(name, data_style(), t.second).truncate())
                    .child(row().grow(1.0))
                    .child(row().w(200.0).min_w(0.0).child(held_cell(s, k, held)))
                    .child(row().w(AGE_W).justify_end().child(words(
                        since,
                        data_style(),
                        t.second,
                    ))),
            )
            .child(
                row()
                    .w_full()
                    .child(words(watch.pr.title.clone(), body_style(), t.ink).truncate()),
            ),
        );
    }
    (!held.is_empty()).then_some(out)
}

pub fn talk(s: &App, k: &Kit) -> Option<El> {
    let t = tone(k.dark);
    let mut said: Vec<_> = Vec::new();
    for watch in s
        .dash
        .data
        .iter()
        .flat_map(|d| &d.prs)
        .filter(|w| w.status == PrStatus::Active && here(s, &w.pr.org, &w.pr.project))
    {
        for thread in watch.threads.iter().flatten() {
            let last = thread
                .comments
                .iter()
                .filter(|c| !c.mine)
                .filter_map(|c| Some((millis(&c.when)?, c)))
                .max_by_key(|c| c.0);
            said.extend(last.map(|(at, comment)| (at, watch, thread, comment)));
        }
    }
    let any = !said.is_empty();
    said.retain(|entry| !entry.3.body.trim().is_empty());
    said.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    let mut out = panel(k, "home-talk", "Latest comments", 0);
    for (_, watch, thread, comment) in said.iter().take(5) {
        let body: String = s
            .name_mentions(&comment.body)
            .split_whitespace()
            .take(40)
            .collect::<Vec<_>>()
            .join(" ");
        let (name, since, who) = (
            format!("{} {}", watch.pr.repo, watch.pr.id),
            age(s.now(), Some(&comment.when)),
            comment.author.name.clone(),
        );
        let (key, id) = (watch.pr.key(), thread.id);
        out = out.child(
            press(
                col().key(format!("talk-{}-{}-{id}", watch.pr.org, watch.pr.id)),
                &t,
                format!("{who} {name} {since} {body}"),
                move |s: &mut App, tx: &mut Tx| {
                    s.open_home_pr(&key, Some(id), PrPage::Overview, tx)
                },
            )
            .h(56.0)
            .justify_center()
            .gap(space::XS)
            .child(
                row()
                    .w_full()
                    .gap(space::MD)
                    .items_center()
                    .child(dot(if thread.is_open() {
                        t.active_dot
                    } else {
                        t.outline
                    }))
                    .child(person_avatar(
                        s,
                        k,
                        &who,
                        body_semibold_style(),
                        t.ink,
                        24.0,
                    ))
                    .child(
                        col()
                            .w(0.0)
                            .grow(1.0)
                            .min_w(0.0)
                            .child(words(name, data_style(), t.second).truncate()),
                    )
                    .child(words(since, data_style(), t.second)),
            )
            .child(
                row()
                    .w_full()
                    .pl(space::CARD)
                    .child(words(body, body_style(), t.second).truncate()),
            ),
        );
    }
    if said.is_empty() {
        out = out.child(row().px(space::XL).h(LINE_H).items_center().child(words(
            "Reading the comments",
            body_style(),
            t.second,
        )));
    }
    any.then_some(out)
}

pub fn progress(s: &App, k: &Kit) -> Option<El> {
    let t = tone(k.dark);
    let mut items: Vec<&ItemWatch> = open_items(s)
        .filter(|w| w.category.eq_ignore_ascii_case("InProgress"))
        .collect();
    items.sort_by_key(|w| std::cmp::Reverse(millis(&w.item.changed)));
    let mut out = panel(k, "home-progress", "In progress", items.len());
    for watch in items.iter().take(5) {
        let still = millis(&watch.item.changed).map_or(0, |at| (s.now() - at) / 86_400_000);
        let text = if still >= STALE {
            format!("No change {still}d")
        } else {
            watch.item.state.clone()
        };
        let hours = watch
            .item
            .remaining_work
            .map(|h| format!("{} h", h.get()))
            .unwrap_or_default();
        let item = watch.item.reference();
        out = out.child(
            press(
                row().key(format!("progress-{}-{}", watch.item.org, watch.item.id)),
                &t,
                format!("{} {} {text} {hours}", watch.item.id, watch.item.title),
                move |s: &mut App, tx: &mut Tx| s.open_home_item(&item, tx),
            )
            .h(LINE_H)
            .gap(space::LG)
            .items_center()
            .child(
                row()
                    .w(44.0)
                    .child(words(watch.item.id.to_string(), data_style(), t.second)),
            )
            .child(
                col()
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .child(words(watch.item.title.clone(), body_style(), t.ink).truncate()),
            )
            .child(words(
                text,
                body_style(),
                if still >= STALE { t.danger } else { t.second },
            ))
            .children((!hours.is_empty()).then(|| words(hours, data_style(), t.second))),
        );
    }
    (!items.is_empty()).then_some(out)
}
