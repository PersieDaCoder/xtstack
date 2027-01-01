use std::collections::BTreeSet;

use rune::{TextEdit, Tx};
use xtstack_kit::base::diff::{Annotation, LineRef, Side};

use crate::app::App;
use crate::pull_requests::pr_filter_state::is_open;
use crate::pull_requests::pr_page_state::PrPage;
use crate::pull_requests::pr_review_state::{COMPOSE_KEY, Compose, DraftComment, Target};

impl App {
    pub(crate) fn restage(&mut self) {
        let paths = |app: &App, files: Vec<usize>| files.into_iter().filter_map(|f| app.path_at(f)).collect::<BTreeSet<_>>();
        let read = paths(self, self.reviewed.iter().copied().collect());
        let pushed = paths(self, self.pushed.clone());
        self.waiting_read.extend(read);
        self.waiting_pushed.extend(pushed);
        self.reviewed.clear();
        self.pushed.clear();
        self.since.clear();
    }

    pub(crate) fn place_drafts(&mut self) {
        let mut drafts = std::mem::take(&mut self.drafts);
        for draft in &mut drafts {
            if let (Target::Lines(range), Some(file)) = (&mut draft.target, self.file_of(&draft.path)) {
                range.file = file;
            }
        }
        for draft in &mut drafts {
            self.settle_draft(draft);
        }
        self.drafts = drafts;
        if let Some(file) = self.compose_path.take().and_then(|p| self.file_of(&p))
            && let Some(Compose { target: Target::Lines(range), .. }) = &mut self.compose
        {
            range.file = file;
        }
        let (read, away): (BTreeSet<String>, BTreeSet<String>) =
            std::mem::take(&mut self.waiting_read).into_iter().partition(|p| self.file_of(p).is_some());
        self.reviewed = read.iter().filter_map(|p| self.file_of(p)).collect();
        self.waiting_read = away;
        self.pushed = std::mem::take(&mut self.waiting_pushed).iter().filter_map(|p| self.file_of(p)).collect();
        let (from, seen, files) = self.detail.as_ref().map_or((0, 0, 0), |d| (d.from, d.seen, d.files.len()));
        if from > 0 {
            self.since = (0..files).collect();
            if self.read_upto > 0 && seen > self.read_upto {
                self.reviewed.clear();
            }
        }
        self.read_upto = self.read_upto.max(seen);
    }

    fn line_text(&self, file: usize, line: LineRef) -> Option<String> {
        let file = self.detail.as_ref()?.files.get(file)?;
        let text = if line.side == Side::Old { &file.old_text } else { &file.new_text };
        text.lines().nth(line.line.checked_sub(1)? as usize).map(str::to_owned)
    }

    fn settle_draft(&self, draft: &mut DraftComment) {
        let Target::Lines(range) = &mut draft.target else { return };
        let Some(file) = self.file_of(&draft.path) else {
            draft.lost = true;
            return;
        };
        range.file = file;
        if self.line_text(file, range.end).is_some_and(|text| text == draft.quote) {
            draft.lost = false;
            return;
        }
        let Some(changed) = self.detail.as_ref().and_then(|d| d.files.get(file)) else { return };
        let text = if range.end.side == Side::Old { &changed.old_text } else { &changed.new_text };
        let near = text
            .lines()
            .enumerate()
            .filter(|(_, line)| *line == draft.quote && !line.trim().is_empty())
            .map(|(n, _)| n as u32 + 1)
            .min_by_key(|n| n.abs_diff(range.end.line));
        draft.lost = near.is_none();
        if let Some(line) = near {
            let height = range.end.line - range.start.line;
            range.start.line = line.saturating_sub(height).max(1);
            range.end.line = line;
            draft.line = Some(line);
        }
    }

    fn file_of(&self, path: &str) -> Option<usize> {
        self.detail.as_ref()?.files.iter().position(|f| f.path == path)
    }

    pub fn annotate(&mut self) {
        let mut marks = Vec::new();
        for thread in &self.threads {
            if let (Some(line), Some(file)) = (thread.line, thread.path.as_deref().and_then(|p| self.file_of(p))) {
                let side = if thread.side == xtstack_core::model::Side::Old { Side::Old } else { Side::New };
                marks.push(Annotation::new(file, LineRef::new(side, line), format!("t{}", thread.id)));
            }
        }
        for draft in &self.drafts {
            if let Target::Lines(range) = &draft.target
                && self.file_of(&draft.path).is_some()
            {
                marks.push(Annotation::new(range.file, range.end, format!("d{}", draft.id)));
            }
        }
        if let Some(Compose { target: Target::Lines(range), .. }) = &self.compose {
            marks.push(Annotation::new(range.file, range.end, "compose"));
        }
        self.diff.set_annotations(marks);
    }

    pub fn start_compose(&mut self, target: Target, tx: &mut Tx) {
        self.keep_compose();
        if self.pulls.page != PrPage::Overview {
            self.pulls.page = PrPage::Overview;
            if self.pulls.overview.is_none() {
                self.need_overview();
            }
        }
        self.compose = Some(Compose { target, body: TextEdit::new(""), editing: None });
        self.annotate();
        tx.focus(COMPOSE_KEY, true);
    }

    pub fn edit_draft(&mut self, id: u32, tx: &mut Tx) {
        self.keep_compose();
        let Some(at) = self.drafts.iter().position(|d| d.id == id) else { return };
        let draft = self.drafts.remove(at);
        self.compose = Some(Compose { target: draft.target.clone(), body: TextEdit::new(draft.body.clone()), editing: Some(draft) });
        self.annotate();
        tx.focus(COMPOSE_KEY, true);
    }

    pub fn keep_compose(&mut self) {
        let Some(compose) = &self.compose else { return };
        if compose.body.text.trim().is_empty() {
            self.cancel_compose();
        } else {
            self.add_to_draft();
            self.notice = Some("The comment is kept as a draft. Nothing was sent.".into());
        }
    }

    pub fn cancel_compose(&mut self) {
        if let Some(Compose { editing: Some(draft), .. }) = self.compose.take() {
            self.drafts.push(draft);
            self.drafts.sort_by_key(|d| d.id);
        }
        self.annotate();
    }

    pub fn add_to_draft(&mut self) {
        let Some(compose) = &self.compose else { return };
        let body = compose.body.text.trim().to_owned();
        if body.is_empty() {
            return;
        }
        let (path, line) = match &compose.target {
            Target::Lines(range) => (self.path_at(range.file).unwrap_or_default(), Some(range.end.line)),
            Target::Reply(id) => match self.threads.iter().find(|t| t.id == *id) {
                Some(thread) => (thread.path.clone().unwrap_or_default(), thread.line),
                None => return,
            },
            Target::Pr => (String::new(), None),
        };
        let quote = if let Target::Lines(range) = &compose.target {
            self.line_text(range.file, range.end).unwrap_or_default()
        } else {
            String::new()
        };
        let id = compose.editing.as_ref().map(|d| d.id);
        let target = compose.target.clone();
        self.drafts.push(DraftComment { id: id.unwrap_or(self.next_draft), target, path, line, body, quote, lost: false });
        self.drafts.sort_by_key(|d| d.id);
        self.next_draft += u32::from(id.is_none());
        self.compose = None;
        self.annotate();
    }

    pub fn drop_draft(&mut self, id: u32) {
        self.drafts.retain(|d| d.id != id);
        self.annotate();
    }

    pub fn show_thread(&mut self, id: u32, tx: &mut Tx) {
        self.thread_at = Some(id);
        if !self.threads.iter().any(|t| t.id == id) {
            return;
        }
        if self.pulls.page != PrPage::Overview {
            self.pulls.page = PrPage::Overview;
        }
        if self.pulls.overview.is_none() {
            self.need_overview();
        }
        self.open_thread = Some(id);
        tx.scroll_into_view(format!("thread-{id}"));
    }

    pub fn next_thread(&mut self, tx: &mut Tx) {
        let open: Vec<u32> = self.threads.iter().filter(|t| is_open(t.status)).map(|t| t.id).collect();
        if open.is_empty() {
            self.notice = Some("No open threads.".into());
            return;
        }
        let at = self.thread_at.and_then(|id| open.iter().position(|t| *t == id)).map_or(0, |at| (at + 1) % open.len());
        self.show_thread(open[at], tx);
    }
}
