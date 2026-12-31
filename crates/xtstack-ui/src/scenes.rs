use std::time::Duration;

use rune::TextEdit;
use rune_kit::diff::{LineRange, LineRef, Side};
use xtstack_core::accounts::{Finding, Place, Reach, Trouble};
use xtstack_core::model::{Area, Fault, FieldRule, Hours, PrStatus, Vote};
use xtstack_core::store::{FontPrefs, ThemeChoice};
use xtstack_core::write::{Finish, Upload};

use crate::app::{
    App, Compose, DraftComment, Facet, Flow, Goal, Mode, NewItem, Pane, PrPage, Screen, Slot, Snag,
    Step, Tab, Target,
};
use crate::demo;
use crate::html::{Fidelity, fidelity};

fn typed_palette(words: &str) -> crate::app::Palette {
    crate::app::Palette {
        text: TextEdit::new(words),
        ..crate::app::Palette::default()
    }
}

fn settings(s: &mut App, table: crate::app::TableTab, theme: ThemeChoice, fonts: FontPrefs) {
    let emails = vec![
        (
            "alex.demo@example.com".to_owned(),
            TextEdit::new("alex@demo.example"),
        ),
        ("robin.demo@example.com".to_owned(), TextEdit::new("")),
    ];
    s.dash.settings.theme = theme;
    s.dash.settings.fonts = fonts;
    s.settings = Some(crate::app::SettingsForm {
        emails,
        log: crate::demo::write_log(),
        table,
        ask_agents: false,
    });
}

pub type Scene = (&'static str, fn(&mut App));

pub const ALL: &[Scene] = &[
    ("home", |s| s.go(Screen::Home)),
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
    ("palette-words", |s| {
        s.palette = Some(typed_palette("room picker"))
    }),
    ("palette-id", |s| s.palette = Some(typed_palette("1234"))),
    ("settings", |s| {
        settings(
            s,
            crate::app::TableTab::Work,
            ThemeChoice::NightAscent,
            FontPrefs::default(),
        );
    }),
    ("settings-sprint", |s| {
        settings(
            s,
            crate::app::TableTab::Sprint,
            ThemeChoice::NightAscent,
            FontPrefs::default(),
        );
    }),
    ("settings-query", |s| {
        settings(
            s,
            crate::app::TableTab::Query,
            ThemeChoice::NightAscent,
            FontPrefs::default(),
        );
    }),
    ("settings-agents", |s| {
        settings(
            s,
            crate::app::TableTab::Work,
            ThemeChoice::NightAscent,
            FontPrefs::default(),
        );
        s.flip_agents();
    }),
    ("agents-on", |s| {
        s.go(Screen::Work);
        s.dash.settings.agents = true;
    }),
    ("settings-gruvbox", |s| {
        settings(
            s,
            crate::app::TableTab::Work,
            ThemeChoice::Gruvbox,
            FontPrefs::default(),
        );
    }),
    ("settings-kanagawa", |s| {
        settings(
            s,
            crate::app::TableTab::Work,
            ThemeChoice::Kanagawa,
            FontPrefs::default(),
        );
    }),
    ("settings-catppuccin", |s| {
        settings(
            s,
            crate::app::TableTab::Work,
            ThemeChoice::Catppuccin,
            FontPrefs::default(),
        );
    }),
    ("settings-inter", |s| {
        settings(
            s,
            crate::app::TableTab::Work,
            ThemeChoice::NightAscent,
            FontPrefs::new("Inter", "JetBrains Mono"),
        );
    }),
    ("settings-ibm-plex", |s| {
        settings(
            s,
            crate::app::TableTab::Work,
            ThemeChoice::NightAscent,
            FontPrefs::new("IBM Plex Sans", "IBM Plex Mono"),
        );
    }),
    ("settings-system-font", |s| {
        settings(
            s,
            crate::app::TableTab::Work,
            ThemeChoice::NightAscent,
            FontPrefs::new(FontPrefs::SYSTEM_TEXT, FontPrefs::SYSTEM_DATA),
        );
    }),
    ("settings-font-list", |s| {
        settings(
            s,
            crate::app::TableTab::Work,
            ThemeChoice::NightAscent,
            FontPrefs::default(),
        );
        s.font_picks[0].step(rune_kit::ComboboxEvent::Toggle { current: None });
    }),
    ("work", |_| {}),
    ("bell", |s| {
        s.go(Screen::Home);
        s.open_menu = Some(crate::app::BELL);
    }),
    ("bell-blocked", |s| {
        s.go(Screen::Home);
        s.dash.banners = Some(false);
        s.open_menu = Some(crate::app::BELL);
    }),
    ("bell-empty", |s| {
        s.go(Screen::Home);
        s.dash.told.clear();
        s.open_menu = Some(crate::app::BELL);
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
    ("work-error", |s| {
        trouble(s, &[("summit-demo", Area::Items)])
    }),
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
        s.switcher.step(rune_kit::ComboboxEvent::Toggle {
            current: Some(crate::app::ALL_PROJECTS),
        });
    }),
    ("project-work", |s| s.choose_project("river-demo/Lantern")),
    ("project-empty", |s| {
        search(s, "summit words");
        s.choose_project("river-demo/Lantern");
    }),
    ("project-inbox", |s| {
        s.choose_project("river-demo/Lantern");
        s.go(Screen::Inbox);
    }),
    ("item", |s| item(s, Fidelity::Editable)),
    ("item-table-text", |s| item(s, Fidelity::Table)),
    ("item-edited", |s| {
        edited(s);
        reopen(s);
    }),
    ("item-picker", |s| {
        item(s, Fidelity::Editable);
        s.choosers
            .entry(Slot::Assignee)
            .or_default()
            .step(rune_kit::ComboboxEvent::Toggle { current: None });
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
        let bytes: std::sync::Arc<[u8]> =
            std::sync::Arc::from(&include_bytes!("demo/shot.png")[..]);
        s.plan_attach(vec![
            Upload {
                name: "demo-before.png".into(),
                bytes: bytes.clone(),
                url: None,
            },
            Upload {
                name: "demo-after.png".into(),
                bytes,
                url: None,
            },
        ]);
    }),
    ("live-review", |s| {
        live(s);
        edited(s);
        s.open_review();
    }),
    ("live-unconfirmed", |s| {
        live(s);
        s.keyring
            .book
            .places
            .iter_mut()
            .for_each(|p| p.confirmed = false);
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
        s.out.snag = Some(Snag {
            text: "DEMO: summit-demo did not answer in 30 seconds.".into(),
            unsure: true,
        });
        s.out.unsure = Some(xtstack_core::write::WriteError::Setup("DEMO".into()));
    }),
    ("item-followed", |s| {
        item(s, Fidelity::Editable);
        let child = s
            .selected
            .as_ref()
            .and_then(|key| s.details[key].children.first().cloned());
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
            s.item_errors.insert(key, "DEMO: cannot read this work item as alex.demo@example.com on summit-demo: HTTP 403: no permission.".into());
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
        s.go(Screen::Inbox);
        let url = crate::app::pr_url(&s.prs[3]);
        s.pr_search = TextEdit::new(format!(
            "{url} https://dev.azure.com/north-demo/Orchard/_git/api-demo/pullrequest/99999"
        ));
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
        let mut info = demo::kind("Task");
        let rule = |field: &str, name: &str, allowed: &[&str]| FieldRule {
            field: field.into(),
            name: name.into(),
            required: true,
            allowed: allowed.iter().map(|a| (*a).to_owned()).collect(),
            default: None,
            help: String::new(),
        };
        info.fields.extend([
            rule("Custom.Team", "Delivery team", &["Red", "Blue"]),
            rule("Custom.Reason", "Reason", &[]),
        ]);
        s.library.rules.insert(
            (("north-demo".into(), "orchard".into()), "Task".into()),
            info,
        );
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
    ("inbox", |s| s.go(Screen::Inbox)),
    ("inbox-mine", |s| {
        s.go(Screen::Inbox);
        s.set_tab(Tab::Mine);
    }),
    ("inbox-active", |s| {
        s.go(Screen::Inbox);
        s.set_tab(Tab::Active);
    }),
    ("inbox-completed", |s| {
        s.go(Screen::Inbox);
        s.set_tab(Tab::Completed);
    }),
    ("inbox-repo", |s| {
        s.go(Screen::Inbox);
        s.set_tab(Tab::Active);
        if let Some(repo) = s.pr_repo_choices().first().cloned() {
            s.set_pr_repo(Some(repo));
        }
    }),
    ("inbox-creator", |s| {
        s.go(Screen::Inbox);
        s.set_tab(Tab::Active);
        if let Some(creator) = s.pr_creator_choices().first().cloned() {
            s.set_pr_creator(Some(creator));
        }
    }),
    ("inbox-contributor", |s| {
        s.go(Screen::Inbox);
        s.set_tab(Tab::Active);
        s.set_pr_contributor(Some("Kim Example".into()));
    }),
    ("inbox-status-menu", |s| {
        s.go(Screen::Inbox);
        s.set_tab(Tab::Active);
        s.open_menu = Some("pr-status");
    }),
    ("inbox-status", |s| {
        s.go(Screen::Inbox);
        s.set_tab(Tab::Active);
        s.set_pr_status(Some("Merge conflicts".into()));
    }),
    ("inbox-filtered", |s| {
        s.go(Screen::Inbox);
        s.set_tab(Tab::Active);
        if let Some(repo) = s.pr_repo_choices().first().cloned() {
            let creator = s
                .prs
                .iter()
                .find(|pr| pr.repo == repo && s.in_tab(pr, Tab::Active))
                .map(|pr| pr.author.clone());
            s.set_pr_repo(Some(repo));
            if let Some(creator) = creator {
                s.set_pr_creator(Some(creator));
            }
        }
    }),
    ("inbox-follow-up", |s| {
        s.go(Screen::Inbox);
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
        s.compose = Some(Compose {
            target: line(0, 20),
            body: TextEdit::new("DEMO: is this limit right?"),
            editing: None,
        });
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
        s.keyring
            .book
            .places
            .iter_mut()
            .for_each(|p| p.confirmed = false);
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
                verdict.listing = Finding {
                    reach: Reach::NoAccess,
                    note: note.into(),
                };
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
];

fn live(s: &mut App) {
    s.mode = Mode::Live;
    s.out.writer = Some(std::sync::Arc::new(|_, _, _| {}));
}

fn marked(s: &mut App) {
    s.choose_project("north-demo/Orchard");
    let keys: Vec<String> = s
        .visible
        .iter()
        .copied()
        .filter(|&i| s.items[i].kind == "Task" && s.items[i].state == "Active")
        .take(3)
        .map(|i| s.item_key(i))
        .collect();
    for key in keys {
        s.flip_mark(&key);
    }
}

fn breakdown(s: &mut App) {
    if let Some(index) = s
        .visible
        .iter()
        .copied()
        .find(|&i| s.items[i].kind == "User Story" && s.items[i].state == "Active")
    {
        s.select_item(index);
        s.open_split(&mut rune::Tx::default());
    }
    if let Some(split) = &mut s.split {
        for (row, (title, hours, done)) in split.rows.iter_mut().zip([
            (
                "FE: export button in the week view",
                "6",
                "The file has the visible week",
            ),
            ("BE: endpoint for the week export", "4.5", "Tests pass"),
        ]) {
            row.title = TextEdit::new(title);
            row.hours = TextEdit::new(hours);
            row.done = TextEdit::new(done);
        }
    }
}

fn commented(s: &mut App) {
    item(s, Fidelity::Editable);
    if let Some(talk) = s.talk_mut() {
        talk.text = TextEdit::new("DEMO: the export is ready to test on the staging site.").rich();
    }
}

fn overview(s: &mut App) {
    open(s);
    s.show_page(PrPage::Overview);
}

fn draft_overview(s: &mut App) {
    open_matching_pr(s, |pr| {
        pr.status == PrStatus::Active && pr.draft && !pr.conflicts
    });
}

fn auto_complete_overview(s: &mut App) {
    open_matching_pr(s, |pr| {
        pr.status == PrStatus::Active && pr.auto_complete && !pr.draft && !pr.conflicts
    });
}

fn completed_overview(s: &mut App) {
    s.go(Screen::Inbox);
    s.set_tab(Tab::Completed);
    if let Some(index) = s.pr_visible.first().copied() {
        let key = s.pr_key(index);
        s.open_pr_key(&key);
        s.show_page(PrPage::Overview);
    }
}

fn abandoned_overview(s: &mut App) {
    overview(s);
    if let Some(o) = s.pulls.overview.as_mut() {
        o.status = PrStatus::Abandoned;
        o.auto_complete = None;
        o.pr.status = PrStatus::Abandoned;
    }
    if let Some(pr) = s.open_pr.as_mut() {
        pr.status = PrStatus::Abandoned;
        pr.auto_complete = false;
    }
}

fn open_matching_pr(s: &mut App, fit: impl Fn(&xtstack_core::model::PullRequest) -> bool) {
    s.go(Screen::Inbox);
    s.set_tab(Tab::Active);
    if let Some(index) = s.pr_visible.iter().copied().find(|&i| fit(&s.prs[i])) {
        let key = s.pr_key(index);
        s.open_pr_key(&key);
        s.show_page(PrPage::Overview);
    }
}

fn conflict_overview(s: &mut App) {
    open_matching_pr(s, |pr| pr.conflicts);
}

fn draft_conflict_overview(s: &mut App) {
    open_matching_pr(s, |pr| pr.conflicts && pr.draft);
}

fn pull(s: &mut App) {
    s.choose_project("north-demo/Orchard");
    s.go(Screen::Inbox);
    s.start_pull(&mut rune::Tx::default());
    if let Some(name) = s.pull_repos().first().map(|r| r.name.clone()) {
        s.set_pull_repo(&name);
    }
    if let Some(new) = &mut s.pulls.new {
        new.source = "feature/demo-export".into();
        new.target = "main".into();
        new.title = TextEdit::new("DEMO: export the week view");
        new.description = TextEdit::new("DEMO text. The export has the visible week.");
    }
}

fn sprint(s: &mut App) {
    s.choose_project("north-demo/Orchard");
    s.go(Screen::Sprint);
}

fn add_task(s: &mut App) {
    sprint(s);
    s.set_everyone(true);
    pick(s, 0);
    s.open_add_task();
}

fn fill(form: &mut NewItem) {
    form.title = TextEdit::new("DEMO [FE] Show the export button in the week view");
    form.estimate = TextEdit::new("6");
    form.description = TextEdit::new(
        "Goal: staff can export the week view.\n\nSteps:\n1. Add the button.\n2. Connect the export.\n\nDone when: the file has the visible week.\n\nOpen: none.",
    );
}

fn taskboard(s: &mut App) {
    sprint(s);
    s.set_everyone(true);
    s.board.taskboard = true;
}

fn query(s: &mut App) {
    s.choose_project("north-demo/Orchard");
    s.go(Screen::Query);
}

fn pick(s: &mut App, at: usize) {
    if at < s.listed_len() {
        s.select_item(s.row_in(s.home, at));
    }
}

fn accounts(s: &mut App) {
    s.go(Screen::Accounts);
}

fn flow(s: &mut App, step: Step) {
    accounts(s);
    s.keyring.flow = Some(Flow {
        org: "north-demo".into(),
        ..Flow::new(Goal::New, step)
    });
}

fn typed_address(s: &mut App, text: &str) {
    if let Some(flow) = &mut s.keyring.flow {
        flow.address = TextEdit::new(text);
    }
}

fn tested(s: &mut App) {
    let picked = vec!["Harbour".to_owned(), "Meadow".to_owned()];
    let mut verdict = crate::demo::verdict("north-demo", &picked, crate::demo::NEW_ACCOUNT);
    let note = "HTTP 401. The PAT signs in, so it probably has no scope Code (read). Edit the PAT on the token page, add the scope, then check again.";
    for access in &mut verdict.access {
        access.code = Finding {
            reach: Reach::NoAccess,
            note: note.into(),
        };
    }
    if let Some(flow) = &mut s.keyring.flow {
        flow.verdict = Some(verdict);
        flow.picked = picked;
        flow.expires = TextEdit::new("31/3");
    }
}

fn refused() -> Trouble {
    Trouble::new(
        "HTTP 401. Azure DevOps refused the PAT for north-demo. It is wrong, expired, revoked, or made for another organization.",
        "Copy the PAT again, or create a new one for north-demo on the token page.",
    )
}

fn failed(s: &mut App) {
    trouble(
        s,
        &[
            ("north-demo", Area::Code),
            ("river-demo", Area::Code),
            ("summit-demo", Area::Code),
            ("summit-demo", Area::Code),
        ],
    );
}

fn trouble(s: &mut App, places: &[(&str, Area)]) {
    let mut shot = demo::snapshot();
    shot.work_items
        .retain(|i| !places.contains(&(i.org.as_str(), Area::Items)));
    shot.pull_requests
        .retain(|p| !places.contains(&(p.org.as_str(), Area::Code)));
    for (org, area) in places {
        let (what, scope) = if *area == Area::Items {
            ("work items", "Work Items")
        } else {
            ("pull requests", "Code")
        };
        let text = format!(
            "DEMO: {org} {what} as alex.demo@example.com: 401. The token is wrong or expired, or it has no {scope} scope."
        );
        shot.errors.push(text.clone());
        shot.faults.push(Fault {
            org: (*org).into(),
            account: "alex.demo@example.com".into(),
            area: *area,
            refused: true,
            text,
        });
    }
    s.receive(shot);
}

fn select(s: &mut App, kind: Fidelity) {
    if let Some(index) =
        s.visible.iter().copied().find(|&i| {
            fidelity(&s.items[i].description_html) == kind && s.items[i].state == "Active"
        })
    {
        s.select_item(index);
    }
}

fn item(s: &mut App, kind: Fidelity) {
    select(s, kind);
    reopen(s);
}

fn reopen(s: &mut App) {
    if let Some(index) = s.selected_index() {
        s.open_item(index);
    }
}

fn long(s: &mut App) {
    select(s, Fidelity::Editable);
    let Some(index) = s.selected_index() else {
        return;
    };
    let line = |n: usize| {
        format!(
            "DEMO line {n}. The list keeps its filter, its order and the selected row when a save fails."
        )
    };
    let old: Vec<String> = (1..=24).map(line).collect();
    let mut new = old.clone();
    new[3] = new[3].replace("a save fails", "the save or the network fails");
    new.remove(11);
    new.push("DEMO: tell the user what was kept.".into());
    s.items[index].description_html = crate::html::from_plain(&old.join("\n"));
    s.forms.clear();
    s.selected = None;
    s.select_item(index);
    if let Some(draft) = &mut s.draft {
        draft.state = "New".into();
        draft.remaining = TextEdit::new("6");
        draft
            .description
            .set(&crate::html::from_plain(&new.join("\n")));
        draft.title = TextEdit::new(format!(
            "{} and in the monthly report for every school admin",
            draft.title.text
        ));
        let criteria = draft.criteria.html().replace("an entry", "the first entry");
        draft.criteria.set(&criteria);
    }
}

fn search(s: &mut App, query: &str) {
    s.search = TextEdit::new(query);
    s.refilter();
}

fn edited(s: &mut App) {
    select(s, Fidelity::Editable);
    if let Some(draft) = &mut s.draft {
        draft.state = "New".into();
        draft.remaining = TextEdit::new("6");
        let description = format!(
            "{}<div>DEMO: keep the filter too.</div>",
            draft.description.html()
        );
        draft.description.set(&description);
    }
}

fn conflict(s: &mut App) {
    let Some(index) = s.selected_index() else {
        return;
    };
    let mut server = s.items[index].clone();
    server.rev += 1;
    server.title = format!("{} and tablets", server.title);
    server.remaining_work = Hours::new(9.0);
    s.server.insert(s.item_key(index), server);
}

fn open(s: &mut App) {
    s.go(Screen::Inbox);
    if let Some(&index) = s.pr_visible.first() {
        let key = s.pr_key(index);
        s.open_pr_key(&key);
        s.show_page(PrPage::Files);
    }
}

fn line(file: usize, line: u32) -> Target {
    Target::Lines(LineRange::line(file, LineRef::new(Side::New, line)))
}

fn drafted(s: &mut App) {
    open(s);
    let path = |s: &App, i: usize| {
        s.detail
            .as_ref()
            .map(|d| d.files[i].path.clone())
            .unwrap_or_default()
    };
    s.drafts = vec![
        DraftComment {
            id: 1,
            target: line(0, 20),
            path: path(s, 0),
            line: Some(20),
            body: "DEMO: is this limit right?".into(),
            quote: String::new(),
            lost: false,
        },
        DraftComment {
            id: 2,
            target: Target::Reply(1),
            path: path(s, 1),
            line: Some(20),
            body: "DEMO: thanks, that works for me.".into(),
            quote: String::new(),
            lost: false,
        },
    ];
    s.vote = Vote::ApprovedWithSuggestions;
    s.annotate();
}
