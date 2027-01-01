use std::time::Instant;

use rune::Tx;
use xtstack_core::data::write_dispatch::{Receipt, ReviewReport, Row as Sent, Write};
use xtstack_core::data::write_edits::{Note, NoteTarget, Review};
use xtstack_core::data::write_errors::WriteError;
use xtstack_core::model::Vote;
use xtstack_kit::base::diff::Side;

use crate::app::{App, vote_label};
use crate::data::write_queue_state::{Job, Snag};
use crate::pull_requests::pr_review_state::{DraftComment, Submit, Target};

impl App {
    pub fn old_vote(&self) -> Vote {
        self.open_pr.as_ref().and_then(|p| p.my_vote).unwrap_or(Vote::NoVote)
    }

    pub fn has_review(&self) -> bool {
        !self.drafts.is_empty() || self.vote != self.old_vote() || self.compose.as_ref().is_some_and(|c| !c.body.text.trim().is_empty())
    }

    pub fn submit_name(&self) -> String {
        let count = self.drafts.len();
        let comments = format!("{count} {}", if count == 1 { "comment" } else { "comments" });
        match (count, self.vote != self.old_vote()) {
            (0, _) => format!("Vote {}", vote_label(self.vote)),
            (_, true) => format!("Send {comments} and vote"),
            _ => format!("Send {comments}"),
        }
    }

    pub fn open_submit(&mut self) {
        if self.can_write() && self.has_review() && self.detail.is_some() {
            self.keep_compose();
            self.notice = None;
            self.submit = Some(Submit::Confirm);
            self.submit_opened = Instant::now();
            self.skew = std::time::Duration::ZERO;
            self.out.snag = None;
        }
    }

    pub fn close_submit(&mut self) {
        if !self.is_sending() {
            self.submit = None;
            self.out.snag = None;
        }
    }

    pub fn submit_expired(&self) -> bool {
        self.submit == Some(Submit::Confirm) && self.submit_opened.elapsed() + self.skew > crate::work_items::item_save_state::REVIEW_LIMIT
    }

    pub fn renew_submit(&mut self) {
        self.submit_opened = Instant::now();
        self.skew = std::time::Duration::ZERO;
    }

    pub fn write_key(&self) -> Option<xtstack_core::model::PrKey> {
        let pr = self.open_pr.as_ref()?;
        Some(pr.key().acting_as(&self.writes_as(&pr.org, &pr.project, true)?))
    }

    pub(crate) fn note_for(&self, draft: &DraftComment) -> Note {
        let target = match &draft.target {
            Target::Pr => NoteTarget::Pr,
            Target::Reply(id) => NoteTarget::Reply(*id),
            Target::Lines(range) => NoteTarget::Lines {
                path: draft.path.clone(),
                side: if range.end.side == Side::Old { xtstack_core::model::Side::Old } else { xtstack_core::model::Side::New },
                first: range.start.line.min(range.end.line),
                last: range.end.line.max(range.start.line),
                last_width: draft.quote.encode_utf16().count() as u32,
            },
        };
        Note { target, text: draft.body.clone() }
    }

    fn review_write(&self) -> Option<Write> {
        let detail = self.detail.as_ref()?;
        let old = |draft: &DraftComment| match self.tried.get(&draft.id) {
            Some((body, error)) if *body == draft.body => Sent::Unsure(error.clone()),
            _ => Sent::NotSent,
        };
        let again = self.drafts.iter().any(|d| self.tried.contains_key(&d.id));
        Some(Write::Review(Review {
            pr: self.write_key()?,
            seen: detail.seen,
            compared_from: (detail.from > 0).then_some(detail.from),
            notes: self.drafts.iter().map(|d| self.note_for(d)).collect(),
            vote: (self.vote != self.old_vote()).then_some(self.vote),
            before: again.then(|| ReviewReport { notes: self.drafts.iter().map(old).collect(), vote: None }),
        }))
    }

    pub(crate) fn submitted_review(&mut self, key: &str, result: Result<Receipt, WriteError>, tx: &mut Tx) {
        if self.open_key().as_deref() != Some(key) {
            return;
        }
        let report = match result {
            Ok(Receipt::Review(report)) => report,
            Ok(_) => return,
            Err(WriteError::NewPush(push)) => {
                self.submit = Some(Submit::Behind { seen: push.seen, latest: push.latest });
                return;
            }
            Err(error) => return self.snag(error),
        };
        let drafts = std::mem::take(&mut self.drafts);
        let mut first = None;
        let mut sent = 0;
        for (at, draft) in drafts.into_iter().enumerate() {
            match report.notes.get(at) {
                Some(Sent::Done(_)) => {
                    self.tried.remove(&draft.id);
                    sent += 1;
                    continue;
                }
                Some(Sent::Unsure(error)) => {
                    self.tried.insert(draft.id, (draft.body.clone(), error.clone()));
                    first.get_or_insert(error.clone());
                }
                Some(Sent::Failed(error)) => {
                    first.get_or_insert(error.clone());
                }
                _ => {}
            }
            self.drafts.push(draft);
        }
        match &report.vote {
            Some(Sent::Done(vote)) => self.keep_vote(*vote),
            Some(Sent::Failed(error) | Sent::Unsure(error)) => {
                first.get_or_insert(error.clone());
            }
            _ => {}
        }
        self.annotate();
        if let Some(WriteError::NewPush(push)) = &first {
            self.submit = Some(Submit::Behind { seen: push.seen, latest: push.latest });
            self.reread_threads();
            return;
        }
        if let Some(error) = first {
            let left = self.drafts.len();
            let text = format!("{sent} of {} comments are sent. {error}", sent + left);
            self.out.snag = Some(Snag { text, unsure: error.unsure() });
            self.renew_submit();
            return;
        }
        let vote = report.vote.is_some().then(|| format!("Your vote is {}.", vote_label(self.vote)));
        let comments = (sent > 0).then(|| format!("{sent} {} sent.", if sent == 1 { "comment is" } else { "comments are" }));
        self.notice = Some([comments, vote].into_iter().flatten().collect::<Vec<_>>().join(" "));
        self.submit = None;
        self.out.snag = None;
        self.submitted = self.open_key();
        self.acted_on_pr();
        self.reread_threads();
        self.refilter_prs();
        self.focus_screen(tx);
    }

    fn keep_vote(&mut self, vote: Vote) {
        self.vote = vote;
        if let Some(pr) = &mut self.open_pr {
            pr.my_vote = Some(vote);
            if let Some(known) = self.prs.iter_mut().find(|p| (&p.org, &p.repo, p.id) == (&pr.org, &pr.repo, pr.id)) {
                known.my_vote = Some(vote);
            }
        }
    }

    pub fn confirm_submit(&mut self) {
        if !self.can_write() || self.submit != Some(Submit::Confirm) {
            return;
        }
        if self.is_sending() || self.submit_expired() {
            return;
        }
        if !self.pushed.is_empty() {
            self.submit = Some(Submit::NewPush(self.pushed.clone()));
            return;
        }
        if self.sends() {
            let Some((key, pr)) = self.open_key().zip(self.open_pr.clone()) else { return };
            if self.may_send(&pr.org, &pr.project, true)
                && let Some(write) = self.review_write()
            {
                self.transmit(Job::Submit(key), write, self.submit_opened);
            }
            return;
        }
        self.notice = Some("DEMO: nothing was sent. The draft was cleared in this window.".into());
        self.keep_vote(self.vote);
        self.drafts.clear();
        self.submit = None;
        self.submitted = self.open_key();
        self.annotate();
        self.refilter_prs();
    }

    pub fn set_vote(&mut self, vote: Vote) {
        self.vote = vote;
        self.open_menu = None;
    }
}
