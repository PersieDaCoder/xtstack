use rune::{El, Tx, col, icon, row};
use rune_kit::Kit;
use xtstack_core::data::write_edits::Finish;
use xtstack_core::model::{CheckState, PrOverview, PrStatus};

use crate::app::App;
use crate::widgets::buttons::quiet;
use crate::widgets::controls::{Look, chip, dot, label, pill, words};
use crate::widgets::theme::{space, tone};
use crate::widgets::type_styles::{body_long_style, body_medium_style, body_small_style, body_style, data_style, heading_style};

pub(crate) fn check_color(k: &Kit, state: CheckState) -> (rune::Color, rune::Color) {
    let t = tone(k.dark);
    match state {
        CheckState::Approved => (t.active_dot, t.active),
        CheckState::Rejected | CheckState::Broken => (t.danger, t.danger),
        CheckState::NotApplicable => (t.second, t.second),
        _ => (t.ink, t.ink),
    }
}

pub(crate) fn has_conflicts(o: &PrOverview) -> bool {
    if o.merge.is_empty() { o.pr.conflicts } else { o.merge == "conflicts" }
}

/// A quiet destructive action: sentence case, danger ink, no ring, with a soft danger tint on
/// hover. Abandon stays a secondary action but is visibly different from neutral chrome.
fn quiet_danger(k: &Kit, key: &'static str, name: &'static str, help: &'static str, act: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    let t = tone(k.dark);
    let action = row()
        .key(key)
        .min_w(28.0)
        .h(28.0)
        .px(space::XS)
        .items_center()
        .radius(2.0)
        .hover_fill(t.danger.alpha(if k.dark { 0.08 } else { 0.06 }))
        .role("button")
        .label(name.to_owned())
        .focusable(true)
        .on_press(act)
        .child(words(name.to_owned(), body_medium_style(), t.danger));
    if help.is_empty() { action } else { action.help(help) }
}

/// The explicit Auto-complete row. It always states On/Off/Not available — the old state line
/// only drew a chip when auto-complete was on, so its absence was indistinguishable from "off".
/// The button is a real Turn on / Turn off control: Turn on opens the merge-options dialog and
/// then the write preview; Turn off opens the cancel preview. Completed and abandoned pull
/// requests say why the control is unavailable, and draft pull requests say to publish first.
fn auto_line(s: &App, k: &Kit, o: &PrOverview, blockers: usize, falling: bool) -> El {
    let t = tone(k.dark);
    let active = o.status == PrStatus::Active;
    let on = active && !o.pr.draft && o.auto_complete.is_some();
    let state = if !active {
        "Not available"
    } else if on {
        "On"
    } else {
        "Off"
    };
    let chip = row()
        .key("pr-auto-state")
        .h(20.0)
        .px(space::MD)
        .gap(space::XS)
        .items_center()
        .radius(2.0)
        .fill(if on { t.active.alpha(if k.dark { 0.12 } else { 0.09 }) } else { t.ink.alpha(if k.dark { 0.05 } else { 0.04 }) })
        .border(1.0, if on { t.active.alpha(0.42) } else { t.hairline });
    let chip = if on {
        chip.child(dot(t.active))
    } else if active {
        chip.child(row().size(6.0, 6.0).radius(3.0).border(1.0, t.third))
    } else {
        chip.child(row().w(6.0).h(1.5).fill(t.third))
    };
    let chip = chip.child(label(state, if active { t.ink } else { t.second }));
    let mut help = match o.status {
        PrStatus::Completed => "Completed pull requests cannot be auto-completed or abandoned.".to_owned(),
        PrStatus::Abandoned => "This pull request is abandoned. Reactivate it to change auto-complete or abandon it.".to_owned(),
        PrStatus::Active if on => {
            let by = o.auto_complete.as_ref().map(|p| p.name.clone()).unwrap_or_else(|| "someone".into());
            if falling {
                format!("Set by {by}. Blocked by merge conflicts.")
            } else if blockers > 0 {
                format!("Set by {by}. {blockers} required {} still pending.", if blockers == 1 { "check is" } else { "checks are" })
            } else {
                format!("Set by {by}. Azure DevOps completes it when its policies pass.")
            }
        }
        PrStatus::Active if o.pr.draft => "Publish this draft before setting auto-complete.".to_owned(),
        PrStatus::Active => "Off. Turn it on to let Azure DevOps complete this pull request when its policies pass.".to_owned(),
    };
    if active && !s.can_write() {
        help.push_str(" This window cannot write.");
    }
    let mut out = row()
        .key("pr-auto")
        .w_full()
        .gap(space::MD)
        .items_center()
        .role("group")
        .label("Auto-complete")
        .child(label("Auto-complete", t.second))
        .child(chip);
    out = out.child(col().w(0.0).grow(1.0).min_w(0.0).child(words(help, body_style(), t.second).wrap()));
    if s.can_write() && active {
        out = if o.pr.draft {
            out.child(
                pill(k, "Turn on", Look::Outline)
                    .disabled(true)
                    .help("Publish this draft before setting auto-complete.")
                    .on_press(|_: &mut App| {})
                    .build(k)
                    .key("pr-auto-set"),
            )
        } else if on {
            out.child(
                pill(k, "Turn off", Look::Outline)
                    .help("Cancel auto-complete; the pull request stays active and becomes manual.")
                    .on_press(|s: &mut App| s.plan_finish(Finish::CancelAutoComplete))
                    .build(k)
                    .key("pr-auto-cancel"),
            )
        } else {
            out.child(
                pill(k, "Turn on", Look::Outline)
                    .help("Auto-complete: choose merge options, then confirm in the write preview.")
                    .on_press(|s: &mut App| s.start_merge(true))
                    .build(k)
                    .key("pr-auto-set"),
            )
        };
    }
    out
}

pub(crate) fn state_line(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let blockers = o.blockers().count();
    let falling = has_conflicts(o);
    let text = match o.status {
        PrStatus::Completed => "Completed".to_owned(),
        PrStatus::Abandoned => "Abandoned".to_owned(),
        PrStatus::Active if falling => "Merge conflicts".to_owned(),
        PrStatus::Active if o.pr.draft => "Draft".to_owned(),
        PrStatus::Active if blockers > 0 => {
            format!("{blockers} required {} not passed", if blockers == 1 { "check has" } else { "checks have" })
        }
        PrStatus::Active => "Ready to complete".to_owned(),
    };
    let bad = o.status == PrStatus::Active && (falling || o.checks.iter().any(|c| c.blocking && c.failed()));
    let mut out = row()
        .key("pr-state")
        .w_full()
        .gap(space::MD)
        .items_center()
        .flex_wrap()
        .child(words(text, body_long_style(), if bad { t.danger } else { t.ink }).key("pr-status"));
    if o.status == PrStatus::Active && o.pr.draft && falling {
        out = out.child(chip(k, "Draft").key("pr-draft-chip"));
    }
    out = out.child(row().grow(1.0));
    if s.can_write() {
        match o.status {
            PrStatus::Active => {
                out = out.child(quiet(k, "pr-draft", if o.pr.draft { "Publish" } else { "Mark as draft" }, "", |s, _| s.plan_draft()));
                out = out.child(quiet_danger(
                    k,
                    "pr-abandon",
                    "Abandon",
                    "Abandon this pull request. It can be reactivated while it stays open here.",
                    |s, _| s.plan_finish(Finish::Abandon),
                ));
                if !o.pr.draft {
                    let ready = blockers == 0 && !falling;
                    out = out.child(
                        pill(k, "Complete", Look::Outline)
                            .disabled(!ready)
                            .on_press(|s: &mut App| s.start_merge(false))
                            .build(k)
                            .key("pr-complete"),
                    );
                }
            }
            PrStatus::Abandoned => {
                out = out.child(
                    pill(k, "Reactivate", Look::Outline)
                        .help("Reactivate this pull request so it is active again")
                        .on_press(|s: &mut App| s.plan_finish(Finish::Reactivate))
                        .build(k)
                        .key("pr-reactivate"),
                );
            }
            PrStatus::Completed => {}
        }
    }
    col().w_full().gap(space::MD).child(out).child(auto_line(s, k, o, blockers, falling))
}

fn conflict_label(kind: &str) -> &'static str {
    match kind {
        "editEdit" => "Edited in both branches",
        "addAdd" => "Added in both branches",
        "renameRename" => "Renamed in both branches",
        "editDelete" | "deleteEdit" => "Edited on one branch, deleted on the other",
        "renameDelete" | "deleteRename" => "Renamed on one branch, deleted on the other",
        "fileDirectory" | "directoryFile" | "folderFile" | "fileFolder" => "File and folder clash",
        _ => "Conflicting change",
    }
}

const CONFLICT_FILES_SHOWN: usize = 5;

pub(crate) fn conflict_panel(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let total = o.conflicts.total.max(o.conflicts.files.len() as u32);
    let heading = match total {
        0 => "Merge conflicts".to_owned(),
        1 => format!("1 file conflicts with {}", o.pr.target_branch),
        n => format!("{n} files conflict with {}", o.pr.target_branch),
    };
    let heading_help = heading.clone();
    let mut panel = col()
        .key("pr-conflict-panel")
        .w_full()
        .gap(space::MD)
        .px(space::LG)
        .py(space::DENSE)
        .fill(t.panel)
        // A flat Night Band field with the blocker's 2px error rule; no tinted, rounded box.
        // The hairline rows below carry the bottom edge, so the alarm colour only marks the rule.
        .border_sides([0.0, 0.0, 0.0, 2.0], t.danger)
        .child(
            row()
                .w_full()
                .gap(space::MD)
                .items_center()
                .child(icon(&crate::widgets::icons::WARNING, 15.0).color(t.danger))
                .child(words(heading, heading_style(), t.danger).key("pr-conflict-heading").w(0.0).grow(1.0).min_w(0.0).wrap_anywhere().help(heading_help)),
        )
        .child(words("This pull request cannot merge until the conflicts are resolved.", body_style(), t.ink).key("pr-conflict-summary").wrap())
        .child(
            words(
                format!(
                    "Resolve the conflicts on {} against {}, commit the resolution and push the branch. Azure DevOps checks the merge again automatically.",
                    o.pr.source_branch, o.pr.target_branch
                ),
                body_style(),
                t.second,
            )
            .key("pr-conflict-fix")
            .wrap(),
        );
    if o.pr.draft {
        panel = panel.child(
            words(
                "This pull request is also a draft. Publish it when the conflicts are resolved and it is ready for review.",
                body_style(),
                t.second,
            )
            .key("pr-conflict-draft")
            .wrap(),
        );
    }
    let files = &o.conflicts.files;
    let shown = if s.pulls.conflicts_open { files.len() } else { files.len().min(CONFLICT_FILES_SHOWN) };
    let capped = files.len() < total as usize;
    let toggle = if !files.is_empty() && files.len() > shown {
        let label = if capped { format!("Show all {} listed files", files.len()) } else { format!("Show all {} files", files.len()) };
        Some((label, true))
    } else if files.len() > CONFLICT_FILES_SHOWN && s.pulls.conflicts_open {
        Some(("Show fewer".to_owned(), false))
    } else {
        None
    };
    let mut actions = row().w_full().gap(space::MD).items_center().child(row().grow(1.0));
    if let Some((label, open_all)) = toggle {
        actions = actions.child(quiet(k, "pr-conflicts-toggle", &label, "", move |s, _| s.pulls.conflicts_open = open_all));
    }
    let url = o.url.clone();
    actions = actions.child(quiet(
        k,
        "pr-conflicts-open",
        "Open in Azure DevOps",
        "Resolve the merge conflicts on the source branch, then push it",
        move |s, tx| crate::widgets::browse::browse(s, tx, &url),
    ));
    panel = panel.child(actions);
    if !files.is_empty() {
        let mut list = col().key("pr-conflict-files").w_full();
        for (i, file) in files.iter().take(shown).enumerate() {
            let path = file.path.clone();
            list = list.child(
                row()
                    .key(format!("conflict-file-{i}"))
                    .w_full()
                    .min_w(0.0)
                    .py(space::XS)
                    .gap(space::LG)
                    .items_center()
                    .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                    .child(words(path.clone(), data_style(), t.ink).w(0.0).grow(1.0).min_w(0.0).truncate().help(path))
                    .child(words(conflict_label(&file.kind), body_small_style(), t.second).truncate()),
            );
        }
        panel = panel.child(list);
    }
    if capped && !files.is_empty() {
        panel = panel.child(
            words(
                format!(
                    "Only the first {} of {total} conflicting files could be read. Open the pull request in Azure DevOps for the rest.",
                    files.len()
                ),
                body_small_style(),
                t.second,
            )
            .key("pr-conflict-more")
            .wrap(),
        );
    }
    panel
}
