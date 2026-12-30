use super::*;
use crate::model::{Board, Branch, BuildInfo, ItemComment, ItemForm, ItemRef, ItemSet, KindInfo, Person, PrKey, PrOverview, Repo, TreeNode};

#[derive(Clone, Debug)]
pub enum Read {
    Any(Link),
    Form(ItemRef),
    Kinds(Project),
    Kind { place: Project, kind: String },
    Areas(Project),
    Iterations(Project),
    Tags(Project),
    People { place: Project, wanted: String },
    Avatar { org: String, wanted: String },
    File { place: Project, url: String, max_bytes: u64 },
    Search { place: Project, words: String },
    Changed { place: Project, since: String, known: Vec<u32> },
    Mentions { place: Project, days: u32 },
    Boards { place: Project, team: Option<String> },
    Overview(PrKey),
    Compare { pr: Box<PullRequest>, from: u32, to: u32 },
    Repos(Project),
    Branches { place: Project, repo: String, wanted: String },
    Builds(PrKey),
    Contributors(Vec<PrKey>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Data {
    Any(Matches),
    Form(Box<ItemForm>),
    Kinds(Vec<KindInfo>),
    Kind(KindInfo),
    Tree(TreeNode),
    Tags(Vec<String>),
    People(Vec<Person>),
    File(Vec<u8>),
    Items(ItemSet),
    Mentions(Vec<(ItemRef, ItemComment)>),
    Boards(Vec<Board>),
    Overview(Box<PrOverview>),
    Compare(Box<PrDetail>),
    Repos(Vec<Repo>),
    Branches(Vec<Branch>),
    Builds(Vec<BuildInfo>),
    Contributors(Vec<(PrKey, Result<Option<(String, u32)>, String>)>),
}

pub fn read_with(transport: &dyn Transport, found: Import, read: &Read) -> Result<Data, String> {
    match read {
        Read::Any(link) => Ok(Data::Any(load_any_with(transport, found, link))),
        Read::Form(item) => load_form_with(transport, found, item).map(|f| Data::Form(Box::new(f))),
        Read::Kinds(place) => load_kinds_with(transport, found, place).map(Data::Kinds),
        Read::Kind { place, kind } => load_kind_with(transport, found, place, kind).map(Data::Kind),
        Read::Areas(place) => load_areas_with(transport, found, place).map(Data::Tree),
        Read::Iterations(place) => load_iterations_with(transport, found, place).map(Data::Tree),
        Read::Tags(place) => load_tags_with(transport, found, place).map(Data::Tags),
        Read::People { place, wanted } => load_people_with(transport, found, place, wanted).map(Data::People),
        Read::Avatar { org, wanted } => load_avatar_with(transport, found, org, wanted).map(Data::File),
        Read::File { place, url, max_bytes } => load_file_with(transport, found, place, url, *max_bytes).map(Data::File),
        Read::Search { place, words } => search_items_with(transport, found, place, words).map(Data::Items),
        Read::Changed { place, since, known } => load_changed_with(transport, found, place, since, known).map(Data::Items),
        Read::Mentions { place, days } => load_mentions_with(transport, found, place, *days).map(Data::Mentions),
        Read::Boards { place, team } => load_boards_with(transport, found, place, team.as_deref()).map(Data::Boards),
        Read::Overview(key) => load_overview_with(transport, found, key).map(|o| Data::Overview(Box::new(o))),
        Read::Compare { pr, from, to } => load_compare_with(transport, found, pr, *from, *to, Limits::default()).map(|d| Data::Compare(Box::new(d))),
        Read::Repos(place) => load_repos_with(transport, found, place).map(Data::Repos),
        Read::Branches { place, repo, wanted } => load_branches_with(transport, found, place, repo, wanted).map(Data::Branches),
        Read::Builds(key) => load_builds_with(transport, found, key).map(Data::Builds),
        Read::Contributors(keys) => Ok(Data::Contributors(load_contributors_with(transport, found, keys))),
    }
}
