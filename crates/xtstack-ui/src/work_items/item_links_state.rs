use rune::{FileDialogOptions, TextEdit, Tx};
use xtstack_core::connectors::provider::{item_name, org_name};
use xtstack_core::data::write_dispatch::Write;
use xtstack_core::data::write_edits::{ItemRel, LinkEdit, Upload};
use xtstack_core::model::{ItemLink, LinkTarget, Project, Relation};
use xtstack_core::work_items::search_items::{Link, parse_link};

use crate::app::{App, key_of};
use crate::data::read_queue_state::Want;
use crate::data::write_queue_state::{Plan, Then};
use crate::shell::urls::item_tag;
use crate::work_items::create_item_state::CREATE_TITLE;
use crate::work_items::item_draft_state::RELS;

pub struct Linker {
    pub rel: usize,
    pub text: TextEdit,
}

pub fn size_text(bytes: u64) -> String {
    if bytes >= 1024 * 1024 { format!("{:.1} MB", bytes as f64 / 1_048_576.0) } else { format!("{} KB", bytes.div_ceil(1024)) }
}

impl App {
    pub fn start_link(&mut self, rel: ItemRel, tx: &mut Tx) {
        let rel = RELS.iter().position(|r| *r == rel).unwrap_or_default();
        self.linker = Some(Linker { rel, text: TextEdit::new("") });
        tx.focus_when_shown("link-text", true);
    }

    pub fn add_link(&mut self) {
        let (Some(linker), Some(index)) = (&self.linker, self.selected_index()) else { return };
        let (org, own) = (self.items[index].org.clone(), self.items[index].id);
        let typed = linker.text.text.trim().to_owned();
        let rel = RELS[linker.rel];
        let web = || LinkEdit::Web { url: typed.clone(), comment: String::new() };
        let link = match parse_link(&typed) {
            Some(Link::Bare(id)) => Ok(LinkEdit::Item { rel, id }),
            Some(Link::Item { org: there, id }) if there.eq_ignore_ascii_case(&org) => Ok(LinkEdit::Item { rel, id }),
            Some(Link::Item { .. }) => Ok(web()),
            Some(Link::Pr { org: there, id }) => {
                self.link_pull(&there, id);
                return;
            }
            None if typed.starts_with("https://") || typed.starts_with("http://") => Ok(web()),
            None => Err("Enter an ID, a work item URL, a pull request URL or a web address."),
        };
        let known = |id: u32| {
            self.details.get(&self.item_key(index)).is_some_and(|d| {
                d.children.iter().any(|c| c.id == id && rel == ItemRel::Child)
                    || d.links.iter().any(|l| matches!(&l.target, LinkTarget::Item(i) if i.id == id))
            })
        };
        let loaded = |id: u32| {
            let key = key_of(&org, id);
            self.index_of(&key).is_some() || self.details.contains_key(&key) || self.forms.contains_key(&key)
        };
        let problem = match &link {
            Err(problem) => Some((*problem).to_owned()),
            Ok(LinkEdit::Item { id, .. }) if *id == own => Some("An item cannot link to itself.".into()),
            Ok(LinkEdit::Item { id, .. }) if !loaded(*id) => {
                Some(format!("Work item {id} was not found in the loaded items. Check the ID or open it first."))
            }
            Ok(LinkEdit::Item { id, .. }) if known(*id) => Some(format!("{id} is already linked.")),
            _ => None,
        };
        if problem.is_some() {
            self.notice = problem;
            return;
        }
        if let (Ok(link), Some(draft)) = (link, &mut self.draft) {
            if !draft.links.contains(&link) {
                draft.links.push(link);
            }
            self.linker = None;
        }
    }

    fn link_pull(&mut self, org: &str, id: u32) {
        let (Some(at), Some(index)) = (self.known_pr(org, id), self.selected_index()) else {
            self.notice = Some(format!(
                "Pull request {id} is not loaded. Open it with {}, then link the item on its Overview.",
                crate::widgets::controls::combo("K")
            ));
            return;
        };
        let (pr, item) = (&self.prs[at], &self.items[index]);
        let (Some(code), Some(place)) = (self.write_place(&pr.org, &pr.project, true), self.write_place(&item.org, &item.project, false))
        else {
            self.notice = Some("No account writes there. Choose one in Accounts.".into());
            return;
        };
        let spot = xtstack_core::data::write_edits::Spot { place, id: item.id };
        let write = Write::LinkItems { pr: pr.key().acting_as(&code.account), add: vec![spot], remove: Vec::new(), before: Vec::new() };
        let about = format!("{} pull request {id} \u{00B7} {}", org_name(&pr.org), pr.title);
        let mut plan = Plan::new("Link pull request", about, format!("Link {}", item_name(&item.org, item.id)), write)
            .then(Then::Item(self.item_key(index)));
        plan.names = vec![format!("{} {}", item_name(&item.org, item.id), item.title)];
        self.linker = None;
        self.open_plan(plan);
    }

    pub fn relation_for(&self, link: &ItemLink) -> Option<&Relation> {
        let form = self.form_of(self.selected_index()?)?;
        form.relations.iter().find(|r| match &link.target {
            LinkTarget::Item(item) => r.item == Some(item.id) && !r.rel.contains("Hierarchy"),
            LinkTarget::PullRequest { id, .. } => r.url.contains("/PullRequestId/") && r.url.to_lowercase().ends_with(&format!("%2f{id}")),
            LinkTarget::Commit { sha, .. } => r.url.contains(sha.as_str()),
            LinkTarget::Address(name) | LinkTarget::Branch(name) | LinkTarget::File(name) | LinkTarget::Other(name) => r.url == *name,
        })
    }

    pub fn flip_link(&mut self, rel: &str, url: &str) {
        let link = LinkEdit::Remove { rel: rel.to_owned(), url: url.to_owned() };
        if let Some(draft) = &mut self.draft {
            match draft.links.iter().position(|l| *l == link) {
                Some(at) => {
                    draft.links.remove(at);
                }
                None => draft.links.push(link),
            }
        }
    }

    pub fn is_removing(&self, url: &str) -> bool {
        self.draft.as_ref().is_some_and(|d| d.links.iter().any(|l| matches!(l, LinkEdit::Remove { url: u, .. } if u == url)))
    }

    pub fn choose_files(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions { title: "Attach files".into(), ..FileDialogOptions::default() };
        tx.open_files(options, |s: &mut App, answer, _| match answer {
            Ok(Some(paths)) => s.attach_paths(&paths),
            Ok(None) => {}
            Err(error) => s.notice = Some(format!("The file dialog did not open: {error}")),
        });
    }

    pub fn paste_file(&mut self, tx: &mut Tx) {
        tx.read_clipboard(|s: &mut App, content, _| {
            if !s.attach_pasted(content) {
                s.notice = Some("The clipboard has no picture and no file.".into());
            }
        });
    }

    pub fn attach_pasted(&mut self, content: &rune::ClipboardContent) -> bool {
        if !content.files().is_empty() {
            self.attach_paths(content.files());
            return true;
        }
        let Some(image) = content.image() else { return false };
        let org = self.selected_index().map(|at| self.items[at].org.clone());
        if !self.takes_files(org.as_deref()) {
            return true;
        }
        let file = Upload { name: self.shot_name(), bytes: image.png().into(), url: None };
        self.plan_attach(vec![file]);
        true
    }

    pub fn save_file(&mut self, url: &str, name: &str, tx: &mut Tx) {
        let options = FileDialogOptions { title: "Save the file".into(), file_name: Some(name.to_owned()), ..FileDialogOptions::default() };
        let url = url.to_owned();
        tx.save_file(options, move |s: &mut App, answer, _| match answer {
            Ok(Some(path)) => s.save_to(url, path),
            Ok(None) => {}
            Err(error) => s.notice = Some(format!("The file dialog did not open: {error}")),
        });
    }

    pub fn save_to(&mut self, url: String, path: std::path::PathBuf) {
        let Some(index) = self.selected_index() else { return };
        let item = &self.items[index];
        let place = Project { org: item.org.clone(), project: item.project.clone(), account: item.account.clone() };
        self.notice = Some("Reading the file.".into());
        self.want(
            Want::Save(url.clone(), path),
            xtstack_core::data::read_dispatch::Read::File { place, url, max_bytes: crate::data::pictures_state::FILE_LIMIT },
        );
    }

    pub(crate) fn write_file(&mut self, path: &std::path::Path, bytes: &[u8]) {
        self.notice = Some(match std::fs::write(path, bytes) {
            Ok(()) => format!("Saved {}.", path.display()),
            Err(error) => format!("The file was not saved: {error}"),
        });
    }

    pub fn add_task_here(&mut self, tx: &mut Tx) {
        self.open_add_task();
        if self.create.is_some() {
            tx.focus(CREATE_TITLE, true);
        }
    }

    pub fn plan_attach(&mut self, files: Vec<Upload>) {
        let (Some(index), false) = (self.selected_index(), files.is_empty()) else { return };
        let item = &self.items[index];
        let place = self.write_place(&item.org, &item.project, false).unwrap_or_else(|| Project {
            org: item.org.clone(),
            project: item.project.clone(),
            account: item.account.clone(),
        });
        let names: Vec<String> = files.iter().map(|f| format!("{}, {}", f.name, size_text(f.bytes.len() as u64))).collect();
        let button = if files.len() == 1 { "Attach 1 file".to_owned() } else { format!("Attach {} files", files.len()) };
        let write = Write::AttachFiles { spot: xtstack_core::data::write_edits::Spot { place, id: item.id }, rev: item.rev, files };
        let mut plan = Plan::new("Attach files", format!("{} \u{00B7} {}", item_tag(&item.org, item.id), item.title), button, write)
            .then(Then::Item(self.item_key(index)));
        plan.names = names;
        self.open_plan(plan);
    }
}
