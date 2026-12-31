use xtstack_core::connectors::dispatch;
use xtstack_core::connectors::provider::{Provider, item_name};
use xtstack_core::data::read_dispatch::{Data, Read, Reply, Request};
use xtstack_core::model::{ItemSet, KindInfo, Project, WorkItem};
use xtstack_core::work_items::read_item_lists::TaskFilter;

use crate::context::Context;
use crate::output::output_format::text_columns;

/// The names of closed states that the services use.
const CLOSED: [&str; 6] = ["closed", "removed", "done", "completed", "cancelled", "resolved"];

#[derive(Clone, Debug, Default)]
pub(crate) struct ItemListArgs {
    pub(crate) all: bool,
    pub(crate) open: bool,
    pub(crate) state: Vec<String>,
    pub(crate) kind: Vec<String>,
    pub(crate) assignee: Vec<String>,
    pub(crate) iteration: Vec<String>,
    pub(crate) tags: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ItemListFilters {
    pub(crate) all: bool,
    pub(crate) open: bool,
    pub(crate) state: Vec<String>,
    pub(crate) kind: Vec<String>,
    pub(crate) assignee: Vec<String>,
    pub(crate) iteration: Vec<String>,
    pub(crate) tags: Vec<String>,
}

/// Trim values, split comma-separated parts, drop empties and dedupe
/// case-insensitively, keeping the first spelling for ADO.
fn clean_filter_values(values: impl IntoIterator<Item = String>) -> Vec<String> {
    dedupe_filter_values(
        values
            .into_iter()
            .flat_map(|value| value.split(',').map(|part| part.trim().to_string()).filter(|part| !part.is_empty()).collect::<Vec<_>>()),
    )
}

fn dedupe_filter_values(values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for value in values {
        if !out.iter().any(|seen| seen.eq_ignore_ascii_case(&value)) {
            out.push(value);
        }
    }
    out
}

fn iteration_path(project: &str, value: &str) -> String {
    if value.contains('\\') { value.to_string() } else { format!("{project}\\{value}") }
}

impl ItemListFilters {
    pub(crate) fn new(args: ItemListArgs, project: &str) -> Self {
        let iteration = dedupe_filter_values(clean_filter_values(args.iteration).into_iter().map(|value| iteration_path(project, &value)));
        Self {
            all: args.all,
            open: args.open,
            state: clean_filter_values(args.state),
            kind: clean_filter_values(args.kind),
            assignee: clean_filter_values(args.assignee),
            iteration,
            tags: clean_filter_values(args.tags),
        }
    }
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// Join one filter kind's clauses with OR, parenthesising multi-value groups so
/// AND across different filter kinds keeps its meaning.
fn or_group(clauses: Vec<String>) -> Option<String> {
    match clauses.len() {
        0 => None,
        1 => clauses.into_iter().next(),
        _ => Some(format!("({})", clauses.join(" OR "))),
    }
}

/// Single value stays `FIELD = 'value'`; several values become `FIELD IN (...)`.
fn equals_clause(field: &str, values: &[String]) -> Option<String> {
    match values {
        [] => None,
        [one] => Some(format!("{field} = {}", quote(one))),
        many => Some(format!("{field} IN ({})", many.iter().map(|value| quote(value)).collect::<Vec<_>>().join(", "))),
    }
}

/// The WHERE clauses shared by every `item list` query, in filter order.
fn filter_clauses(filters: &ItemListFilters) -> Vec<String> {
    let mut clauses = vec!["[System.TeamProject] = @project".to_string()];
    let assignee: Vec<String> = filters
        .assignee
        .iter()
        .map(|name| {
            if name.eq_ignore_ascii_case("@me") {
                "[System.AssignedTo] = @Me".to_string()
            } else {
                format!("[System.AssignedTo] = {}", quote(name))
            }
        })
        .collect();
    if let Some(clause) = or_group(assignee) {
        clauses.push(clause);
    } else if !filters.all {
        clauses.push("[System.AssignedTo] = @Me".into());
    }
    if let Some(clause) = equals_clause("[System.State]", &filters.state) {
        clauses.push(clause);
    } else if filters.open || !filters.all {
        clauses.push("[System.State] NOT IN ('Closed', 'Removed', 'Done', 'Completed', 'Cancelled')".into());
    }
    if let Some(clause) = equals_clause("[System.WorkItemType]", &filters.kind) {
        clauses.push(clause);
    }
    let iteration: Vec<String> = filters.iteration.iter().map(|path| format!("[System.IterationPath] = {}", quote(path))).collect();
    if let Some(clause) = or_group(iteration) {
        clauses.push(clause);
    }
    let tags: Vec<String> = filters.tags.iter().map(|tag| format!("[System.Tags] CONTAINS {}", quote(tag))).collect();
    if let Some(clause) = or_group(tags) {
        clauses.push(clause);
    }
    clauses
}

fn query_for(filters: &ItemListFilters) -> String {
    format!("SELECT [System.Id] FROM WorkItems WHERE {} ORDER BY [System.ChangedDate] DESC", filter_clauses(filters).join(" AND "))
}

/// Other services have no WIQL. Without a filter the list is your open issues, as in the app.
fn list_elsewhere(ctx: &Context, place: &Project, args: ItemListArgs) -> Result<ItemSet, String> {
    let filters = ItemListFilters::new(args, &place.project);
    let me = filters.assignee.iter().any(|name| name.eq_ignore_ascii_case("@me")) || filters.assignee.is_empty() && !filters.all;
    let wanted = TaskFilter {
        assignees: if me { Vec::new() } else { filters.assignee.clone() },
        tags: filters.tags.clone(),
        states: filters.state.clone(),
        kinds: filters.kind.clone(),
        text: String::new(),
    };
    let mut set = if me {
        let found = ctx.found()?;
        let items = dispatch::items(ctx.transport(), &found, &[]).items;
        let here = |i: &WorkItem| i.org.eq_ignore_ascii_case(&place.org) && wanted.matches(i);
        ItemSet { items: items.into_iter().filter(here).collect(), ..ItemSet::default() }
    } else if wanted.is_empty() {
        return Err(format!(
            "on {} --all needs a filter: pass --state, --type, --assignee, --tags or --search",
            Provider::of(&place.org).name()
        ));
    } else {
        match ctx.answer(&Request::FilterTasks { places: vec![place.clone()], filter: wanted })? {
            Reply::Items(set) => set,
            _ => return Err("unexpected list reply".into()),
        }
    };
    let short = |path: &str| path.rsplit('\\').next().unwrap_or(path).to_lowercase();
    set.items.retain(|i| {
        let sprint = filters.iteration.is_empty() || filters.iteration.iter().any(|path| short(path) == short(&i.iteration));
        let open = !filters.state.is_empty() || filters.all && !filters.open || !CLOSED.contains(&i.state.to_lowercase().as_str());
        sprint && open
    });
    Ok(set)
}

fn search_for(ctx: &Context, place: Project, words: String) -> Result<ItemSet, String> {
    match ctx.read(&Read::Search { place, words })? {
        Data::Items(set) => Ok(set),
        _ => Err("unexpected search reply".into()),
    }
}

fn print_items(set: &ItemSet, ctx: &Context) {
    if ctx.format.json {
        let _ = ctx.format.data(set);
        return;
    }
    let rows: Vec<Vec<String>> = set
        .items
        .iter()
        .map(|i| {
            vec![
                i.org.clone(),
                i.project.clone(),
                item_name(&i.org, i.id),
                i.kind.clone(),
                i.state.clone(),
                i.assigned_to.clone(),
                i.title.clone(),
            ]
        })
        .collect();
    if rows.is_empty() {
        ctx.format.line("No work items found.");
    } else {
        ctx.format.line_always(&text_columns(&rows, &["ORG", "PROJECT", "ID", "TYPE", "STATE", "ASSIGNEE", "TITLE"]));
    }
    for note in &set.notes {
        ctx.format.line(note);
    }
}

fn validate_filters(ctx: &Context, place: &Project, filters: &ItemListFilters) -> Result<(), String> {
    if filters.state.is_empty() && filters.kind.is_empty() {
        return Ok(());
    }
    let kinds = match ctx.read(&Read::Kinds(place.clone())) {
        Ok(Data::Kinds(kinds)) => kinds,
        _ => return Ok(()),
    };
    validate_known_values(filters, &kinds, place)
}

fn validate_known_values(filters: &ItemListFilters, kinds: &[KindInfo], place: &Project) -> Result<(), String> {
    if kinds.is_empty() {
        return Ok(());
    }
    let mut names: Vec<String> = kinds.iter().map(|k| k.name.clone()).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    if let Some(kind) = filters.kind.iter().find(|kind| !kinds.iter().any(|k| k.name.eq_ignore_ascii_case(kind))) {
        return Err(format!("work item type {kind:?} is not valid for {}/{}; valid types: {}", place.org, place.project, names.join(", ")));
    }
    if !filters.state.is_empty() {
        let mut valid: Vec<String> = Vec::new();
        for name in kinds.iter().flat_map(|k| k.states.iter().map(|(s, _)| s.clone())) {
            if !valid.iter().any(|v| v.eq_ignore_ascii_case(&name)) {
                valid.push(name);
            }
        }
        if let Some(state) = filters.state.iter().find(|state| !valid.iter().any(|v| v.eq_ignore_ascii_case(state))) {
            valid.sort_by_key(|n| n.to_lowercase());
            return Err(format!("state {state:?} is not valid for {}/{}; valid states: {}", place.org, place.project, valid.join(", ")));
        }
    }
    Ok(())
}

pub(crate) fn list(
    args: ItemListArgs,
    query: Option<String>,
    search_words: Option<String>,
    top: Option<usize>,
    ctx: &Context,
) -> Result<(), String> {
    let place = if query.is_some() { ctx.azure_place()? } else { ctx.place(false)? };
    let mut set = if let Some(words) = search_words {
        search_for(ctx, place, words)?
    } else if Provider::of(&place.org) != Provider::AzureDevOps {
        list_elsewhere(ctx, &place, args)?
    } else {
        let filters = ItemListFilters::new(args, &place.project);
        if query.is_none() {
            validate_filters(ctx, &place, &filters)?;
        }
        let wiql = query.unwrap_or_else(|| query_for(&filters));
        match ctx.answer(&Request::Run { place, team: ctx.options.team.clone(), text: wiql })? {
            Reply::Items(set) => set,
            _ => return Err("unexpected list reply".into()),
        }
    };
    if let Some(top) = top {
        set.items.truncate(top);
        let ids: Vec<u32> = set.items.iter().map(|i| i.id).collect();
        set.rows.retain(|(id, _)| ids.contains(id));
    }
    print_items(&set, ctx);
    Ok(())
}

pub(crate) fn search(words: String, top: Option<usize>, ctx: &Context) -> Result<(), String> {
    let place = ctx.place(false)?;
    let mut set = search_for(ctx, place, words)?;
    if let Some(top) = top {
        set.items.truncate(top);
        let ids: Vec<u32> = set.items.iter().map(|i| i.id).collect();
        set.rows.retain(|(id, _)| ids.contains(id));
    }
    print_items(&set, ctx);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLOSED: &str = "[System.State] NOT IN ('Closed', 'Removed', 'Done', 'Completed', 'Cancelled')";

    fn filters(args: ItemListArgs) -> ItemListFilters {
        ItemListFilters::new(args, "Alpha")
    }

    fn kinds() -> Vec<KindInfo> {
        let states = |names: &[&str]| names.iter().map(|name| ((*name).to_string(), "InProgress".to_string())).collect::<Vec<_>>();
        vec![
            KindInfo {
                name: "Task".into(),
                states: states(&["Active", "Resolved", "Closed"]),
                moves: Default::default(),
                fields: Vec::new(),
            },
            KindInfo {
                name: "Bug".into(),
                states: states(&["Active", "Resolved", "Closed"]),
                moves: Default::default(),
                fields: Vec::new(),
            },
            KindInfo {
                name: "User Story".into(),
                states: states(&["New", "Active", "Closed"]),
                moves: Default::default(),
                fields: Vec::new(),
            },
        ]
    }

    fn place() -> Project {
        Project { org: "contoso".into(), project: "Alpha".into(), account: "me@example.com".into() }
    }

    #[test]
    fn repeated_and_comma_values_are_cleaned() {
        let parsed = filters(ItemListArgs {
            state: vec![" Active ".into(), "Resolved,Active".into(), " , ".into()],
            kind: vec!["Bug, task".into(), "BUG".into()],
            assignee: vec![" Alice ".into(), "alice, Bob".into()],
            iteration: vec!["Sprint 1".into(), "Alpha\\Sprint 2, Sprint 1".into()],
            tags: vec![" backend ".into(), "api,backend".into()],
            ..ItemListArgs::default()
        });
        assert_eq!(parsed.state, ["Active", "Resolved"], "trim, split, drop empties, dedupe case-insensitively keeping first casing");
        assert_eq!(parsed.kind, ["Bug", "task"]);
        assert_eq!(parsed.assignee, ["Alice", "Bob"]);
        assert_eq!(parsed.iteration, ["Alpha\\Sprint 1", "Alpha\\Sprint 2"], "each short iteration name gets the project prefix");
        assert_eq!(parsed.tags, ["backend", "api"]);
    }

    #[test]
    fn default_filters_keep_my_open_items() {
        let default = filters(ItemListArgs::default());
        assert_eq!(filter_clauses(&default), ["[System.TeamProject] = @project", "[System.AssignedTo] = @Me", CLOSED]);
        assert_eq!(
            query_for(&default),
            format!(
                "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project AND [System.AssignedTo] = @Me AND {CLOSED} ORDER BY [System.ChangedDate] DESC"
            )
        );
    }

    #[test]
    fn all_and_open_keep_their_existing_defaults() {
        let all = filters(ItemListArgs { all: true, ..ItemListArgs::default() });
        assert_eq!(filter_clauses(&all), ["[System.TeamProject] = @project"], "--all drops both the @Me and closed-state defaults");

        let all_open = filters(ItemListArgs { all: true, open: true, ..ItemListArgs::default() });
        assert_eq!(filter_clauses(&all_open), ["[System.TeamProject] = @project", CLOSED], "--open still excludes closed items with --all");

        let open = filters(ItemListArgs { open: true, ..ItemListArgs::default() });
        assert_eq!(filter_clauses(&open), ["[System.TeamProject] = @project", "[System.AssignedTo] = @Me", CLOSED]);

        let explicit = filters(ItemListArgs { open: true, all: true, state: vec!["Closed".into()], ..ItemListArgs::default() });
        assert_eq!(
            filter_clauses(&explicit),
            ["[System.TeamProject] = @project", "[System.State] = 'Closed'"],
            "explicit --state overrides the open/closed default"
        );
    }

    #[test]
    fn explicit_assignees_replace_the_me_default() {
        let one = filters(ItemListArgs { assignee: vec!["Alice".into()], ..ItemListArgs::default() });
        assert_eq!(filter_clauses(&one), ["[System.TeamProject] = @project", "[System.AssignedTo] = 'Alice'", CLOSED]);
        assert!(!query_for(&one).contains("@Me"), "an explicit assignee must not also require @Me");

        let two = filters(ItemListArgs { assignee: vec!["Alice".into(), "Bob".into()], ..ItemListArgs::default() });
        assert_eq!(filter_clauses(&two)[1], "([System.AssignedTo] = 'Alice' OR [System.AssignedTo] = 'Bob')");
        assert!(!query_for(&two).contains("@Me"));

        let with_me = filters(ItemListArgs { assignee: vec!["@me".into(), "Alice".into()], ..ItemListArgs::default() });
        assert_eq!(filter_clauses(&with_me)[1], "([System.AssignedTo] = @Me OR [System.AssignedTo] = 'Alice')");

        let all_only = filters(ItemListArgs { all: true, ..ItemListArgs::default() });
        assert_eq!(filter_clauses(&all_only), ["[System.TeamProject] = @project"]);

        let all_person = filters(ItemListArgs { all: true, assignee: vec!["Alice".into()], ..ItemListArgs::default() });
        assert_eq!(filter_clauses(&all_person), ["[System.TeamProject] = @project", "[System.AssignedTo] = 'Alice'"]);

        let all_me = filters(ItemListArgs { all: true, assignee: vec!["@ME".into()], ..ItemListArgs::default() });
        assert_eq!(filter_clauses(&all_me), ["[System.TeamProject] = @project", "[System.AssignedTo] = @Me"]);
    }

    #[test]
    fn multiple_states_and_types_use_in_groups() {
        let single = filters(ItemListArgs { state: vec!["Active".into()], kind: vec!["Task".into()], ..ItemListArgs::default() });
        assert_eq!(
            filter_clauses(&single),
            ["[System.TeamProject] = @project", "[System.AssignedTo] = @Me", "[System.State] = 'Active'", "[System.WorkItemType] = 'Task'"],
            "single values stay SQL-equivalent to before"
        );

        let many = filters(ItemListArgs {
            state: vec!["Active".into(), "Resolved".into()],
            kind: vec!["Task".into(), "Bug".into()],
            ..ItemListArgs::default()
        });
        assert_eq!(
            filter_clauses(&many),
            [
                "[System.TeamProject] = @project",
                "[System.AssignedTo] = @Me",
                "[System.State] IN ('Active', 'Resolved')",
                "[System.WorkItemType] IN ('Task', 'Bug')",
            ]
        );
    }

    #[test]
    fn multiple_iterations_and_tags_combine_with_or_inside_and() {
        let single = filters(ItemListArgs { iteration: vec!["Sprint 1".into()], tags: vec!["backend".into()], ..ItemListArgs::default() });
        assert_eq!(
            filter_clauses(&single),
            [
                "[System.TeamProject] = @project",
                "[System.AssignedTo] = @Me",
                CLOSED,
                "[System.IterationPath] = 'Alpha\\Sprint 1'",
                "[System.Tags] CONTAINS 'backend'",
            ],
            "single iteration short name gets the project prefix and single tags keep CONTAINS"
        );

        let many = filters(ItemListArgs {
            state: vec!["Active".into(), "Resolved".into()],
            kind: vec!["Task".into()],
            iteration: vec!["Sprint 1".into(), "Alpha\\Sprint 2".into()],
            tags: vec!["backend".into(), "api".into()],
            ..ItemListArgs::default()
        });
        assert_eq!(
            filter_clauses(&many),
            [
                "[System.TeamProject] = @project",
                "[System.AssignedTo] = @Me",
                "[System.State] IN ('Active', 'Resolved')",
                "[System.WorkItemType] = 'Task'",
                "([System.IterationPath] = 'Alpha\\Sprint 1' OR [System.IterationPath] = 'Alpha\\Sprint 2')",
                "([System.Tags] CONTAINS 'backend' OR [System.Tags] CONTAINS 'api')",
            ],
            "OR within a filter kind, AND across filter kinds"
        );
    }

    #[test]
    fn apostrophes_are_quoted_in_every_filter() {
        let quoted = filters(ItemListArgs {
            assignee: vec!["O'Brien".into(), "D'Angelo".into()],
            state: vec!["O'Brien's".into()],
            kind: vec!["D'Task".into()],
            iteration: vec!["Sprint '1'".into()],
            tags: vec!["team's".into()],
            ..ItemListArgs::default()
        });
        let clauses = filter_clauses(&quoted);
        assert_eq!(clauses[1], "([System.AssignedTo] = 'O''Brien' OR [System.AssignedTo] = 'D''Angelo')");
        assert_eq!(clauses[2], "[System.State] = 'O''Brien''s'");
        assert_eq!(clauses[3], "[System.WorkItemType] = 'D''Task'");
        assert_eq!(clauses[4], "[System.IterationPath] = 'Alpha\\Sprint ''1'''");
        assert_eq!(clauses[5], "[System.Tags] CONTAINS 'team''s'");
    }

    #[test]
    fn every_invalid_state_and_type_value_is_reported_with_valid_options() {
        let kinds = kinds();
        let place = place();

        let bad_state = filters(ItemListArgs { state: vec!["Active".into(), "Bogus".into()], ..ItemListArgs::default() });
        let error = validate_known_values(&bad_state, &kinds, &place).unwrap_err();
        assert_eq!(error, "state \"Bogus\" is not valid for contoso/Alpha; valid states: Active, Closed, New, Resolved");

        let bad_kind = filters(ItemListArgs { kind: vec!["Task".into(), "Bogus".into()], ..ItemListArgs::default() });
        let error = validate_known_values(&bad_kind, &kinds, &place).unwrap_err();
        assert_eq!(error, "work item type \"Bogus\" is not valid for contoso/Alpha; valid types: Bug, Task, User Story");

        let good = filters(ItemListArgs {
            state: vec!["active".into(), "RESOLVED".into()],
            kind: vec!["task".into(), "BUG".into()],
            ..ItemListArgs::default()
        });
        assert!(validate_known_values(&good, &kinds, &place).is_ok(), "validation is case-insensitive for every value");

        let values_only = filters(ItemListArgs { assignee: vec!["Alice".into()], tags: vec!["x".into()], ..ItemListArgs::default() });
        assert!(validate_known_values(&values_only, &kinds, &place).is_ok());
        assert!(validate_known_values(&values_only, &[], &place).is_ok());
        assert!(
            validate_known_values(&bad_state, &[], &place).is_ok(),
            "an unreadable or empty kinds reply leaves filter validation off, as before"
        );
    }
}
