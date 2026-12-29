//! Loog's answer to a write.

use super::loog::editor::write::{Rejection, Status};
use super::session::{Pending, State, head, shown};
use crate::engine::{Mode, replaced};

impl State {
    /// Puts the clipboard's text where the waiting `p` said.
    fn paste(&mut self, pending: Pending, clipboard: String) {
        let Some(&(lifecycle, _)) = self.documents.get(&pending.document) else {
            return;
        };
        let Some((_, version, text)) = &self.text else {
            return;
        };
        let version = *version;
        let before = self.vim.clone();
        let step = self.vim.pasted(text, self.caret, &clipboard);
        self.send(
            pending.document,
            lifecycle,
            version,
            step,
            before,
            pending.key,
            pending.retried,
        );
    }

    /// Moves to the line of the view `H`, `M` or `L` asked for.
    fn view(&mut self, pending: Pending, which: char, top: usize, rows: usize) {
        let Some(&(lifecycle, _)) = self.documents.get(&pending.document) else {
            return;
        };
        let Some((_, version, text)) = &self.text else {
            return;
        };
        let version = *version;
        let before = self.vim.clone();
        let step = self.vim.viewed(text, which, top, rows);
        self.send(
            pending.document,
            lifecycle,
            version,
            step,
            before,
            pending.key,
            pending.retried,
        );
    }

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
                    self.shown = shown(primary);
                }
                self.vim.set_rows(applied.rows as usize);
                if pending.paste {
                    self.paste(pending, applied.clipboard.unwrap_or_default());
                    return;
                }
                if let Some(which) = pending.view {
                    let (top, rows) = (applied.top as usize, applied.rows as usize);
                    self.view(pending, which, top, rows);
                    return;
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
                if matches!(reason, Rejection::Denied) {
                    self.vim.say("Loog did not allow that");
                }
                self.publish();
                if matches!(reason, Rejection::Stale) && !pending.retried {
                    self.queue.push_front((pending.key, true, true));
                } else {
                    self.queue.clear();
                }
            }
        }
    }
}
