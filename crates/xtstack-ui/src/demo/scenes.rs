use std::time::Duration;

use rune::TextEdit;
use xtstack_core::accounts::account_book::{Finding, Place, Reach};
use xtstack_core::data::write_edits::{Finish, Upload};
use xtstack_core::model::{Area, FieldRule, Vote};
use xtstack_core::runs::run_model::{Multiplexer, RunState, Wait};
use xtstack_core::storage::saved_settings::{FontPrefs, ThemeChoice};

use crate::accounts::accounts_state::{Goal, Step};
use crate::app::{App, Screen};
use crate::data::write_queue_state::Snag;
use crate::demo::chart_canvas_view::Shown;
use crate::demo::chart_examples::Purpose;
use crate::demo::components_state::Group;
use crate::demo::demo_reads;
use crate::demo::demo_services::{HARBOUR, SIGNAL, WEB, id_of};
use crate::demo::scene_steps::{
    abandoned_overview, accounts, add_task, all_services, auto_complete_overview, breakdown, commented, completed_overview, conflict,
    conflict_overview, draft_conflict_overview, draft_overview, drafted, edited, failed, fill, flow, flow_on, item, line, live, long,
    marked, open, overview, pick, pull, query, refused, reopen, runs_of_other_agents, runs_of_other_holders, search, select, settings,
    sprint, tabs, taskboard, tested, tested_on, tracked_runs, trouble, typed_address, typed_palette,
};
use crate::pull_requests::pr_filter_state::Tab;
use crate::pull_requests::pr_page_state::PrPage;
use crate::pull_requests::pr_review_state::Compose;
use crate::shell::split_panes_state::Pane;
use crate::work_items::field_picker_state::Slot;
use crate::work_items::work_list_state::Facet;
use xtstack_kit::html_blocks::Fidelity;

pub type Scene = (&'static str, fn(&mut App));

fn showcase(s: &mut App, group: Group) {
    s.go(Screen::Components);
    s.showcase.group = group;
}

fn charts(s: &mut App, shown: Shown) {
    showcase(s, Group::Canvas);
    s.showcase.chart = shown;
}

pub const ALL: &[Scene] = &[
    ("home", |s| s.go(Screen::Home)),
    ("board", |s| s.go(Screen::Board)),
    ("repos", |s| s.go(Screen::Repos)),
    ("components-style", |s| showcase(s, Group::Style)),
    ("components-text", |s| showcase(s, Group::Text)),
    ("components-buttons", |s| showcase(s, Group::Buttons)),
    ("components-marks", |s| showcase(s, Group::Marks)),
    ("components-forms", |s| showcase(s, Group::Forms)),
    ("components-menus", |s| showcase(s, Group::Menus)),
    ("components-rows", |s| showcase(s, Group::Rows)),
    ("components-surfaces", |s| showcase(s, Group::Surfaces)),
    ("components-tables", |s| showcase(s, Group::Tables)),
    ("components-files", |s| showcase(s, Group::Files)),
    ("components-panes", |s| showcase(s, Group::Panes)),
    ("components-canvas", |s| showcase(s, Group::Canvas)),
    ("charts-trend", |s| charts(s, Shown::Group(Purpose::Trend))),
    ("charts-parts", |s| charts(s, Shown::Group(Purpose::Parts))),
    ("charts-spread", |s| charts(s, Shown::Group(Purpose::Spread))),
    ("charts-relation", |s| charts(s, Shown::Group(Purpose::Relation))),
    ("charts-flow", |s| charts(s, Shown::Group(Purpose::Flow))),
    ("charts-structure", |s| charts(s, Shown::Group(Purpose::Structure))),
    ("charts-time", |s| charts(s, Shown::Group(Purpose::Time))),
    ("charts-one", |s| charts(s, Shown::One(2))),
    ("charts-all", |s| charts(s, Shown::All)),
    ("components-icons", |s| showcase(s, Group::Icons)),
    ("components-dialog", |s| {
        showcase(s, Group::Surfaces);
        s.showcase.dialog = true;
    }),
    ("runs", |s| {
        tracked_runs(s);
        s.go(Screen::Runs);
    }),
    ("runs-agents", |s| {
        runs_of_other_agents(s);
        s.go(Screen::Runs);
    }),
    ("runs-holders", |s| {
        runs_of_other_holders(s);
        s.go(Screen::Runs);
    }),
    ("runs-empty", |s| s.go(Screen::Runs)),
    ("runs-trouble", |s| {
        tracked_runs(s);
        s.runs.list.retain(|run| !run.seen);
        s.runs.list.iter_mut().for_each(|run| run.state = RunState::NeedsYou(Wait::Other));
        s.runs.trouble = vec![(Multiplexer::Rex, "the server is not running".into())];
        s.go(Screen::Runs);
    }),
    ("task-start", |s| {
        marked(s);
        s.start_task_here();
    }),
    ("task-resolve", |s| {
        s.go(Screen::PrList);
        s.flip_all_marks(Screen::PrList);
        s.start_task_here();
        if let Some(form) = &mut s.runs.start {
            (form.each, form.show_prompt) = (true, true);
            form.extra = TextEdit::new("Start with the merge conflicts.");
        }
    }),
    ("task-problem", |s| {
        item(s, Fidelity::Editable);
        s.start_task_here();
        s.dash.settings.runs.multiplexer = Multiplexer::Rex;
        if let Some(ready) = &mut s.runs.ready {
            ready.holder = Err(Multiplexer::Rex.refusal("Rex is not installed, or its command `rex` was not found."));
        }
    }),
    ("inbox-selected", |s| {
        s.go(Screen::PrList);
        s.flip_all_marks(Screen::PrList);
    }),
    ("home-kanagawa", |s| {
        s.go(Screen::Home);
        s.dash.settings.theme = ThemeChoice::Kanagawa;
    }),
    ("home-project", |s| {
        s.go(Screen::Home);
        s.choose_project("river-demo/Lantern");
    }),
    ("home-empty", |s| {
        s.go(Screen::Home);
        s.dash.view.groups.clear();
        s.dash.view.waiting.clear();
        s.dash.view.need_you = 0;
        s.dash.view.fresh = 0;
        s.dash.view.elsewhere = 0;
        s.dash.chosen = None;
    }),
    ("home-reading", |s| {
        s.go(Screen::Home);
        s.dash.data = None;
    }),
    ("home-error", |s| {
        s.go(Screen::Home);
        s.dash.error = Some("north-demo: 503. Azure DevOps is not available.".into());
    }),
    ("palette", |s| s.palette = Some(typed_palette(""))),
    ("palette-words", |s| s.palette = Some(typed_palette("room picker"))),
    ("palette-id", |s| s.palette = Some(typed_palette("1234"))),
    ("settings", |s| {
        settings(s, crate::settings::settings_state::TableTab::Work, ThemeChoice::NightAscent, FontPrefs::default());
    }),
    ("settings-sprint", |s| {
        settings(s, crate::settings::settings_state::TableTab::Sprint, ThemeChoice::NightAscent, FontPrefs::default());
    }),
    ("settings-query", |s| {
        settings(s, crate::settings::settings_state::TableTab::Query, ThemeChoice::NightAscent, FontPrefs::default());
    }),
    ("settings-agents", |s| {
        settings(s, crate::settings::settings_state::TableTab::Work, ThemeChoice::NightAscent, FontPrefs::default());
        s.flip_agents();
    }),
    ("agents-on", |s| {
        s.go(Screen::Work);
        s.dash.settings.agents = true;
    }),
    ("settings-gruvbox", |s| {
        settings(s, crate::settings::settings_state::TableTab::Work, ThemeChoice::Gruvbox, FontPrefs::default());
    }),
    ("settings-kanagawa", |s| {
        settings(s, crate::settings::settings_state::TableTab::Work, ThemeChoice::Kanagawa, FontPrefs::default());
    }),
    ("settings-catppuccin", |s| {
        settings(s, crate::settings::settings_state::TableTab::Work, ThemeChoice::Catppuccin, FontPrefs::default());
    }),
    ("settings-inter", |s| {
        settings(s, crate::settings::settings_state::TableTab::Work, ThemeChoice::NightAscent, FontPrefs::new("Inter", "JetBrains Mono"));
    }),
    ("settings-ibm-plex", |s| {
        settings(
            s,
            crate::settings::settings_state::TableTab::Work,
            ThemeChoice::NightAscent,
            FontPrefs::new("IBM Plex Sans", "IBM Plex Mono"),
        );
    }),
    ("settings-system-font", |s| {
        settings(
            s,
            crate::settings::settings_state::TableTab::Work,
            ThemeChoice::NightAscent,
            FontPrefs::new(FontPrefs::SYSTEM_TEXT, FontPrefs::SYSTEM_DATA),
        );
    }),
    ("settings-font-list", |s| {
        settings(s, crate::settings::settings_state::TableTab::Work, ThemeChoice::NightAscent, FontPrefs::default());
        s.font_picks[0].step(xtstack_kit::base::ComboboxEvent::Toggle { current: None });
    }),
    ("work", |_| {}),
    ("bell", |s| {
        s.go(Screen::Home);
        s.open_menu = Some(crate::shell::notifications_state::BELL);
    }),
    ("bell-blocked", |s| {
        s.go(Screen::Home);
        s.dash.banners = Some(false);
        s.open_menu = Some(crate::shell::notifications_state::BELL);
    }),
    ("bell-empty", |s| {
        s.go(Screen::Home);
        s.dash.told.clear();
        s.open_menu = Some(crate::shell::notifications_state::BELL);
    }),
    ("work-columns", |s| s.open_menu = Some("work-columns")),
    ("work-gruvbox", |s| {
        s.dash.settings.theme = ThemeChoice::Gruvbox;
    }),
    ("work-inter", |s| {
        s.dash.settings.fonts = FontPrefs::new("Inter", "JetBrains Mono");
    }),
    ("work-selected", |s| select(s, Fidelity::Editable)),
    ("work-table-text", |s| select(s, Fidelity::Table)),
    ("work-formatted-text", |s| select(s, Fidelity::Formatted)),
    ("work-filtered", |s| {
        s.set_filter(Facet::Org, Some("river-demo".into()));
        s.set_filter(Facet::State, Some("Active".into()));
        s.missing_plan = true;
        s.refilter();
    }),
    ("work-filter-menu", |s| {
        s.open_work_filter();
        s.open_menu = Some(Facet::State.key());
    }),
    ("work-filter-two", |s| {
        s.toggle_filter(Facet::State, "Active");
        s.toggle_filter(Facet::State, "New");
        s.open_work_filter();
        s.open_menu = Some(Facet::State.key());
    }),
    ("work-missing", |s| {
        s.missing_plan = true;
        s.refilter();
    }),
    ("work-saved-list", |s| {
        s.stale_at = Some("25 Dec 17:40".into());
        s.refreshing = true;
    }),
    ("bulk", |s| {
        marked(s);
        s.open_many();
    }),
    ("bulk-review", |s| {
        marked(s);
        s.open_many();
        if let Some(many) = &mut s.many {
            many.state = Some("Closed".into());
            many.remaining = TextEdit::new("0");
        }
        s.plan_many();
    }),
    ("breakdown", breakdown),
    ("breakdown-review", |s| {
        breakdown(s);
        s.plan_split();
    }),
    ("work-same-id", |s| search(s, "1234")),
    ("work-empty", |s| search(s, "no such words")),
    ("work-loading", |s| {
        s.loading = true;
        s.accounts.clear();
        s.items.clear();
        s.listed = 0;
        s.refilter();
    }),
    ("work-error", |s| trouble(s, &[("summit-demo", Area::Items)])),
    ("work-errors", failed),
    ("work-errors-list", |s| {
        failed(s);
        s.show_errors = true;
    }),
    ("work-edited", edited),
    ("review-changes", |s| {
        edited(s);
        s.open_review();
    }),
    ("review-expired", |s| {
        edited(s);
        s.open_review();
        s.skew = Duration::from_secs(16 * 60);
    }),
    ("review-conflict", |s| {
        edited(s);
        conflict(s);
        s.open_review();
        s.confirm_review();
    }),
    ("work-notice", |s| {
        edited(s);
        s.open_review();
        s.confirm_review();
    }),
    ("delete", |s| {
        select(s, Fidelity::Editable);
        s.open_delete();
    }),
    ("delete-ready", |s| {
        select(s, Fidelity::Editable);
        s.open_delete();
        if let Some(d) = &mut s.delete {
            d.typed = TextEdit::new(d.item.rsplit('/').next().unwrap_or_default());
        }
    }),
    ("delete-item", |s| {
        item(s, Fidelity::Editable);
        s.open_delete();
    }),
    ("project-menu", |s| {
        s.switcher.step(xtstack_kit::base::ComboboxEvent::Toggle { current: Some(crate::shell::project_scope_state::ALL_PROJECTS) });
    }),
    ("project-work", |s| s.choose_project("river-demo/Lantern")),
    ("project-empty", |s| {
        s.choose_project("river-demo/Lantern");
        search(s, "summit words");
    }),
    ("tabs", |s| {
        tabs(s, false);
        s.choose_project(&id_of(HARBOUR));
        s.go(Screen::Work);
    }),
    ("tabs-prs", |s| {
        tabs(s, false);
        s.choose_project(&id_of(SIGNAL));
        s.go(Screen::PrList);
    }),
    ("tabs-home", |s| {
        tabs(s, false);
        s.choose_project(crate::app::ALL_PROJECTS);
        s.go(Screen::Home);
    }),
    ("tabs-item", |s| {
        tabs(s, false);
        s.choose_project(&id_of(WEB));
        s.go(Screen::Work);
        let at = s.visible[1];
        s.open_item(at);
    }),
    ("tabs-sprint", |s| {
        tabs(s, false);
        s.choose_project(&id_of(WEB));
        s.go(Screen::Sprint);
    }),
    ("tabs-many", |s| {
        tabs(s, true);
        s.choose_project(&id_of(WEB));
        s.go(Screen::Work);
    }),
    ("tabs-picker", |s| {
        tabs(s, false);
        s.switcher.step(xtstack_kit::base::ComboboxEvent::Toggle { current: Some(crate::app::ALL_PROJECTS) });
    }),
    // Jira has no pull requests, so the screen says so.
    ("tabs-gap", |s| {
        tabs(s, false);
        s.choose_project(&id_of(WEB));
        s.go(Screen::PrList);
    }),
    // A tab from the last run whose project no account gives.
    ("tabs-waiting", |s| {
        tabs(s, false);
        s.choose_project(&id_of(HARBOUR));
        s.projects.retain(|p| p.org != HARBOUR.0);
        s.project = None;
    }),
    ("project-inbox", |s| {
        s.choose_project("river-demo/Lantern");
        s.go(Screen::PrList);
    }),
    ("item", |s| item(s, Fidelity::Editable)),
    ("item-table-text", |s| item(s, Fidelity::Table)),
    ("item-edited", |s| {
        edited(s);
        reopen(s);
    }),
    ("item-picker", |s| {
        item(s, Fidelity::Editable);
        s.choosers.entry(Slot::Assignee).or_default().step(xtstack_kit::base::ComboboxEvent::Toggle { current: None });
    }),
    ("item-comment", |s| {
        commented(s);
    }),
    ("item-comment-review", |s| {
        commented(s);
        s.plan_comment();
    }),
    ("item-attach", |s| {
        item(s, Fidelity::Editable);
        let bytes: std::sync::Arc<[u8]> = std::sync::Arc::from(&include_bytes!("shot.png")[..]);
        s.plan_attach(vec![
            Upload { name: "demo-before.png".into(), bytes: bytes.clone(), url: None },
            Upload { name: "demo-after.png".into(), bytes, url: None },
        ]);
    }),
    ("live-review", |s| {
        live(s);
        edited(s);
        s.open_review();
    }),
    ("live-unconfirmed", |s| {
        live(s);
        s.keyring.book.places.iter_mut().for_each(|p| p.confirmed = false);
        edited(s);
        s.open_review();
    }),
    ("live-sending", |s| {
        live(s);
        edited(s);
        s.open_review();
        s.confirm_review();
    }),
    ("live-unsure", |s| {
        live(s);
        edited(s);
        s.open_review();
        s.out.snag = Some(Snag { text: "DEMO: summit-demo did not answer in 30 seconds.".into(), unsure: true });
        s.out.unsure = Some(xtstack_core::data::write_errors::WriteError::Setup("DEMO".into()));
    }),
    ("item-followed", |s| {
        item(s, Fidelity::Editable);
        let child = s.selected.as_ref().and_then(|key| s.details[key].children.first().cloned());
        if let Some(child) = child {
            s.follow(&child);
        }
    }),
    ("item-loading", |s| {
        item(s, Fidelity::Editable);
        s.details.clear();
        s.item_loading.extend(s.selected.clone());
    }),
    ("item-error", |s| {
        item(s, Fidelity::Editable);
        s.details.clear();
        if let Some(key) = s.selected.clone() {
            s.item_errors
                .insert(key, "DEMO: cannot read this work item as alex.demo@example.com on summit-demo: HTTP 403: no permission.".into());
        }
    }),
    ("sprint-choose", |s| s.go(Screen::Sprint)),
    ("sprint", |s| {
        sprint(s);
        s.set_everyone(true);
    }),
    ("sprint-columns", |s| {
        sprint(s);
        s.set_everyone(true);
        s.open_menu = Some("sprint-columns");
    }),
    ("sprint-selected", |s| {
        sprint(s);
        s.set_everyone(true);
        pick(s, 1);
    }),
    ("sprint-mine", sprint),
    ("sprint-missing", |s| {
        sprint(s);
        s.set_everyone(true);
        s.toggle_board_missing();
    }),
    ("sprint-taskboard", taskboard),
    ("sprint-moved", |s| {
        taskboard(s);
        if let Some(index) = s.column_cards("New").first().copied() {
            s.move_card(index, "Active");
        }
    }),
    ("sprint-scope", |s| {
        sprint(s);
        s.board.notes.push("DEMO: alex.demo@example.com on north-demo: list teams failed: HTTP 401: the PAT is wrong or expired, or lacks scope Project and Team (read)".into());
    }),
    ("sprint-error", |s| {
        sprint(s);
        s.board.error = Some("DEMO: alex.demo@example.com on north-demo: list project sprints failed: HTTP 403: no permission; check access rights and scope Work Items (read)".into());
    }),
    ("sprint-empty", |s| {
        s.choose_project("summit-demo/Compass");
        s.go(Screen::Sprint);
        s.choose_sprint(0);
        s.set_everyone(true);
    }),
    ("query", query),
    ("query-results", |s| {
        query(s);
        s.open_saved("server/open-tasks");
    }),
    ("query-columns", |s| {
        query(s);
        s.open_saved("server/open-tasks");
        s.open_menu = Some("query-columns");
    }),
    ("query-tree", |s| {
        query(s);
        s.open_saved("server/stories");
        pick(s, 0);
    }),
    ("query-group", |s| {
        query(s);
        s.open_saved("server/urgent");
    }),
    ("query-text", |s| {
        query(s);
        s.open_saved("server/open-tasks");
        s.queries.show_text = true;
    }),
    ("query-text-only", |s| {
        query(s);
        s.open_saved("server/reopened");
        s.queries.show_text = false;
    }),
    ("query-field-menu", |s| {
        query(s);
        s.open_menu = Some("clause-field-1");
    }),
    ("query-saved", |s| {
        query(s);
        s.open_saved("server/open-tasks");
        s.queries.set_value(2, "@Me");
        s.queries.name = TextEdit::new("DEMO my list");
        s.save_query();
    }),
    ("keys", |s| s.show_keys = true),
    ("leave", |s| {
        edited(s);
        s.may_leave();
    }),
    ("work-outside", |s| {
        edited(s);
        s.set_filter(Facet::Org, Some("river-demo".into()));
    }),
    ("work-bad-field", |s| {
        select(s, Fidelity::Editable);
        if let Some(draft) = &mut s.draft {
            draft.finish = TextEdit::new("soon");
            draft.remaining = TextEdit::new("");
        }
    }),
    ("inbox-search", |s| {
        s.go(Screen::PrList);
        let url = crate::shell::urls::pr_url(&s.prs[3]);
        s.pr_search = TextEdit::new(format!("{url} https://dev.azure.com/north-demo/Orchard/_git/api-demo/pullrequest/99999"));
        s.refilter_prs();
    }),
    ("pr-overview", overview),
    ("pr-draft-overview", draft_overview),
    ("pr-auto-complete", auto_complete_overview),
    ("pr-completed", completed_overview),
    ("pr-abandoned", abandoned_overview),
    ("pr-conflict-overview", conflict_overview),
    ("pr-draft-conflict-overview", draft_conflict_overview),
    ("pr-activity", |s| {
        overview(s);
        s.show_page(PrPage::Activity);
    }),
    ("pr-merge", |s| {
        overview(s);
        s.start_merge(true);
    }),
    ("pr-merge-review", |s| {
        overview(s);
        s.start_merge(true);
        s.plan_merge();
    }),
    ("pr-abandon", |s| {
        overview(s);
        s.plan_finish(Finish::Abandon);
    }),
    ("pull-new", |s| {
        pull(s);
    }),
    ("pull-review", |s| {
        pull(s);
        s.plan_pull();
    }),
    ("review-panes-hidden", |s| {
        open(s);
        s.widths.fold(Pane::Files, Some(true));
    }),
    ("review-thread", |s| {
        open(s);
        s.show_page(PrPage::Overview);
        s.open_thread = s.threads.iter().find(|t| t.line.is_none()).map(|t| t.id);
    }),
    ("review-sent", |s| {
        open(s);
        s.vote = Vote::Approved;
        s.open_submit();
        s.confirm_submit();
    }),
    ("create", |s| {
        s.choose_project("north-demo/Orchard");
        s.open_new_item();
    }),
    ("create-all-projects", |s| s.open_new_item()),
    ("create-required", |s| {
        let mut info = demo_reads::kind("Task");
        let rule = |field: &str, name: &str, allowed: &[&str]| FieldRule {
            field: field.into(),
            name: name.into(),
            required: true,
            allowed: allowed.iter().map(|a| (*a).to_owned()).collect(),
            default: None,
            help: String::new(),
        };
        info.fields.extend([rule("Custom.Team", "Delivery team", &["Red", "Blue"]), rule("Custom.Reason", "Reason", &[])]);
        s.library.rules.insert((("north-demo".into(), "orchard".into()), "Task".into()), info);
        s.choose_project("north-demo/Orchard");
        s.open_new_item();
        s.create.as_mut().map(fill).unwrap_or_default();
    }),
    ("create-story", |s| {
        s.choose_project("north-demo/Orchard");
        s.open_new_item();
        s.set_create_kind("User Story");
    }),
    ("create-task", |s| {
        add_task(s);
        s.create.as_mut().map(fill).unwrap_or_default();
    }),
    ("create-review", |s| {
        add_task(s);
        s.create.as_mut().map(fill).unwrap_or_default();
        s.review_create();
    }),
    ("review-long-text", |s| {
        long(s);
        s.open_review();
    }),
    ("review-long-conflict", |s| {
        long(s);
        conflict(s);
        s.open_review();
        s.confirm_review();
    }),
    ("inbox", |s| s.go(Screen::PrList)),
    ("inbox-mine", |s| {
        s.go(Screen::PrList);
        s.set_tab(Tab::Mine);
    }),
    ("inbox-active", |s| {
        s.go(Screen::PrList);
        s.set_tab(Tab::Active);
    }),
    ("inbox-completed", |s| {
        s.go(Screen::PrList);
        s.set_tab(Tab::Completed);
    }),
    ("inbox-repo", |s| {
        s.go(Screen::PrList);
        s.set_tab(Tab::Active);
        if let Some(repo) = s.pr_repo_choices().first().cloned() {
            s.set_pr_repo(Some(repo));
        }
    }),
    ("inbox-creator", |s| {
        s.go(Screen::PrList);
        s.set_tab(Tab::Active);
        if let Some(creator) = s.pr_creator_choices().first().cloned() {
            s.set_pr_creator(Some(creator));
        }
    }),
    ("inbox-contributor", |s| {
        s.go(Screen::PrList);
        s.set_tab(Tab::Active);
        s.set_pr_contributor(Some("Kim Example".into()));
    }),
    ("inbox-status-menu", |s| {
        s.go(Screen::PrList);
        s.set_tab(Tab::Active);
        s.open_menu = Some("pr-status");
    }),
    ("inbox-status", |s| {
        s.go(Screen::PrList);
        s.set_tab(Tab::Active);
        s.set_pr_status(Some("Merge conflicts".into()));
    }),
    ("inbox-filtered", |s| {
        s.go(Screen::PrList);
        s.set_tab(Tab::Active);
        if let Some(repo) = s.pr_repo_choices().first().cloned() {
            let creator = s.prs.iter().find(|pr| pr.repo == repo && s.in_tab(pr, Tab::Active)).map(|pr| pr.author.clone());
            s.set_pr_repo(Some(repo));
            if let Some(creator) = creator {
                s.set_pr_creator(Some(creator));
            }
        }
    }),
    ("inbox-follow-up", |s| {
        s.go(Screen::PrList);
        s.set_tab(Tab::Active);
    }),
    ("review", open),
    ("review-split", |s| {
        open(s);
        s.set_split(true);
    }),
    ("review-compose", |s| {
        open(s);
        s.show_page(PrPage::Overview);
        s.compose = Some(Compose { target: line(0, 20), body: TextEdit::new("DEMO: is this limit right?"), editing: None });
        s.annotate();
    }),
    ("review-draft", drafted),
    ("review-vote", |s| {
        open(s);
        s.open_menu = Some("vote");
    }),
    ("submit", |s| {
        drafted(s);
        s.open_submit();
    }),
    ("submit-new-push", |s| {
        drafted(s);
        s.pushed = vec![0, 1];
        s.open_submit();
        s.confirm_submit();
    }),
    ("review-new-push-file", |s| {
        drafted(s);
        s.pushed = vec![0, 1];
        s.show_changed(&mut rune::Tx::default());
    }),
    ("review-partial", |s| {
        open(s);
        if let Some(d) = &mut s.detail {
            d.errors.push("DEMO: 2 binary files are not shown.".into());
        }
    }),
    ("review-loading", |s| {
        open(s);
        s.detail = None;
        s.pr_loading = true;
    }),
    ("review-error", |s| {
        open(s);
        s.detail = None;
        s.pr_error = Some("401 from north-demo as robin.demo@example.com. The token is wrong, expired or has no Code scope.".into());
    }),
    ("accounts", accounts),
    ("accounts-expiring", |s| {
        accounts(s);
        let soon = [Some(s.today.plus(6)), Some(s.today.plus(-2)), None];
        for (holder, day) in s.keyring.book.holders.iter_mut().zip(soon) {
            holder.expires = day.map(|d| d.to_string());
        }
        s.keyring.book.holders[3].enabled = false;
        s.keyring.book.places[1].confirmed = false;
    }),
    ("accounts-trouble", |s| {
        accounts(s);
        s.keyring.trouble = Some(refused());
    }),
    ("accounts-remove", |s| {
        accounts(s);
        let holder = &s.keyring.book.holders[0];
        s.keyring.removing = Some((holder.org.clone(), holder.account.clone()));
    }),
    ("accounts-route", |s| {
        accounts(s);
        s.keyring.menu = Some("route-code-north-demo/Orchard".into());
    }),
    ("accounts-imported", |s| {
        accounts(s);
        s.keyring.book.places.iter_mut().for_each(|p| p.confirmed = false);
        s.keyring.notes = vec![
            "PAT `demo-old` was not imported: an account has one PAT for each organization, and another PAT of alex.demo@example.com on north-demo reads the same or more.".into(),
            "PAT `demo-dead` for summit-demo was not imported. HTTP 401. Azure DevOps refused the PAT for summit-demo. It is wrong, expired, revoked, or made for another organization.".into(),
        ];
    }),
    ("add-first", |s| {
        flow(s, Step::Address);
        s.keyring.book = Default::default();
        s.keyring.can_import = true;
        s.accounts.clear();
    }),
    ("add-address", |s| {
        flow(s, Step::Address);
        typed_address(s, "https://dev.azure.com/north-demo/Harbour/_boards");
    }),
    ("add-address-wrong", |s| {
        flow(s, Step::Address);
        typed_address(s, "https://example.com/north-demo");
    }),
    ("add-scopes", |s| flow(s, Step::Scopes)),
    ("add-pat", |s| flow(s, Step::Token)),
    ("add-pat-refused", |s| {
        flow(s, Step::Token);
        s.keyring.trouble = Some(refused());
    }),
    ("add-access", |s| {
        flow(s, Step::Access);
        tested(s);
    }),
    ("add-projects", |s| {
        flow(s, Step::Projects);
        tested(s);
    }),
    ("add-projects-unlisted", |s| {
        flow(s, Step::Projects);
        tested(s);
        if let Some(flow) = &mut s.keyring.flow {
            flow.find = TextEdit::new("Mead");
            if let Some(verdict) = &mut flow.verdict {
                verdict.projects.clear();
                let note = "HTTP 401. The PAT signs in, so it probably has no scope Project and Team (read). Edit the PAT on the token page, add the scope, then check again.";
                verdict.listing = Finding { reach: Reach::NoAccess, note: note.into() };
            }
        }
    }),
    ("add-summary", |s| {
        flow(s, Step::Summary);
        tested(s);
        if let Some(flow) = &mut s.keyring.flow {
            let place = |project: &str| Place {
                org: "north-demo".into(),
                project: project.into(),
                work: Some(crate::demo::NEW_ACCOUNT.into()),
                code: None,
                confirmed: false,
            };
            flow.places = vec![place("Harbour"), place("Meadow")];
        }
    }),
    ("replace-pat", |s| {
        flow(s, Step::Token);
        if let Some(flow) = &mut s.keyring.flow {
            flow.goal = Goal::Replace;
            flow.account = Some(crate::demo::WORK_ACCOUNT.into());
        }
    }),
    ("accounts-services", all_services),
    ("accounts-services-end", |s| {
        all_services(s);
        s.keyring.book.holders.retain(|h| h.org.contains(':'));
        s.keyring.book.places.retain(|p| p.org.contains(':'));
    }),
    ("accounts-remove-shared", |s| {
        all_services(s);
        s.ask_remove("github:north-demo/harbour-web", crate::demo::NEW_LOGIN);
    }),
    ("accounts-remove-token", |s| {
        all_services(s);
        s.ask_remove("gitlab:gitlab.example.com/river-demo/tools/lantern", crate::demo::NEW_LOGIN);
    }),
    ("add-github", |s| flow_on(s, "https://github.com/north-demo/harbour-web", Step::Address)),
    ("add-github-saved", |s| {
        all_services(s);
        flow_on(s, "github.com/north-demo/harbour-docs", Step::Address);
        s.flow_address_typed();
    }),
    ("add-github-scopes", |s| flow_on(s, "github.com/north-demo/harbour-web", Step::Scopes)),
    ("add-github-access", |s| {
        all_services(s);
        flow_on(s, "github.com/north-demo/harbour-docs", Step::Access);
        tested_on(s);
    }),
    ("add-github-summary", |s| {
        flow_on(s, "github.com/north-demo/harbour-web", Step::Summary);
        tested_on(s);
    }),
    ("add-gitlab", |s| flow_on(s, "gitlab.example.com/river-demo/tools/lantern", Step::Address)),
    ("add-gitlab-scopes", |s| flow_on(s, "gitlab.example.com/river-demo/tools/lantern", Step::Scopes)),
    ("add-jira-wrong", |s| {
        flow_on(s, "summit-demo.atlassian.net/COMP", Step::Address);
        typed_address(s, "summit-demo.atlassian.net");
    }),
    ("add-jira-scopes", |s| flow_on(s, "summit-demo.atlassian.net/COMP", Step::Scopes)),
    ("add-jira-token", |s| flow_on(s, "summit-demo.atlassian.net/COMP", Step::Token)),
    ("add-jira-summary", |s| {
        flow_on(s, "summit-demo.atlassian.net/COMP", Step::Summary);
        tested_on(s);
    }),
    ("replace-token-shared", |s| {
        all_services(s);
        flow_on(s, "github.com/north-demo/harbour-web", Step::Scopes);
        if let Some(flow) = &mut s.keyring.flow {
            flow.goal = Goal::Replace;
            flow.account = Some(crate::demo::NEW_LOGIN.into());
        }
    }),
];
