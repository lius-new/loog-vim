//! Loog's answer to a write.

use super::loog::editor::write::{Rejection, Status};
use super::session::{State, head};
use crate::engine::{Mode, replaced};

impl State {
    pub(super) fn outcome(&mut self, ticket: u64, status: Status) {
        if self.pending.as_ref().is_none_or(|p| p.ticket != ticket) {
            return;
        }
        let Some(pending) = self.pending.take() else {
            return;
        };
        match status {
            Status::Applied(applied) => {
                if let Some(primary) = applied.selections.first() {
                    self.caret = head(primary);
                    self.seen = self.caret;
                }
                let known = self.documents.get(&pending.document).map_or(0, |d| d.1);
                if pending.history {
                    if applied.version > known {
                        self.awaiting = Some((pending.document, applied.version));
                    }
                } else {
                    if let Some((_, version, text)) = &mut self.text {
                        // From the end, so that earlier offsets stay good.
                        let mut edits = pending.edits;
                        edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
                        for (range, new) in edits {
                            *text = replaced(text, &range, &new);
                        }
                        *version = applied.version;
                    }
                    if let Some(document) = self.documents.get_mut(&pending.document) {
                        document.1 = document.1.max(applied.version);
                    }
                }
                // Typing goes back to the editor only once the insert has begun.
                if self.vim.mode == Mode::Insert && pending.before.mode == Mode::Normal {
                    self.publish();
                }
            }
            Status::Rejected(reason) => {
                self.vim = pending.before;
                self.text = None;
                self.caret = self.seen;
                self.publish();
                if matches!(reason, Rejection::Stale) && !pending.retried {
                    self.queue.push_front((pending.key, true));
                } else {
                    self.queue.clear();
                }
            }
        }
    }
}
