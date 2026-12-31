use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use rune::{ClipboardContent, Image, ImageCache, Tx};
use xtstack_core::connectors::provider::Provider;
use xtstack_core::data::read_dispatch::Read;
use xtstack_core::data::write_dispatch::Write;
use xtstack_core::data::write_edits::{FieldEdit, FieldValue, Upload};
use xtstack_core::model::Project;

use crate::app::App;
use crate::data::read_queue_state::Want;
use crate::work_items::item_open_state::Pad;

pub const FILE_LIMIT: u64 = 60 * 1024 * 1024;
const PICTURE_LIMIT: u64 = 12 * 1024 * 1024;
const PICTURES: usize = 24;
pub const LOCAL: &str = "local:";

pub struct Shots {
    cache: ImageCache,
    pictures: HashMap<String, Image>,
    avatars_asked: std::collections::BTreeSet<String>,
    files: HashMap<String, Upload>,
    next: u32,
}

impl Default for Shots {
    fn default() -> Shots {
        Shots {
            cache: ImageCache::new(Arc::new(|| {})),
            pictures: HashMap::new(),
            avatars_asked: Default::default(),
            files: HashMap::new(),
            next: 0,
        }
    }
}

pub fn is_picture(name: &str) -> bool {
    let name = name.to_lowercase();
    [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp"].iter().any(|e| name.ends_with(e))
}

fn marked_pictures(text: &str) -> impl Iterator<Item = &str> {
    text.split("![").skip(1).filter_map(|part| part.split_once("](")?.1.split([')', ' ']).next())
}

pub fn drop_local(html: &str) -> (String, usize) {
    let mut out = String::with_capacity(html.len());
    let (mut rest, mut count) = (html, 0);
    while let Some(at) = rest.find("<img ") {
        let end = rest[at..].find('>').map_or(rest.len(), |e| at + e + 1);
        if rest[at..end].contains(LOCAL) {
            out.push_str(&rest[..at]);
            count += 1;
        } else {
            out.push_str(&rest[..end]);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    (out, count)
}

pub fn drop_local_marks(text: &str) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let (mut rest, mut count) = (text, 0);
    while let Some(at) = rest.find("](local:") {
        let (Some(start), Some(end)) = (rest[..at].rfind("!["), rest[at..].find(')')) else { break };
        out.push_str(&rest[..start]);
        rest = &rest[at + end + 1..];
        count += 1;
    }
    out.push_str(rest);
    (out, count)
}

fn local_ids(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (at, _) in text.match_indices(LOCAL) {
        let before = text[..at].chars().next_back();
        if !matches!(before, Some('"' | '(')) {
            continue;
        }
        let digits: String = text[at + LOCAL.len()..].chars().take_while(char::is_ascii_digit).collect();
        let id = format!("{LOCAL}{digits}");
        if !digits.is_empty() && !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

pub fn html_of(edits: &mut [FieldEdit]) -> impl Iterator<Item = &mut String> {
    edits.iter_mut().filter_map(|e| if let Some(FieldValue::Html(html)) = &mut e.value { Some(html) } else { None })
}

fn texts(write: &mut Write) -> Vec<&mut String> {
    match write {
        Write::Update(patch) => html_of(&mut patch.edits).collect(),
        Write::UpdateMany { patches, .. } => patches.iter_mut().flat_map(|p| html_of(&mut p.edits)).collect(),
        Write::Create { items, .. } => items.iter_mut().flat_map(|i| html_of(&mut i.edits).chain([&mut i.description])).collect(),
        Write::Comment { html, .. } | Write::EditComment { html, .. } => vec![html],
        Write::Review(review) => review.notes.iter_mut().map(|n| &mut n.text).collect(),
        Write::CreatePr(new) => vec![&mut new.description],
        Write::EditPr { edit, .. } => edit.description.iter_mut().map(|d| &mut d.new).collect(),
        _ => Vec::new(),
    }
}

/// A picture that the service keeps for its items, so that the account of the place can read it.
fn is_kept(org: &str, url: &str) -> bool {
    match Provider::of(org) {
        Provider::AzureDevOps => url.contains("/_apis/"),
        Provider::GitLab => url.contains("/uploads/"),
        Provider::GitHub | Provider::Jira => false,
    }
}

fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    let about = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !about.is_file() {
        return Err("this is not a file.".into());
    }
    if about.len() > FILE_LIMIT {
        return Err(format!("the file is larger than {} MB.", FILE_LIMIT / 1024 / 1024));
    }
    std::fs::read(path).map_err(|e| e.to_string())
}

impl App {
    pub fn picture(&self, id: &str) -> Option<&Image> {
        self.shots.pictures.get(id).filter(|i| i.size().is_some())
    }

    pub fn avatar(&self, name: &str) -> Option<&Image> {
        let key = format!("avatar:{}", name.trim().to_lowercase());
        self.shots.pictures.get(&key).filter(|i| i.size().is_some())
    }

    pub(crate) fn avatar_key(&self, name: &str) -> String {
        name.trim().to_lowercase()
    }

    pub(crate) fn avatar_asked(&self, key: &str) -> bool {
        self.shots.avatars_asked.contains(key)
    }

    pub(crate) fn mark_avatar_asked(&mut self, key: String) {
        self.shots.avatars_asked.insert(key);
    }

    pub(crate) fn keep_avatar(&mut self, name: &str, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        let image = self.shots.cache.load(bytes);
        self.shots.pictures.insert(format!("avatar:{}", name.trim().to_lowercase()), image);
    }

    pub fn pictures(&self) -> HashMap<String, Image> {
        self.shots.pictures.iter().filter(|(_, i)| i.size().is_some()).map(|(k, i)| (k.clone(), i.clone())).collect()
    }

    pub fn add_shot(&mut self, name: &str, bytes: Arc<[u8]>) -> String {
        self.shots.next += 1;
        let id = format!("{LOCAL}{}", self.shots.next);
        if is_picture(name) {
            self.shots.pictures.insert(id.clone(), self.shots.cache.load(bytes.clone()));
        }
        self.shots.files.insert(id.clone(), Upload { name: name.to_owned(), bytes, url: None });
        id
    }

    pub(crate) fn keep_picture(&mut self, url: String, bytes: Vec<u8>) {
        if self.shots.pictures.len() >= 4 * PICTURES {
            self.shots.pictures.retain(|id, _| id.starts_with(LOCAL));
        }
        let image = self.shots.cache.load(bytes);
        self.shots.pictures.insert(url, image);
    }

    pub(crate) fn tick_shots(&self, tx: &mut Tx) {
        if self.shots.pictures.values().any(|i| !i.is_ready()) {
            tx.wake_after(Duration::from_millis(80));
        }
    }

    fn need_picture(&mut self, place: &Project, url: &str) {
        if !self.shots.pictures.contains_key(url) && !self.library.failed.contains_key(&Want::File(url.to_owned())) {
            self.want(Want::File(url.to_owned()), Read::File { place: place.clone(), url: url.to_owned(), max_bytes: PICTURE_LIMIT });
        }
    }

    fn need_picture_urls(&mut self, place: &Project, mut urls: Vec<String>) {
        urls.truncate(PICTURES);
        for url in urls {
            self.need_picture(place, &url);
        }
    }

    pub(crate) fn need_pictures(&mut self, key: &str) {
        let Some(form) = self.forms.get(key) else { return };
        let place = Project { org: form.item.org.clone(), project: form.item.project.clone(), account: form.item.account.clone() };
        let mut urls: Vec<String> =
            form.files.iter().filter(|f| is_picture(&f.name) && f.size <= PICTURE_LIMIT).map(|f| f.url.clone()).collect();
        let html = form.fields.values().chain(form.comments.iter().map(|c| &c.html));
        urls.extend(html.flat_map(|h| crate::widgets::html_blocks::images(h)).map(|(src, _)| src).filter(|src| is_kept(&place.org, src)));
        self.need_picture_urls(&place, urls);
    }

    pub(crate) fn need_detail_pictures(&mut self, key: &str) {
        let Some(detail) = self.details.get(key) else { return };
        let place = Project { org: detail.item.org.clone(), project: detail.item.project.clone(), account: detail.item.account.clone() };
        let html = [detail.item.description_html.as_str(), detail.item.acceptance_html.as_str()]
            .into_iter()
            .chain(detail.comments.iter().map(|c| c.body.as_str()));
        let urls = html.flat_map(crate::widgets::html_blocks::images).map(|(src, _)| src).filter(|src| is_kept(&place.org, src)).collect();
        self.need_picture_urls(&place, urls);
    }

    pub(crate) fn need_prose_pictures(&mut self) {
        let Some(place) = self.open_pr.as_ref().map(|p| p.key().place) else { return };
        let about = self.pulls.overview.iter().map(|o| o.description.as_str());
        let said = self.threads.iter().flat_map(|t| &t.comments).map(|c| c.body.as_str());
        let mut urls: Vec<String> =
            about.chain(said).flat_map(marked_pictures).filter(|u| is_kept(&place.org, u)).map(str::to_owned).collect();
        urls.truncate(PICTURES);
        for url in urls {
            self.need_picture(&place, &url);
        }
    }

    pub fn name_mentions(&self, text: &str) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(at) = rest.find("@<") {
            let (before, tail) = rest.split_at(at);
            let Some(end) =
                tail.find('>').filter(|&e| tail[2..e].len() == 36 && tail[2..e].chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
            else {
                out.push_str(before);
                out.push_str("@<");
                rest = &tail[2..];
                continue;
            };
            let known = self.library.people.values().find(|p| p.id.eq_ignore_ascii_case(&tail[2..end]));
            out.push_str(before);
            out.push('@');
            out.push_str(known.map_or("someone", |p| p.name.as_str()));
            rest = &tail[end + 1..];
        }
        out.push_str(rest);
        out
    }

    fn read_files(&mut self, paths: &[std::path::PathBuf]) -> Vec<Upload> {
        let mut out = Vec::new();
        for path in paths {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            match read_file(path) {
                Ok(bytes) => out.push(Upload { name, bytes: bytes.into(), url: None }),
                Err(error) => self.notice = Some(format!("{name}: {error}")),
            }
        }
        out
    }

    /// Files can go to this service. If not, the notice says so.
    pub(crate) fn takes_files(&mut self, org: Option<&str>) -> bool {
        let Some(service) = org.map(Provider::of).filter(|p| !p.abilities().files) else { return true };
        self.notice = Some(format!("XTStack cannot send files or pictures to {0}. Add them in {0}.", service.name()));
        false
    }

    pub fn attach_paths(&mut self, paths: &[std::path::PathBuf]) {
        let org = self.selected_index().map(|at| self.items[at].org.clone());
        if !self.takes_files(org.as_deref()) {
            return;
        }
        let files = self.read_files(paths);
        self.plan_attach(files);
    }

    pub(crate) fn shot_name(&self) -> String {
        let now = xtstack_core::dates::iso(self.now());
        let digits: String = now.chars().filter(char::is_ascii_digit).take(14).collect();
        format!("screenshot-{}-{}.png", digits.get(..8).unwrap_or_default(), digits.get(8..).unwrap_or_default())
    }

    fn pasted(&mut self, org: Option<&str>, content: &ClipboardContent) -> Vec<(String, String)> {
        let has_file = !content.files().is_empty() || content.image().is_some() && content.text().trim().is_empty();
        if has_file && !self.takes_files(org) {
            return Vec::new();
        }
        if !content.files().is_empty() {
            let files = content.files().to_vec();
            let read = self.read_files(&files);
            if read.iter().any(|f| !is_picture(&f.name)) {
                self.notice = Some("Only pictures go into the text. Use Attach files for the other files.".into());
            }
            return read.into_iter().filter(|f| is_picture(&f.name)).map(|f| (self.add_shot(&f.name, f.bytes), f.name)).collect();
        }
        let Some(image) = content.image().filter(|_| content.text().trim().is_empty()) else { return Vec::new() };
        let (name, bytes) = (self.shot_name(), Arc::from(image.png()));
        vec![(self.add_shot(&name, bytes), name)]
    }

    pub fn paste_into(&mut self, pad: Pad, content: &ClipboardContent) -> bool {
        let org = match &self.create {
            Some(form) => form.place.as_ref().map(|place| place.org.clone()),
            None => self.selected_index().map(|at| self.items[at].org.clone()),
        };
        let shots = self.pasted(org.as_deref(), content);
        if let Some(edit) = self.pad_mut(pad) {
            for (id, name) in &shots {
                edit.insert_pill(id.clone(), name);
            }
        }
        !content.files().is_empty() || !shots.is_empty()
    }

    pub fn paste_markdown(&mut self, content: &ClipboardContent) -> bool {
        let org = self.open_pr.as_ref().map(|pr| pr.org.clone());
        let shots = self.pasted(org.as_deref(), content);
        if let Some(compose) = &mut self.compose {
            for (id, name) in &shots {
                compose.body.insert_user(&format!("![{name}]({id})"));
            }
        }
        !content.files().is_empty() || !shots.is_empty()
    }

    pub(crate) fn first_upload(&self, write: &mut Write) -> Result<Option<(String, Write)>, String> {
        let pr = match &*write {
            Write::Review(review) => Some(review.pr.clone()),
            Write::EditPr { pr, .. } => Some(pr.clone()),
            _ => None,
        };
        let is_new_pr = matches!(write, Write::CreatePr(_));
        let place = write.places().first().map(|p| (*p).clone());
        for text in texts(write) {
            for id in local_ids(text) {
                let Some(file) = self.shots.files.get(&id) else {
                    return Err("A pasted picture is not in memory any more. Delete it from the text and paste it again.".into());
                };
                let Some(url) = &file.url else {
                    if is_new_pr {
                        return Err(
                            "A pull request that does not exist yet cannot hold a picture. Create it, then paste the picture in a comment."
                                .into(),
                        );
                    }
                    let file = file.clone();
                    let upload = match (pr, place) {
                        (Some(pr), _) => Write::UploadPrFile { pr, file },
                        (None, Some(place)) => Write::UploadFile { place, file },
                        _ => return Err("No account can send the picture.".into()),
                    };
                    return Ok(Some((id, upload)));
                };
                for (open, close) in [('"', '"'), ('(', ')')] {
                    *text = text.replace(&format!("{open}{id}{close}"), &format!("{open}{url}{close}"));
                }
            }
        }
        Ok(None)
    }

    pub(crate) fn sent_shot(&mut self, id: &str, url: &str) {
        if let Some(file) = self.shots.files.get_mut(id) {
            file.url = Some(url.to_owned());
        }
        if let Some(image) = self.shots.pictures.get(id).cloned() {
            self.shots.pictures.insert(url.to_owned(), image);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_pictures_are_found_and_dropped() {
        let html = r#"<p>local:9 is text</p><img src="local:3" alt="a.png"><img src="https://x/1.png"><p>b</p>"#;
        assert_eq!(local_ids(html), ["local:3"]);
        assert_eq!(local_ids("![a.png](local:12) and local:4"), ["local:12"]);
        assert_eq!(drop_local(html), (r#"<p>local:9 is text</p><img src="https://x/1.png"><p>b</p>"#.to_owned(), 1));
        assert_eq!(drop_local_marks("see ![a](local:2) and ![b](https://x/b.png)"), ("see  and ![b](https://x/b.png)".to_owned(), 1));
    }
}
