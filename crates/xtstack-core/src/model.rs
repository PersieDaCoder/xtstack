use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::dates::millis;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub sign_in_name: String,
    pub display_name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hours(f64);

impl Eq for Hours {}

impl Hours {
    pub fn new(value: f64) -> Option<Hours> {
        (value.is_finite() && value >= 0.0).then_some(Hours(value))
    }

    pub fn parse(text: &str) -> Option<Hours> {
        let text = text.trim().replace(',', ".");
        if !text.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
            return None;
        }
        Hours::new(text.parse().ok()?)
    }

    pub fn get(self) -> f64 {
        self.0
    }
}

impl std::fmt::Display for Hours {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", (self.0 * 100.0).round() / 100.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkItem {
    pub org: String,
    pub project: String,
    pub account: String,
    pub id: u32,
    pub rev: u32,
    pub kind: String,
    pub title: String,
    pub state: String,
    pub assigned_to: String,
    pub iteration: String,
    pub area: String,
    pub tags: String,
    pub priority: Option<u32>,
    pub created: String,
    pub changed: String,
    pub description_html: String,
    pub acceptance_html: String,
    pub remaining_work: Option<Hours>,
    pub original_estimate: Option<Hours>,
    pub start_date: Option<String>,
    pub finish_date: Option<String>,
}

impl WorkItem {
    pub fn reference(&self) -> ItemRef {
        ItemRef {
            org: self.org.clone(),
            project: self.project.clone(),
            account: self.account.clone(),
            id: self.id,
            kind: self.kind.clone(),
            title: self.title.clone(),
            state: self.state.clone(),
            assigned_to: self.assigned_to.clone(),
            remaining: self.remaining_work,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Vote {
    Approved,
    ApprovedWithSuggestions,
    NoVote,
    Waiting,
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequest {
    pub org: String,
    pub project: String,
    pub repo: String,
    pub account: String,
    pub id: u32,
    pub title: String,
    pub author: String,
    pub source_branch: String,
    pub target_branch: String,
    pub created: String,
    #[serde(default)]
    pub updated: String,
    #[serde(default)]
    pub status: PrStatus,
    pub draft: bool,
    #[serde(default)]
    pub auto_complete: bool,
    pub my_vote: Option<Vote>,
    pub required: bool,
    pub conflicts: bool,
    pub open_threads: u32,
    #[serde(default)]
    pub threads_loaded: bool,
    #[serde(default)]
    pub main_contributor: String,
    #[serde(default)]
    pub main_contributor_commits: u32,
    #[serde(default)]
    pub contributors_loaded: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedFile {
    pub path: String,
    pub old_text: String,
    pub new_text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    Old,
    New,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThreadStatus {
    Active,
    Fixed,
    WontFix,
    Closed,
    ByDesign,
    Pending,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    pub author: String,
    pub body: String,
    pub when: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thread {
    pub id: u32,
    pub path: Option<String>,
    pub side: Side,
    pub line: Option<u32>,
    pub status: ThreadStatus,
    pub comments: Vec<Comment>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrDetail {
    pub pr: PullRequest,
    pub files: Vec<ChangedFile>,
    pub threads: Vec<Thread>,
    pub errors: Vec<String>,
    #[serde(default)]
    pub from: u32,
    #[serde(default)]
    pub seen: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemRef {
    pub org: String,
    pub project: String,
    pub account: String,
    pub id: u32,
    pub kind: String,
    pub title: String,
    pub state: String,
    pub assigned_to: String,
    pub remaining: Option<Hours>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkTarget {
    Item(ItemRef),
    PullRequest { project: String, repo: String, id: u32 },
    Commit { project: String, repo: String, sha: String },
    Branch(String),
    File(String),
    Address(String),
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemLink {
    pub relation: String,
    pub target: LinkTarget,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldChange {
    pub field: String,
    pub old: String,
    pub new: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub author: String,
    pub when: String,
    pub changes: Vec<FieldChange>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemDetail {
    pub item: WorkItem,
    pub parent: Option<ItemRef>,
    pub children: Vec<ItemRef>,
    pub links: Vec<ItemLink>,
    pub comments: Vec<Comment>,
    pub history: Vec<HistoryEntry>,
    pub errors: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub org: String,
    pub project: String,
    pub account: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub accounts: Vec<Account>,
    pub projects: Vec<Project>,
    pub work_items: Vec<WorkItem>,
    pub pull_requests: Vec<PullRequest>,
    pub errors: Vec<String>,
    #[serde(default)]
    pub faults: Vec<Fault>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Area {
    SignIn,
    Items,
    Code,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fault {
    pub org: String,
    pub account: String,
    pub area: Area,
    pub refused: bool,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Team {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sprint {
    pub id: String,
    pub name: String,
    pub path: String,
    pub start: Option<String>,
    pub finish: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KindStates {
    pub kind: String,
    pub states: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SprintPlan {
    pub team: Option<String>,
    pub teams: Vec<Team>,
    pub sprints: Vec<Sprint>,
    pub kinds: Vec<KindStates>,
    pub reader: String,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemSet {
    pub items: Vec<WorkItem>,
    pub rows: Vec<(u32, Option<u32>)>,
    pub reader: String,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedQuery {
    pub id: String,
    pub name: String,
    pub folder: bool,
    pub wiql: String,
    pub children: Vec<SavedQuery>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryTree {
    pub roots: Vec<SavedQuery>,
    pub reader: String,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub unique: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Relation {
    pub rel: String,
    pub url: String,
    pub name: String,
    pub comment: String,
    pub item: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRef {
    pub url: String,
    pub name: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemComment {
    pub id: u32,
    pub version: u32,
    pub author: Person,
    pub html: String,
    pub source: Option<String>,
    pub mine: bool,
    pub when: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemForm {
    pub item: WorkItem,
    pub assignee: Option<Person>,
    pub fields: BTreeMap<String, String>,
    pub markdown: Vec<String>,
    pub relations: Vec<Relation>,
    pub files: Vec<FileRef>,
    pub comments: Vec<ItemComment>,
    pub notes: Vec<String>,
}

impl ItemForm {
    pub fn is_markdown(&self, field: &str) -> bool {
        self.markdown.iter().any(|f| f.eq_ignore_ascii_case(field))
    }

    pub fn value(&self, field: &str) -> &str {
        self.fields.get(field).map(String::as_str).unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldRule {
    pub field: String,
    pub name: String,
    pub required: bool,
    pub allowed: Vec<String>,
    pub default: Option<String>,
    pub help: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KindInfo {
    pub name: String,
    pub states: Vec<(String, String)>,
    pub moves: BTreeMap<String, Vec<String>>,
    pub fields: Vec<FieldRule>,
}

impl KindInfo {
    pub fn next_states(&self, from: &str) -> &[String] {
        self.moves.iter().find(|m| m.0.eq_ignore_ascii_case(from)).map(|m| m.1.as_slice()).unwrap_or_default()
    }

    pub fn first_states(&self) -> &[String] {
        self.next_states("")
    }

    pub fn required(&self) -> impl Iterator<Item = &FieldRule> {
        self.fields.iter().filter(|f| f.required)
    }

    pub fn rule(&self, field: &str) -> Option<&FieldRule> {
        self.fields.iter().find(|f| f.field.eq_ignore_ascii_case(field))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeNode {
    pub id: String,
    pub name: String,
    pub path: String,
    pub start: Option<String>,
    pub finish: Option<String>,
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    pub fn paths(&self) -> Vec<String> {
        let mut out = vec![self.path.clone()];
        out.extend(self.children.iter().flat_map(TreeNode::paths));
        out
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrKey {
    pub place: Project,
    pub repo: String,
    pub id: u32,
}

impl PrKey {
    pub fn acting_as(mut self, account: &str) -> PrKey {
        self.place.account = account.to_string();
        self
    }
}

impl PullRequest {
    pub fn last_updated(&self) -> &str {
        if self.updated.is_empty() { &self.created } else { &self.updated }
    }

    pub fn key(&self) -> PrKey {
        let place = Project { org: self.org.clone(), project: self.project.clone(), account: self.account.clone() };
        PrKey { place, repo: self.repo.clone(), id: self.id }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrStatus {
    #[default]
    Active,
    Completed,
    Abandoned,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reviewer {
    pub person: Person,
    pub vote: Vote,
    pub required: bool,
    pub declined: bool,
    pub me: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckState {
    Approved,
    Queued,
    Running,
    Rejected,
    Broken,
    NotApplicable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub id: String,
    pub name: String,
    pub state: CheckState,
    pub blocking: bool,
    pub build: Option<u32>,
    pub url: Option<String>,
}

impl Check {
    pub fn passes(&self) -> bool {
        matches!(self.state, CheckState::Approved | CheckState::NotApplicable)
    }

    pub fn failed(&self) -> bool {
        matches!(self.state, CheckState::Rejected | CheckState::Broken)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitInfo {
    pub sha: String,
    pub author: String,
    pub email: String,
    pub message: String,
    pub when: String,
}

/// Picks the author with the most commits in a pull request.
///
/// Commits are grouped by trimmed lowercase email, falling back to the trimmed
/// lowercase author name when the email is empty. Commits with neither are
/// ignored, and repeated non-empty commit shas count once. The display name is
/// the author name on the newest commit for that identity. Ties go to the
/// identity whose newest commit is later, then to the alphabetically first
/// display name (case-insensitive).
pub fn main_contributor(commits: &[CommitInfo]) -> Option<(String, u32)> {
    struct Group {
        name: String,
        count: u32,
        newest: Option<i64>,
        key: String,
    }

    let mut seen = HashSet::new();
    let mut groups: HashMap<String, Group> = HashMap::new();
    for commit in commits {
        let sha = commit.sha.trim();
        if !sha.is_empty() && !seen.insert(sha.to_string()) {
            continue;
        }
        let email = commit.email.trim().to_lowercase();
        let name = commit.author.trim();
        let key = if !email.is_empty() {
            format!("email:{email}")
        } else if !name.is_empty() {
            format!("name:{}", name.to_lowercase())
        } else {
            continue;
        };
        let at = millis(&commit.when);
        let group = groups.entry(key.clone()).or_insert_with(|| Group { name: name.to_string(), count: 0, newest: None, key });
        group.count += 1;
        if group.count == 1 || at > group.newest {
            group.newest = at;
            group.name = name.to_string();
        }
    }

    groups
        .into_values()
        .max_by(|a, b| {
            a.count
                .cmp(&b.count)
                .then_with(|| a.newest.cmp(&b.newest))
                .then_with(|| b.name.to_lowercase().cmp(&a.name.to_lowercase()))
                .then_with(|| b.key.cmp(&a.key))
        })
        .map(|group| (group.name, group.count))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Iteration {
    pub id: u32,
    pub author: Person,
    pub when: String,
    pub commit: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MergeStrategy {
    NoFastForward,
    Squash,
    Rebase,
    RebaseMerge,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrComment {
    pub id: u32,
    pub parent: u32,
    pub author: Person,
    pub body: String,
    pub when: String,
    pub mine: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrThread {
    pub id: u32,
    pub path: Option<String>,
    pub side: Side,
    pub first: Option<u32>,
    pub last: Option<u32>,
    pub status: ThreadStatus,
    pub updated: String,
    pub comments: Vec<PrComment>,
}

impl PrThread {
    pub fn is_open(&self) -> bool {
        matches!(self.status, ThreadStatus::Active | ThreadStatus::Pending)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrConflict {
    pub path: String,
    pub kind: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrConflicts {
    pub total: u32,
    pub files: Vec<PrConflict>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrOverview {
    pub pr: PullRequest,
    pub status: PrStatus,
    pub description: String,
    pub creator: Person,
    pub url: String,
    pub repo_id: String,
    pub project_id: String,
    pub head: String,
    pub merge: String,
    pub auto_complete: Option<Person>,
    pub reviewers: Vec<Reviewer>,
    pub checks: Vec<Check>,
    pub commits: Vec<CommitInfo>,
    pub iterations: Vec<Iteration>,
    pub items: Vec<ItemRef>,
    pub strategies: Vec<MergeStrategy>,
    pub threads: Vec<PrThread>,
    #[serde(default)]
    pub conflicts: PrConflicts,
    pub my_last: Option<String>,
    pub reviewed: Option<u32>,
    pub reader: String,
    pub notes: Vec<String>,
}

impl PrOverview {
    pub fn blockers(&self) -> impl Iterator<Item = &Check> {
        self.checks.iter().filter(|c| c.blocking && !c.passes())
    }

    pub fn latest(&self) -> u32 {
        self.iterations.iter().map(|i| i.id).max().unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repo {
    pub id: String,
    pub name: String,
    pub project_id: String,
    pub default_branch: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Branch {
    pub name: String,
    pub commit: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildInfo {
    pub id: u32,
    pub name: String,
    pub number: String,
    pub status: String,
    pub result: String,
    pub finished: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardColumn {
    pub name: String,
    pub limit: u32,
    pub states: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Board {
    pub name: String,
    pub columns: Vec<BoardColumn>,
}
