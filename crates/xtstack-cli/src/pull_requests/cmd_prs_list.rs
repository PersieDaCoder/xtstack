use xtstack_core::connectors::dispatch;
use xtstack_core::home::home_data::PrWatch;
use xtstack_core::home::read_home::HomeAsk;
use xtstack_core::model::PrStatus;
use xtstack_core::storage::store::Shelf;

use crate::context::Context;
use crate::output::output_format::text_columns;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PrStatusFilter {
    Active,
    Draft,
    AutoComplete,
    Conflicts,
    Completed,
    Abandoned,
    Any,
}

fn parse_pr_status(raw: &str) -> Result<PrStatusFilter, String> {
    let key = raw.trim().to_lowercase().replace(['_', ' '], "-");
    match key.as_str() {
        "active" | "open" => Ok(PrStatusFilter::Active),
        "draft" | "drafts" | "wip" => Ok(PrStatusFilter::Draft),
        "auto-complete" | "autocomplete" | "auto" => Ok(PrStatusFilter::AutoComplete),
        "merge-conflicts" | "merge-conflict" | "conflicts" | "conflict" => Ok(PrStatusFilter::Conflicts),
        "completed" | "complete" | "merged" => Ok(PrStatusFilter::Completed),
        "abandoned" | "abandon" => Ok(PrStatusFilter::Abandoned),
        "all" | "any" => Ok(PrStatusFilter::Any),
        "" => Err("empty pull request status; use active, draft, auto-complete, merge-conflicts, completed, abandoned or all".into()),
        // An empty status list would silently mean "active only", so reject unknown names.
        other => Err(format!(
            "unknown pull request status {other:?}; use active, draft, auto-complete, merge-conflicts, completed, abandoned or all"
        )),
    }
}

pub(crate) struct PrListArgs {
    pub(crate) mine: bool,
    pub(crate) to_review: bool,
    pub(crate) repo: Vec<String>,
    pub(crate) creator: Vec<String>,
    pub(crate) contributor: Vec<String>,
    pub(crate) reviewer: Vec<String>,
    pub(crate) status: Vec<String>,
    pub(crate) all: bool,
    pub(crate) search: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct PrListFilters {
    pub(crate) mine: bool,
    pub(crate) to_review: bool,
    pub(crate) repo: Vec<String>,
    pub(crate) creator: Vec<String>,
    pub(crate) contributor: Vec<String>,
    pub(crate) reviewer: Vec<String>,
    statuses: Vec<PrStatusFilter>,
    pub(crate) search: Option<String>,
}

fn clean_terms(values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out = Vec::new();
    for value in values {
        for part in value.split(',') {
            let part = part.trim().to_lowercase();
            if !part.is_empty() && !out.contains(&part) {
                out.push(part);
            }
        }
    }
    out
}

impl PrListFilters {
    pub(crate) fn new(args: PrListArgs) -> Result<Self, String> {
        let mut statuses = Vec::new();
        for raw in &args.status {
            for part in raw.split(',') {
                let parsed = parse_pr_status(part)?;
                if !statuses.contains(&parsed) {
                    statuses.push(parsed);
                }
            }
        }
        if args.all && !statuses.contains(&PrStatusFilter::Any) {
            statuses.push(PrStatusFilter::Any);
        }
        let search = args.search.map(|text| text.trim().to_lowercase()).filter(|text| !text.is_empty());
        Ok(Self {
            mine: args.mine,
            to_review: args.to_review,
            repo: clean_terms(args.repo),
            creator: clean_terms(args.creator),
            contributor: clean_terms(args.contributor),
            reviewer: clean_terms(args.reviewer),
            statuses,
            search,
        })
    }

    fn needs_closed(&self) -> bool {
        self.statuses.iter().any(|status| matches!(status, PrStatusFilter::Completed | PrStatusFilter::Abandoned | PrStatusFilter::Any))
    }

    fn matches_status(&self, w: &PrWatch) -> bool {
        let one = |status: PrStatusFilter| match status {
            PrStatusFilter::Any => true,
            PrStatusFilter::Active => w.pr.status == PrStatus::Active,
            PrStatusFilter::Draft => w.pr.status == PrStatus::Active && w.pr.draft,
            PrStatusFilter::AutoComplete => w.pr.status == PrStatus::Active && (w.pr.auto_complete || w.auto_complete),
            PrStatusFilter::Conflicts => w.pr.status == PrStatus::Active && w.pr.conflicts,
            PrStatusFilter::Completed => w.pr.status == PrStatus::Completed,
            PrStatusFilter::Abandoned => w.pr.status == PrStatus::Abandoned,
        };
        if self.statuses.is_empty() {
            // No status filter: keep the historical list of active pull requests.
            return one(PrStatusFilter::Active);
        }
        self.statuses.iter().any(|status| one(*status))
    }

    pub(crate) fn matches(&self, w: &PrWatch) -> bool {
        if self.mine && !w.mine {
            return false;
        }
        if self.to_review && !w.pr.required {
            return false;
        }
        if !any_contains(&self.repo, &[&w.pr.repo]) {
            return false;
        }
        if !any_contains(&self.creator, &[&w.pr.author]) {
            return false;
        }
        if !any_contains(&self.contributor, &[&w.pr.main_contributor]) {
            return false;
        }
        if !self.reviewer.is_empty() {
            let reviewer_match = w.reviewers.iter().any(|r| any_contains(&self.reviewer, &[&r.person.name, &r.person.unique]));
            if !reviewer_match {
                return false;
            }
        }
        if !self.matches_status(w) {
            return false;
        }
        if let Some(search) = &self.search {
            let id = w.pr.id.to_string();
            let status_words = pr_status_words(w);
            let haystack = [
                w.pr.org.as_str(),
                w.pr.project.as_str(),
                w.pr.repo.as_str(),
                id.as_str(),
                w.pr.title.as_str(),
                w.pr.author.as_str(),
                w.pr.account.as_str(),
                w.pr.main_contributor.as_str(),
                w.pr.source_branch.as_str(),
                w.pr.target_branch.as_str(),
                status_words.as_str(),
            ];
            if !haystack.iter().any(|value| value.to_lowercase().contains(search)) {
                return false;
            }
        }
        true
    }
}

fn any_contains(filters: &[String], values: &[&str]) -> bool {
    filters.is_empty()
        || filters.iter().any(|needle| {
            let needle = needle.to_lowercase();
            values.iter().any(|value| value.to_lowercase().contains(&needle))
        })
}

fn pr_status_words(w: &PrWatch) -> String {
    let mut words = Vec::new();
    match w.pr.status {
        PrStatus::Active => {
            words.push("active");
            if w.pr.draft {
                words.push("draft");
            }
            if w.pr.auto_complete || w.auto_complete {
                words.push("auto-complete");
            }
            if w.pr.conflicts {
                words.push("merge-conflicts");
            }
        }
        PrStatus::Completed => words.push("completed"),
        PrStatus::Abandoned => words.push("abandoned"),
    }
    words.join(" ")
}

pub(crate) fn list(filters: PrListFilters, top: Option<usize>, ctx: &Context) -> Result<(), String> {
    let found = ctx.found()?;
    let emails = Shelf::new(&ctx.folders.data).settings().map(|s| s.emails).unwrap_or_default();
    let ask = HomeAsk { emails, prs_only: true, include_closed: filters.needs_closed(), ..HomeAsk::default() };
    let data = dispatch::home(ctx.transport(), found, &ask).data;
    let mut prs: Vec<&PrWatch> = data
        .prs
        .iter()
        .filter(|w| {
            ctx.options.org.as_ref().is_none_or(|org| {
                w.pr.org.eq_ignore_ascii_case(org) || w.pr.org.eq_ignore_ascii_case(&crate::context::normalise_org(org).unwrap_or_default())
            })
        })
        .filter(|w| ctx.options.project.as_ref().is_none_or(|project| w.pr.project.eq_ignore_ascii_case(project)))
        .filter(|w| filters.matches(w))
        .collect();
    if let Some(top) = top {
        prs.truncate(top);
    }
    if ctx.format.json {
        ctx.format.data(&prs)?;
        return Ok(());
    }
    let rows: Vec<Vec<String>> = prs
        .iter()
        .map(|w| {
            let state = match w.pr.status {
                PrStatus::Completed => "completed",
                PrStatus::Abandoned => "abandoned",
                PrStatus::Active if w.pr.draft => "draft",
                PrStatus::Active => "active",
            };
            vec![
                w.pr.org.clone(),
                w.pr.project.clone(),
                w.pr.repo.clone(),
                w.pr.id.to_string(),
                w.pr.title.clone(),
                w.pr.author.clone(),
                w.pr.main_contributor.clone(),
                state.into(),
                if w.pr.auto_complete || w.auto_complete { "auto".into() } else { String::new() },
                if w.mine { "mine".into() } else { String::new() },
                if w.pr.required { "required".into() } else { String::new() },
                if w.pr.conflicts { "conflict".into() } else { String::new() },
            ]
        })
        .collect();
    if rows.is_empty() {
        ctx.format.line("No pull requests found.");
    } else {
        ctx.format.line_always(&text_columns(
            &rows,
            &["ORG", "PROJECT", "REPO", "ID", "TITLE", "AUTHOR", "CONTRIBUTOR", "STATE", "AUTO", "MINE", "REVIEW", "CONFLICT"],
        ));
    }
    for problem in &data.problems {
        ctx.format.line(problem);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use xtstack_core::model::{Person, PullRequest, Reviewer, Vote};

    use super::*;

    #[allow(clippy::too_many_arguments)]
    fn watch(id: u32, title: &str, author: &str, contributor: &str, status: PrStatus, draft: bool, conflicts: bool, auto: bool) -> PrWatch {
        PrWatch {
            pr: PullRequest {
                org: "contoso".into(),
                project: "Alpha".into(),
                repo: if id.is_multiple_of(2) { "web-demo".into() } else { "api-demo".into() },
                account: "me@example.com".into(),
                id,
                title: title.into(),
                author: author.into(),
                source_branch: format!("feature/{id}"),
                target_branch: "develop".into(),
                created: "2026-01-01T00:00:00Z".into(),
                updated: "2026-01-02T00:00:00Z".into(),
                status,
                draft,
                auto_complete: auto,
                my_vote: None,
                required: false,
                conflicts,
                open_threads: 0,
                threads_loaded: true,
                main_contributor: contributor.into(),
                main_contributor_commits: 3,
                contributors_loaded: true,
            },
            status,
            creator: format!("{author}-id"),
            repo_id: format!("repo-{id}"),
            project_id: "proj-id".into(),
            head: format!("head-{id}"),
            mine: author == "Me",
            auto_complete: auto,
            reviewers: Vec::new(),
            checks: None,
            threads: None,
            my_last: None,
            pushed: None,
            closed: None,
        }
    }

    fn args(status: &[&str]) -> PrListArgs {
        PrListArgs {
            mine: false,
            to_review: false,
            repo: Vec::new(),
            creator: Vec::new(),
            contributor: Vec::new(),
            reviewer: Vec::new(),
            status: status.iter().map(|s| (*s).to_owned()).collect(),
            all: false,
            search: None,
        }
    }

    fn filters(status: &[&str]) -> PrListFilters {
        PrListFilters::new(args(status)).unwrap()
    }

    fn sample() -> Vec<PrWatch> {
        let mut reviewer = watch(2, "Fix conflict in calendar", "Bob", "Bob", PrStatus::Active, false, true, true);
        reviewer.reviewers.push(Reviewer {
            person: Person { id: "dana-id".into(), name: "Dana Dev".into(), unique: "dana@example.com".into() },
            vote: Vote::NoVote,
            required: false,
            declined: false,
            me: false,
        });
        vec![
            watch(1, "Draft change", "Me", "Alice", PrStatus::Active, true, false, false),
            reviewer,
            watch(3, "Merged work", "Me", "Carol", PrStatus::Completed, false, false, false),
            watch(4, "Abandoned work", "Bob", "Alice", PrStatus::Abandoned, false, false, false),
        ]
    }

    fn kept(list: &[PrWatch], filters: &PrListFilters) -> Vec<u32> {
        list.iter().filter(|w| filters.matches(w)).map(|w| w.pr.id).collect()
    }

    #[test]
    fn status_names_and_aliases_parse_to_filters() {
        assert_eq!(parse_pr_status("active"), Ok(PrStatusFilter::Active));
        assert_eq!(parse_pr_status("OPEN"), Ok(PrStatusFilter::Active));
        assert_eq!(parse_pr_status("draft"), Ok(PrStatusFilter::Draft));
        assert_eq!(parse_pr_status("auto_complete"), Ok(PrStatusFilter::AutoComplete));
        assert_eq!(parse_pr_status("conflicts"), Ok(PrStatusFilter::Conflicts));
        assert_eq!(parse_pr_status("merge-conflicts"), Ok(PrStatusFilter::Conflicts));
        assert_eq!(parse_pr_status("completed"), Ok(PrStatusFilter::Completed));
        assert_eq!(parse_pr_status("merged"), Ok(PrStatusFilter::Completed));
        assert_eq!(parse_pr_status("abandoned"), Ok(PrStatusFilter::Abandoned));
        assert_eq!(parse_pr_status("all"), Ok(PrStatusFilter::Any));
        let error = parse_pr_status("bogus").unwrap_err();
        assert!(error.contains("unknown pull request status") && error.contains("merge-conflicts"), "{error}");
    }

    #[test]
    fn default_list_keeps_active_rows_and_status_filters_are_or_like() {
        let list = sample();
        assert_eq!(kept(&list, &filters(&[])), [1, 2]);
        assert_eq!(kept(&list, &filters(&["draft"])), [1]);
        assert_eq!(kept(&list, &filters(&["merge-conflicts"])), [2]);
        assert_eq!(kept(&list, &filters(&["auto-complete"])), [2]);
        assert_eq!(kept(&list, &filters(&["draft", "conflicts"])), [1, 2]);
        assert_eq!(kept(&list, &filters(&["completed"])), [3]);
        assert_eq!(kept(&list, &filters(&["abandoned"])), [4]);
        assert_eq!(kept(&list, &filters(&["draft,completed"])), [1, 3]);
        assert_eq!(kept(&list, &filters(&["all"])), [1, 2, 3, 4]);
        assert!(filters(&["completed"]).needs_closed());
        assert!(filters(&["abandoned"]).needs_closed());
        assert!(filters(&["all"]).needs_closed());
        assert!(!filters(&["draft"]).needs_closed());
        assert!(!filters(&[]).needs_closed());
        let all = PrListFilters::new(PrListArgs { all: true, ..args(&[]) }).unwrap();
        assert_eq!(kept(&list, &all), [1, 2, 3, 4]);
    }

    #[test]
    fn text_filters_combine_with_and_and_accept_repeats() {
        let list = sample();
        let mut query = filters(&["all"]);
        query.repo = vec!["web".into()];
        assert_eq!(kept(&list, &query), [2, 4]);
        query.repo = vec!["API".into()];
        assert_eq!(kept(&list, &query), [1, 3]);
        query.repo.clear();

        query.creator = vec!["me".into()];
        assert_eq!(kept(&list, &query), [1, 3]);
        query.contributor = vec!["alice".into()];
        assert_eq!(kept(&list, &query), [1], "AND across different filter kinds");
        query.contributor = vec!["alice".into(), "bob".into()];
        assert_eq!(kept(&list, &query), [1], "creator=me AND (alice OR bob)");
        query.creator.clear();
        assert_eq!(kept(&list, &query), [1, 2, 4], "repeat contributor combines with OR");
        query.contributor.clear();
        query.repo = vec!["web".into()];
        assert_eq!(kept(&list, &query), [2, 4]);

        let mut reviewer = filters(&[]);
        reviewer.reviewer = vec!["dana".into()];
        assert_eq!(kept(&list, &reviewer), [2]);
        reviewer.reviewer = vec!["dana@example.com".into()];
        assert_eq!(kept(&list, &reviewer), [2]);
        reviewer.reviewer = vec!["nobody".into()];
        assert!(kept(&list, &reviewer).is_empty());
    }

    #[test]
    fn mine_required_and_search_filters_work() {
        let mut list = sample();
        list[1].pr.required = true;
        let mut query = filters(&["all"]);
        query.mine = true;
        assert_eq!(kept(&list, &query), [1, 3]);
        let mut review = filters(&["all"]);
        review.to_review = true;
        assert_eq!(kept(&list, &review), [2]);

        let mut search = filters(&["all"]);
        search.search = Some("calendar".into());
        assert_eq!(kept(&list, &search), [2]);
        search.search = Some("feature/1".into());
        assert_eq!(kept(&list, &search), [1]);
        search.search = Some("alice".into());
        assert_eq!(kept(&list, &search), [1, 4]);
        search.search = Some("merged".into());
        assert_eq!(kept(&list, &search), [3]);
        search.search = Some("contoso".into());
        assert_eq!(kept(&list, &search), [1, 2, 3, 4]);
    }

    #[test]
    fn repeated_and_comma_values_are_cleaned() {
        let parsed = PrListFilters::new(PrListArgs {
            repo: vec![" Web ".into(), "api,web".into()],
            contributor: vec!["Alice, Bob".into()],
            status: vec!["draft,conflicts".into(), "completed".into()],
            ..args(&[])
        })
        .unwrap();
        assert_eq!(parsed.repo, ["web", "api"]);
        assert_eq!(parsed.contributor, ["alice", "bob"]);
        assert_eq!(parsed.statuses, [PrStatusFilter::Draft, PrStatusFilter::Conflicts, PrStatusFilter::Completed]);
    }
}
